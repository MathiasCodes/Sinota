//! The drive of a mount or of the workspace is disconnected while Sinota runs
//! (`spec/96-file-reload.md` §4.2). Its folder is renamed away and, as after
//! an unmount, an empty one may take its place.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use super::process_background_tick;
use crate::app::runtime::conflict_resolution::register_save_conflict;
use crate::app::runtime::save_pipeline::{flush_autosave_pipeline, maybe_schedule_autosave};
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::{Command, CommandExecutor};
use crate::core::config::AppConfig;
use crate::core::document::{PageKey, PageOrigin};
use crate::core::file_watcher::FileEvent;
use crate::core::index::LinkIndex;
#[cfg(unix)]
use crate::core::persistence::{NotedMountPoint, disconnected_folder, is_workspace_disconnected};
use crate::core::persistence::{ensure_workspace_dir, load_document, save_dirty_pages};

const ID: &str = "11111111-1111-4111-8111-111111111111";
const JOURNAL: &str = "2026_01_01";

/// A workspace with the mount `kb` on the folder `drive` beside it.
struct Fixture {
    _temp: tempfile::TempDir,
    workspace: PathBuf,
    drive: PathBuf,
    config: AppConfig,
    executor: CommandExecutor,
    runtime_state: AppRuntimeState,
    link_index: Rc<RefCell<LinkIndex>>,
}

impl Fixture {
    /// `files` are relative to the folder which holds `ws` and `drive`.
    fn new(files: &[(&str, &str)]) -> Self {
        let temp = tempfile::tempdir().unwrap();
        // Mount paths are compared as resolved.
        let root = fs::canonicalize(temp.path()).unwrap();
        let workspace = root.join("ws");
        let drive = root.join("drive");
        let mut config =
            AppConfig::load_from_path(Path::new("/tmp/sinota-test-disconnected-nonexistent.toml"));
        config.reload.enabled = false;
        config.editor.auto_save_idle_seconds = 0;
        ensure_workspace_dir(&workspace, &config).unwrap();
        fs::create_dir_all(&drive).unwrap();
        fs::write(
            workspace.join(".sinota/mounts.toml"),
            "[mounts.kb]\npath = \"../drive\"\n",
        )
        .unwrap();
        for (path, content) in files {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }

        let document = load_document(&workspace, &config).unwrap();
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        link_index.borrow_mut().rebuild_from_document(&document);
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.document = document;
        executor.set_persistence_context(workspace.clone(), config.persistence.clone());
        let runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), &workspace, &executor);
        Fixture {
            _temp: temp,
            workspace,
            drive,
            config,
            executor,
            runtime_state,
            link_index,
        }
    }

    fn edit(&mut self, name: &str) {
        let document = &mut self.executor.document;
        let block = document.get_page(&key(name)).unwrap().root_blocks[0];
        document
            .get_block_mut(&block)
            .unwrap()
            .insert_text(0, "my ");
        document.mark_page_dirty(&key(name));
        self.runtime_state.last_change_time = Some(Instant::now());
    }

    /// The text of the first block, if the page is loaded.
    fn text(&self, name: &str) -> Option<String> {
        let document = &self.executor.document;
        let block = document.get_page(&key(name))?.root_blocks[0];
        Some(document.get_block(&block)?.text_content().to_string())
    }

    fn dirty(&self, name: &str) -> bool {
        self.executor.document.get_page(&key(name)).unwrap().dirty
    }

    fn autosave(&mut self) {
        for record in self.runtime_state.save_failures.values_mut() {
            record.retry_at = Instant::now();
        }
        maybe_schedule_autosave(
            &self.config,
            &self.workspace,
            &mut self.executor,
            &mut self.runtime_state,
        );
        flush_autosave_pipeline(
            &self.config,
            &mut self.executor,
            &mut self.runtime_state,
            None,
        );
    }

    fn ticks(&mut self) {
        for _ in 0..4 {
            process_background_tick(
                &mut self.config,
                &self.workspace,
                &mut self.executor,
                &mut self.runtime_state,
                &self.link_index,
                None,
            );
        }
    }

    fn deleted(&mut self, name: &str) {
        self.runtime_state
            .pending_file_events
            .push_back(FileEvent::Deleted(key(name).as_str().to_string()));
    }

    /// Note the folder of the mount `alias` or of the workspace as its mount
    /// point. An ordinary folder counts as gone.
    #[cfg(unix)]
    fn note_mount_point(&mut self, alias: Option<&str>) {
        let folder = match alias {
            Some(_) => self.drive.clone(),
            None => self.workspace.clone(),
        };
        self.note(alias, folder.clone(), folder);
    }

    /// Something is mounted at every noted mount point again, on another
    /// device than its parent.
    #[cfg(unix)]
    fn mount_again(&mut self) {
        let loaded = self.executor.document.loaded_workspace.as_mut().unwrap();
        for noted in &mut loaded.mount_points {
            noted.mount_point = PathBuf::from("/dev");
        }
    }

    #[cfg(unix)]
    fn note(&mut self, alias: Option<&str>, folder: PathBuf, mount_point: PathBuf) {
        let loaded = self.executor.document.loaded_workspace.as_mut().unwrap();
        loaded
            .mount_points
            .retain(|noted| noted.alias.as_deref() != alias);
        loaded.mount_points.push(NotedMountPoint {
            alias: alias.map(str::to_string),
            folder,
            mount_point,
        });
    }

    fn modified(&mut self, name: &str, path: &Path) {
        self.runtime_state
            .pending_file_events
            .push_back(FileEvent::Modified(
                key(name).as_str().to_string(),
                path.to_path_buf(),
            ));
    }

    fn alert(&self) -> String {
        self.executor
            .status_alert()
            .map(|alert| alert.message.clone())
            .unwrap_or_default()
    }
}

fn key(name: &str) -> PageKey {
    PageKey::from_name(name)
}

fn away(folder: &Path) -> PathBuf {
    folder.with_extension("away")
}

/// Unmount: the folder is left empty, or vanishes with its mount point.
fn disconnect(folder: &Path, leave_empty: bool) {
    fs::rename(folder, away(folder)).unwrap();
    if leave_empty {
        fs::create_dir(folder).unwrap();
    }
}

fn reconnect(folder: &Path) {
    if folder.exists() {
        fs::remove_dir_all(folder).unwrap();
    }
    fs::rename(away(folder), folder).unwrap();
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn conflict_copies(folder: &Path) -> usize {
    names(folder)
        .iter()
        .filter(|name| name.contains("(conflict "))
        .count()
}

const MOUNTED: [(&str, &str); 3] = [
    ("drive/Dirty.md", "- dirty\n"),
    ("drive/Clean.md", "- clean\n"),
    ("ws/pages/Local.md", "- local\n"),
];

#[test]
fn disconnected_mount_keeps_its_pages_until_it_is_back() {
    for leave_empty in [true, false] {
        for changed_meanwhile in [false, true] {
            let case = format!("empty: {leave_empty}, changed: {changed_meanwhile}");
            let mut fixture = Fixture::new(&MOUNTED);
            let drive = fixture.drive.clone();
            fixture.edit("Dirty");
            fixture.edit("Local");
            disconnect(&drive, leave_empty);

            fixture.autosave();
            // A conflict found before is released, too.
            register_save_conflict(
                &mut fixture.runtime_state,
                &key("Dirty"),
                crate::core::persistence::SaveConflictKind::Deleted,
            );
            fixture.deleted("Dirty");
            fixture.deleted("Clean");
            fixture.ticks();
            assert!(
                fixture.runtime_state.conflict_blocked_pages.is_empty(),
                "{case}"
            );
            fixture.autosave();
            fixture.ticks();

            assert_eq!(fixture.text("Dirty").as_deref(), Some("my dirty"), "{case}");
            assert_eq!(fixture.text("Clean").as_deref(), Some("clean"), "{case}");
            assert!(fixture.dirty("Dirty"), "{case}");
            if leave_empty {
                assert_eq!(names(&drive), Vec::<String>::new(), "{case}");
            } else {
                assert!(!drive.exists(), "{case}");
            }
            let alert = fixture.alert();
            assert!(alert.contains("\"Dirty\""), "{case}: {alert}");
            assert!(
                alert.contains(&drive.display().to_string()),
                "{case}: {alert}"
            );
            assert!(!fixture.dirty("Local"), "{case}");
            assert_eq!(
                fs::read_to_string(fixture.workspace.join("pages/Local.md")).unwrap(),
                "- my local\n"
            );

            reconnect(&drive);
            if changed_meanwhile {
                fs::write(drive.join("Dirty.md"), "- external\n").unwrap();
            }
            fixture.autosave();
            fixture.ticks();
            fixture.autosave();

            let file = fs::read_to_string(drive.join("Dirty.md")).unwrap();
            if changed_meanwhile {
                assert_eq!(file, "- external\n", "{case}");
                assert_eq!(conflict_copies(&drive), 1, "{case}");
            } else {
                assert_eq!(file, "- my dirty\n", "{case}");
                assert_eq!(conflict_copies(&drive), 0, "{case}");
            }
            assert!(!fixture.dirty("Dirty"), "{case}");
        }
    }
}

#[test]
fn disconnected_workspace_keeps_its_pages_until_it_is_back() {
    let journal = format!("ws/journals/{JOURNAL}.md");
    let files = [
        ("ws/pages/Dirty.md", "- dirty\n"),
        ("ws/pages/Clean.md", "- clean\n"),
        (journal.as_str(), "- journal\n"),
    ];
    for leave_empty in [true, false] {
        for changed_meanwhile in [false, true] {
            let case = format!("empty: {leave_empty}, changed: {changed_meanwhile}");
            let mut fixture = Fixture::new(&files);
            let workspace = fixture.workspace.clone();
            fixture.edit("Dirty");
            fixture.edit(JOURNAL);
            disconnect(&workspace, leave_empty);

            // Before any tick may write the log.
            let report =
                save_dirty_pages(&mut fixture.executor.document, &workspace, &fixture.config)
                    .unwrap();
            assert_eq!(report.failed.len(), 2, "{case}");
            if !leave_empty {
                assert!(!workspace.exists(), "{case}");
            }

            fixture.autosave();
            fixture.deleted("Dirty");
            fixture.deleted("Clean");
            fixture.deleted(JOURNAL);
            fixture.ticks();
            fixture.autosave();
            fixture.ticks();

            assert_eq!(fixture.text("Dirty").as_deref(), Some("my dirty"), "{case}");
            assert_eq!(fixture.text("Clean").as_deref(), Some("clean"), "{case}");
            assert_eq!(
                fixture.text(JOURNAL).as_deref(),
                Some("my journal"),
                "{case}"
            );
            assert!(!workspace.join("pages").exists(), "{case}");
            assert!(!workspace.join("journals").exists(), "{case}");
            let alert = fixture.alert();
            assert!(
                alert.contains(&workspace.display().to_string()),
                "{case}: {alert}"
            );

            reconnect(&workspace);
            if changed_meanwhile {
                fs::write(workspace.join("pages/Dirty.md"), "- external\n").unwrap();
            }
            fixture.autosave();
            fixture.ticks();
            fixture.autosave();

            let file = fs::read_to_string(workspace.join("pages/Dirty.md")).unwrap();
            let expected = if changed_meanwhile {
                "- external\n"
            } else {
                "- my dirty\n"
            };
            assert_eq!(file, expected, "{case}");
            assert_eq!(
                conflict_copies(&workspace.join("pages")),
                usize::from(changed_meanwhile),
                "{case}"
            );
            assert_eq!(
                fs::read_to_string(fixture.workspace.join(format!("journals/{JOURNAL}.md")))
                    .unwrap(),
                "- my journal\n",
                "{case}"
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn gone_mount_point_protects_a_mount_folder_left_with_files() {
    let mut fixture = Fixture::new(&MOUNTED);
    let drive = fixture.drive.clone();
    fixture.edit("Dirty");
    fixture.note_mount_point(Some("kb"));
    disconnect(&drive, true);
    fs::write(drive.join(".directory"), "").unwrap();

    fixture.autosave();
    fixture.deleted("Dirty");
    fixture.deleted("Clean");
    fixture.ticks();
    fixture.autosave();
    fixture.ticks();

    assert_eq!(names(&drive), [".directory"]);
    assert_eq!(fixture.text("Dirty").as_deref(), Some("my dirty"));
    assert_eq!(fixture.text("Clean").as_deref(), Some("clean"));
    assert!(fixture.dirty("Dirty"));
    let alert = fixture.alert();
    assert!(alert.contains(&drive.display().to_string()), "{alert}");

    reconnect(&drive);
    fixture.mount_again();
    fixture.autosave();
    fixture.ticks();

    let file = fs::read_to_string(drive.join("Dirty.md")).unwrap();
    assert_eq!(file, "- my dirty\n");
    assert_eq!(conflict_copies(&drive), 0);
    assert!(!fixture.dirty("Dirty"));
}

#[cfg(unix)]
#[test]
fn gone_mount_point_protects_a_workspace_folder_left_with_files() {
    let mut fixture = Fixture::new(&[
        ("ws/pages/Dirty.md", "- dirty\n"),
        ("ws/pages/Other.md", "- other\n"),
    ]);
    let workspace = fixture.workspace.clone();
    let left = workspace.join("pages/Dirty.md");
    fixture.edit("Dirty");
    fixture.note_mount_point(None);
    disconnect(&workspace, true);
    // One of the two pages is enough for the folder to pass as the workspace.
    fs::create_dir(workspace.join("pages")).unwrap();
    fs::write(&left, "- dirty\n").unwrap();

    fixture.autosave();
    fixture.deleted("Other");
    fixture.ticks();
    fixture.autosave();
    fixture.ticks();

    assert_eq!(names(&workspace), ["pages"]);
    assert_eq!(names(&workspace.join("pages")), ["Dirty.md"]);
    assert_eq!(fs::read_to_string(&left).unwrap(), "- dirty\n");
    assert_eq!(fixture.text("Dirty").as_deref(), Some("my dirty"));
    assert_eq!(fixture.text("Other").as_deref(), Some("other"));
    assert!(fixture.dirty("Dirty"));
    let alert = fixture.alert();
    assert!(alert.contains(&workspace.display().to_string()), "{alert}");

    reconnect(&workspace);
    fixture.mount_again();
    fixture.autosave();
    fixture.ticks();

    assert_eq!(fs::read_to_string(&left).unwrap(), "- my dirty\n");
    assert!(!fixture.dirty("Dirty"));
}

#[cfg(unix)]
fn base_of(fixture: &Fixture, name: &str) -> Option<crate::core::document::FileSignature> {
    let document = &fixture.executor.document;
    document.get_page(&key(name)).unwrap().file_signature
}

#[cfg(unix)]
#[test]
fn nothing_is_loaded_from_the_folder_left_behind() {
    let owned = format!("- owned\n  id:: {ID}\n");
    for of_workspace in [false, true] {
        let case = format!("workspace: {of_workspace}");
        let prefix = if of_workspace { "ws/pages" } else { "drive" };
        let paths = ["Dirty", "Clean", "Owner"].map(|name| format!("{prefix}/{name}.md"));
        let mut fixture = Fixture::new(&[
            (&paths[0], "- dirty\n"),
            (&paths[1], "- clean\n"),
            (&paths[2], &owned),
        ]);
        let (root, pages) = if of_workspace {
            let workspace = fixture.workspace.clone();
            (workspace.clone(), workspace.join("pages"))
        } else {
            (fixture.drive.clone(), fixture.drive.clone())
        };
        fixture.edit("Dirty");
        fixture.note_mount_point((!of_workspace).then_some("kb"));
        let base = base_of(&fixture, "Dirty");
        disconnect(&root, true);
        fs::create_dir_all(&pages).unwrap();
        // What a save would write, an older text, a file which no page has and
        // one which lost its ID.
        let left = [
            ("Dirty", "- my dirty\n"),
            ("Clean", "- stale\n"),
            ("Unknown", "- unknown\n"),
            ("Owner", "- disowned\n"),
        ];
        for (name, content) in left {
            fs::write(pages.join(format!("{name}.md")), content).unwrap();
        }

        register_save_conflict(
            &mut fixture.runtime_state,
            &key("Dirty"),
            crate::core::persistence::SaveConflictKind::Modified,
        );
        fixture
            .runtime_state
            .pending_file_events
            .push_back(FileEvent::FolderChanged(root.clone()));
        for (name, _) in left {
            fixture.modified(name, &pages.join(format!("{name}.md")));
        }
        // A file of a connected folder which holds the ID of an unmounted page.
        let elsewhere = if of_workspace {
            &fixture.drive
        } else {
            &fixture.workspace
        };
        let elsewhere = elsewhere.join(if of_workspace {
            "Taker.md"
        } else {
            "pages/Taker.md"
        });
        fs::write(&elsewhere, &owned).unwrap();
        fixture.modified("Taker", &elsewhere);
        fixture.ticks();
        fixture.autosave();
        fixture.ticks();

        assert_eq!(fixture.text("Dirty").as_deref(), Some("my dirty"), "{case}");
        assert_eq!(fixture.text("Clean").as_deref(), Some("clean"), "{case}");
        assert_eq!(fixture.text("Owner").as_deref(), Some("owned"), "{case}");
        assert_eq!(fixture.text("Unknown"), None, "{case}");
        assert!(fixture.dirty("Dirty"), "{case}");
        assert_eq!(base_of(&fixture, "Dirty"), base, "{case}");
        for (name, content) in left {
            let file = fs::read_to_string(pages.join(format!("{name}.md"))).unwrap();
            assert_eq!(file, content, "{case}");
        }
        assert_eq!(names(&pages).len(), left.len(), "{case}");

        fs::remove_file(&elsewhere).unwrap();
        reconnect(&root);
        fixture.mount_again();
        fs::write(pages.join("Clean.md"), "- external\n").unwrap();
        fs::write(pages.join("Unknown.md"), "- new\n").unwrap();
        fixture
            .runtime_state
            .pending_file_events
            .push_back(FileEvent::FolderChanged(root.clone()));
        fixture.ticks();
        fixture.autosave();

        assert_eq!(fixture.text("Clean").as_deref(), Some("external"), "{case}");
        assert_eq!(fixture.text("Unknown").as_deref(), Some("new"), "{case}");
        let file = fs::read_to_string(pages.join("Dirty.md")).unwrap();
        assert_eq!(file, "- my dirty\n", "{case}");
        assert!(!fixture.dirty("Dirty"), "{case}");
    }
}

/// Another folder replaces the workspace and is filled little by little, so
/// that it counts as connected only once half of the loaded files are there.
#[cfg(unix)]
#[test]
fn replaced_workspace_filled_in_steps_is_scanned_once_it_counts_as_connected() {
    let mut fixture = Fixture::new(&[
        ("ws/pages/A.md", "- a\n"),
        ("ws/pages/B.md", "- b\n"),
        ("ws/pages/C.md", "- c\n"),
        ("ws/pages/D.md", "- d\n"),
    ]);
    let pages = fixture.workspace.join("pages");
    disconnect(&fixture.workspace, true);
    fs::create_dir(&pages).unwrap();
    fs::write(pages.join("A.md"), "- new a\n").unwrap();
    fixture.modified("A", &pages.join("A.md"));
    fixture.ticks();
    assert_eq!(fixture.text("A").as_deref(), Some("a"));

    // Nothing reports these files.
    for name in ["B", "C"] {
        fs::write(pages.join(format!("{name}.md")), format!("- new {name}\n")).unwrap();
    }
    fixture.runtime_state.skipped_events.check_now();
    fixture.ticks();

    assert_eq!(fixture.text("A").as_deref(), Some("new a"));
    assert_eq!(fixture.text("B").as_deref(), Some("new B"));
    assert_eq!(fixture.text("C").as_deref(), Some("new C"));
    assert_eq!(fixture.text("D"), None);
}

#[cfg(unix)]
#[test]
fn noted_mount_point_decides_without_a_known_page_and_only_once_it_is_gone() {
    let mut fixture = Fixture::new(&[]);
    for name in ["Mounted", "Local"] {
        let open = Command::OpenPageByName { query: name.into() };
        assert!(fixture.executor.execute(open).success);
    }
    let page = fixture.executor.document.get_page_mut(&key("Mounted"));
    page.unwrap().origin = PageOrigin::Mounted {
        mount_alias: "kb".to_string(),
        relative_path: "Mounted.md".into(),
    };
    fixture.note_mount_point(Some("kb"));
    fixture.note_mount_point(None);
    let folders = |fixture: &Fixture| {
        ["Mounted", "Local"].map(|name| {
            let document = &fixture.executor.document;
            let page = document.get_page(&key(name)).unwrap();
            disconnected_folder(
                document,
                page,
                &fixture.workspace,
                &fixture.config.persistence,
            )
        })
    };
    let expected = [Some(fixture.drive.clone()), Some(fixture.workspace.clone())];
    assert_eq!(folders(&fixture), expected);
    // The mount stays known without its configuration.
    fs::remove_file(fixture.workspace.join(".sinota/mounts.toml")).unwrap();
    assert_eq!(folders(&fixture), expected);

    fixture.mount_again();

    assert_eq!(folders(&fixture), [None, None]);
    assert!(!is_workspace_disconnected(
        &fixture.executor.document,
        &fixture.workspace,
        &fixture.config.persistence,
    ));
}

#[cfg(unix)]
#[test]
fn changed_link_to_the_workspace_leaves_it_to_the_present_rules() {
    use std::os::unix::fs::symlink;

    let mut fixture = Fixture::new(&[("ws/pages/Page.md", "- page\n")]);
    let link = fixture.workspace.clone();
    let stick = link.with_file_name("stick");
    let other = link.with_file_name("other");
    fs::create_dir(&stick).unwrap();
    fs::rename(&link, &other).unwrap();
    symlink(stick.join("ws"), &link).unwrap();
    fixture.note(None, link.clone(), stick);
    fixture.edit("Page");
    let disconnected = |fixture: &Fixture| {
        is_workspace_disconnected(
            &fixture.executor.document,
            &fixture.workspace,
            &fixture.config.persistence,
        )
    };
    // Unresolved, the gone mount point decides.
    assert!(disconnected(&fixture));

    fs::remove_file(&link).unwrap();
    symlink(&other, &link).unwrap();
    assert!(!disconnected(&fixture));
    fixture.autosave();

    let file = fs::read_to_string(other.join("pages/Page.md")).unwrap();
    assert_eq!(file, "- my page\n");
}

#[cfg(unix)]
#[test]
fn loading_notes_the_mount_points_of_the_workspace_and_its_mounts() {
    let fixture = Fixture::new(&[]);
    let loaded = fixture.executor.document.loaded_workspace.as_ref().unwrap();
    // The temporary folder may be in the root file system.
    let expected: Vec<NotedMountPoint> = [
        NotedMountPoint::of(None, &fixture.workspace),
        NotedMountPoint::of(Some("kb".to_string()), &fixture.drive),
    ]
    .into_iter()
    .flatten()
    .collect();

    assert_eq!(loaded.mount_points, expected);
}

#[test]
fn local_file_does_not_replace_a_page_of_a_disconnected_mount() {
    let owned = format!("- owned\n  id:: {ID}\n");
    let files = [
        ("drive/Owner.md", owned.as_str()),
        ("drive/Named.md", "- named\n"),
    ];
    let cases = [
        ("Copy", owned.as_str()),
        ("Named", "- local\n"),
        ("Aliased", "alias:: Named\n\n- local\n"),
    ];
    for (name, content) in cases {
        let mut fixture = Fixture::new(&files);
        disconnect(&fixture.drive, true);
        let path = fixture.workspace.join(format!("pages/{name}.md"));
        fs::write(&path, content).unwrap();

        fixture.modified(name, &path);
        fixture.ticks();

        assert_eq!(fixture.text("Owner").as_deref(), Some("owned"), "{name}");
        assert_eq!(fixture.text("Named").as_deref(), Some("named"), "{name}");
        for mounted in ["Owner", "Named"] {
            let page = fixture.executor.document.get_page(&key(mounted)).unwrap();
            assert!(
                matches!(page.origin, PageOrigin::Mounted { .. }),
                "{name}: {mounted}"
            );
        }
    }
}

#[test]
fn mounted_file_does_not_take_over_a_page_of_a_disconnected_workspace() {
    let mut fixture = Fixture::new(&[("ws/pages/Page.md", "- local\n")]);
    // The mount configuration stays, so the mount is still known.
    disconnect(&fixture.workspace.join("pages"), false);
    fs::remove_dir(fixture.workspace.join("journals")).unwrap();
    let path = fixture.drive.join("Page.md");
    fs::write(&path, "- mounted\n").unwrap();

    fixture.modified("Page", &path);
    fixture.ticks();

    assert_eq!(fixture.text("Page").as_deref(), Some("local"));
    let page = fixture.executor.document.get_page(&key("Page")).unwrap();
    assert!(matches!(page.origin, PageOrigin::LocalNormal));
}

#[test]
fn deleting_files_of_a_connected_mount_removes_their_pages() {
    let mut fixture = Fixture::new(&[
        ("drive/One.md", "- one\n"),
        ("drive/Two.md", "- two\n"),
        ("drive/other.txt", "stays\n"),
    ]);

    for name in ["One", "Two"] {
        fs::remove_file(fixture.drive.join(format!("{name}.md"))).unwrap();
        fixture.deleted(name);
        fixture.ticks();

        assert_eq!(fixture.text(name), None, "{name}");
    }
}

#[test]
fn new_pages_are_saved_into_an_empty_mount_and_a_new_workspace() {
    let mut fixture = Fixture::new(&[]);
    for name in ["Mounted", "Local"] {
        let open = Command::OpenPageByName { query: name.into() };
        assert!(fixture.executor.execute(open).success);
        fixture.executor.document.mark_page_dirty(&key(name));
    }
    let page = fixture.executor.document.get_page_mut(&key("Mounted"));
    page.unwrap().origin = PageOrigin::Mounted {
        mount_alias: "kb".to_string(),
        relative_path: "Mounted.md".into(),
    };
    // Nothing is known to be on either root.
    fs::remove_dir(fixture.workspace.join("pages")).unwrap();
    fs::remove_dir(fixture.workspace.join("journals")).unwrap();
    fixture.runtime_state.last_change_time = Some(Instant::now());

    fixture.autosave();

    assert!(fixture.drive.join("Mounted.md").is_file());
    assert!(fixture.workspace.join("pages/Local.md").is_file());
}

#[test]
fn deletion_in_a_connected_mount_of_a_disconnected_workspace_keeps_the_page() {
    let mut fixture = Fixture::new(&MOUNTED);
    disconnect(&fixture.workspace, true);

    fixture.deleted("Clean");
    fixture.ticks();

    assert_eq!(fixture.text("Clean").as_deref(), Some("clean"));
}

#[test]
fn other_mount_stays_usable_while_the_folder_of_one_is_missing() {
    let mut fixture = Fixture::new(&[
        (
            "ws/.sinota/mounts.toml",
            "[mounts.kb]\npath = \"../drive\"\n[mounts.other]\npath = \"../second\"\n",
        ),
        ("drive/Away.md", "- away\n"),
        ("second/Moved.md", "- moved\n"),
    ]);
    let second = fixture.drive.with_file_name("second");
    disconnect(&fixture.drive, false);

    let new = second.join("New.md");
    fs::write(&new, "- new\n").unwrap();
    let moved = second.join("sub/Moved.md");
    fs::create_dir(second.join("sub")).unwrap();
    fs::rename(second.join("Moved.md"), &moved).unwrap();
    fixture.modified("New", &new);
    fixture.modified("Moved", &moved);
    fixture.ticks();

    for (name, expected) in [("New", "New.md"), ("Moved", "sub/Moved.md")] {
        let page = fixture.executor.document.get_page(&key(name)).unwrap();
        assert!(
            matches!(
                &page.origin,
                PageOrigin::Mounted { mount_alias, relative_path }
                    if mount_alias == "other" && relative_path == Path::new(expected)
            ),
            "{name}: {:?}",
            page.origin
        );
    }
}
