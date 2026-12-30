//! A page follows its file when it is moved outside Sinota
//! (`spec/95-persistence.md` §2.1).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::app::runtime::save_pipeline::{flush_autosave_pipeline, maybe_schedule_autosave};
use crate::core::commands::{Command, CommandExecutor};
use crate::core::config::AppConfig;
use crate::core::cursor::Cursor;
use crate::core::document::{LineEnding, PageKey, PageOrigin};
use crate::core::file_watcher::FileEvent;
use crate::core::index::LinkIndex;
use crate::core::persistence::load_document;

use super::*;

#[path = "watcher_page_name_tests.rs"]
mod watcher_page_name_tests;

/// Workspace with a mount "kb" in its folder `kb` and one loaded page.
struct Session {
    _workspace: tempfile::TempDir,
    root: PathBuf,
    key: PageKey,
    config: AppConfig,
    executor: CommandExecutor,
    runtime_state: AppRuntimeState,
    link_index: Rc<RefCell<LinkIndex>>,
}

impl Session {
    /// The page `key` has the file `path` with the text "text".
    fn new(path: &str, key: &str) -> Self {
        Self::with_files(&[(path, "- text\n")], key)
    }

    /// The workspace holds `files`; `key` is the page under test.
    fn with_files(files: &[(&str, &str)], key: &str) -> Self {
        let workspace = tempfile::tempdir().unwrap();
        // Mount paths are compared as resolved.
        let root = std::fs::canonicalize(workspace.path()).unwrap();
        for folder in ["pages", ".sinota", "kb"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        std::fs::write(
            root.join(".sinota/mounts.toml"),
            "[mounts.kb]\npath = \"kb\"\n",
        )
        .unwrap();
        for (path, content) in files {
            std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
            std::fs::write(root.join(path), content).unwrap();
        }

        let mut config =
            AppConfig::load_from_path(Path::new("/tmp/sinota-test-file-move-nonexistent.toml"));
        config.reload.enabled = false;
        let document = load_document(&root, &config).unwrap();
        let key = PageKey::from_name(key);
        let block = document.get_page(&key).unwrap().root_blocks[0];
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        link_index.borrow_mut().rebuild_from_document(&document);
        let mut executor = CommandExecutor::with_document_and_cursor(
            document,
            Cursor::new(block, 0),
            Rc::clone(&link_index),
            1000,
        );
        executor.set_persistence_context(root.clone(), config.persistence.clone());
        let runtime_state = AppRuntimeState::new(&config, config.visual.clone(), &root, &executor);
        Session {
            _workspace: workspace,
            root,
            key,
            config,
            executor,
            runtime_state,
            link_index,
        }
    }

    fn edit(&mut self) {
        let block = self
            .executor
            .document
            .get_page(&self.key)
            .unwrap()
            .root_blocks[0];
        self.executor
            .document
            .get_block_mut(&block)
            .unwrap()
            .insert_text(0, "edited ");
        self.executor.document.mark_page_dirty(&self.key);
    }

    fn file(&self, path: &str) -> String {
        std::fs::read_to_string(self.root.join(path)).unwrap()
    }

    /// The watcher reports a file as modified.
    fn modified(&mut self, path: &str) {
        self.runtime_state
            .pending_file_events
            .push_back(FileEvent::Modified(
                self.key.as_str().to_string(),
                self.root.join(path),
            ));
    }

    fn deleted(&mut self) {
        self.runtime_state
            .pending_file_events
            .push_back(FileEvent::Deleted(self.key.as_str().to_string()));
    }

    fn ticks(&mut self) {
        for _ in 0..4 {
            process_background_tick(
                &mut self.config,
                &self.root,
                &mut self.executor,
                &mut self.runtime_state,
                &self.link_index,
                None,
            );
        }
    }

    fn page_text(&self) -> String {
        let page = self.executor.document.get_page(&self.key).unwrap();
        let block = self.executor.document.get_block(&page.root_blocks[0]);
        block.unwrap().text_content()
    }

    fn save(&mut self) {
        let config = AppConfig::default();
        maybe_schedule_autosave(
            &config,
            &self.root,
            &mut self.executor,
            &mut self.runtime_state,
        );
        flush_autosave_pipeline(&config, &mut self.executor, &mut self.runtime_state, None);
        let page = self.executor.document.get_page(&self.key).unwrap();
        assert!(!page.dirty);
    }

    /// Markdown files, without conflict copies.
    fn page_files(&self) -> Vec<String> {
        let mut found = Vec::new();
        let mut folders = vec![self.root.clone()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let relative = path.strip_prefix(&self.root).unwrap().to_string_lossy();
                if path.is_dir() {
                    folders.push(path);
                } else if relative.ends_with(".md") && !relative.contains("(conflict ") {
                    found.push(relative.replace('\\', "/"));
                }
            }
        }
        found.sort();
        found
    }

    fn conflict_copy(&self, folder: &str) -> Option<String> {
        let copy = std::fs::read_dir(self.root.join(folder))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.to_string_lossy().contains("(conflict "))?;
        Some(std::fs::read_to_string(copy).unwrap())
    }
}

/// Move the page's file and save an edit made before the move (`dirty`) or
/// after it.
fn move_and_edit(from: &str, to: &str, key: &str, dirty: bool) {
    let mut session = Session::new(from, key);
    if dirty {
        session.edit();
    }
    std::fs::create_dir_all(session.root.join(to).parent().unwrap()).unwrap();
    std::fs::rename(session.root.join(from), session.root.join(to)).unwrap();
    // The watcher reports both ends of a move as modified.
    session.modified(from);
    session.modified(to);
    session.ticks();
    if !dirty {
        session.edit();
    }
    session.save();

    assert_eq!(session.page_files(), [to], "{from} -> {to}, dirty: {dirty}");
    assert_eq!(session.file(to), "- edited text\n");
}

#[test]
fn moved_journal_stays_loaded_and_is_saved_to_its_new_file() {
    let flat = "journals/2026_03_04.md";
    let by_year = "journals/2026/2026_03_04.md";
    for (from, to) in [(flat, by_year), (by_year, flat)] {
        for dirty in [false, true] {
            move_and_edit(from, to, "2026_03_04", dirty);
        }
    }
}

#[test]
fn page_moved_into_a_mount_is_saved_there() {
    for dirty in [false, true] {
        move_and_edit("pages/Foo.md", "kb/Foo.md", "Foo", dirty);
    }
}

/// Another program copies the file and deletes the original in a later tick.
#[test]
fn page_continues_with_a_copy_when_the_original_is_deleted_later() {
    // The last column is the folder of a conflict copy.
    for (from, to, key, copies) in [
        (
            "journals/2026_03_04.md",
            "pages/2026_03_04.md",
            "2026_03_04",
            "pages",
        ),
        ("README.md", "pages/README.md", "README", "pages"),
        ("kb/Foo.md", "kb/sub/Foo.md", "Foo", "kb/sub"),
    ] {
        for (dirty, copied) in [
            (false, "- text\n"),
            (false, "- other\n"),
            (true, "- text\n"),
            (true, "- other\n"),
        ] {
            let case = format!("{from} -> {to}, dirty: {dirty}, {copied:?}");
            let mut session = Session::new(from, key);
            if dirty {
                session.edit();
            }
            std::fs::create_dir_all(session.root.join(to).parent().unwrap()).unwrap();
            std::fs::write(session.root.join(to), copied).unwrap();
            session.modified(to);
            session.ticks();
            std::fs::remove_file(session.root.join(from)).unwrap();
            session.deleted();
            session.ticks();

            assert!(
                session.executor.document.get_page(&session.key).is_some(),
                "{case}"
            );
            if dirty && copied == "- other\n" {
                let copy = session.conflict_copy(copies);
                assert_eq!(copy.as_deref(), Some("- edited text\n"), "{case}");
                assert_eq!(session.page_text(), "other", "{case}");
            } else {
                assert_eq!(session.conflict_copy(copies), None, "{case}");
            }
            session.edit();
            session.save();

            assert_eq!(session.page_files(), [to], "{case}");
            let expected = match (dirty, copied) {
                (true, "- text\n") => "- edited edited text\n".to_string(),
                _ => copied.replace("- ", "- edited "),
            };
            assert_eq!(session.file(to), expected, "{case}");
        }
    }
}

/// Without an event for the copy, the file at the computed path is found.
#[test]
fn page_continues_with_the_file_at_the_computed_path() {
    let mut session = Session::new("README.md", "README");
    std::fs::rename(
        session.root.join("README.md"),
        session.root.join("pages/README.md"),
    )
    .unwrap();
    session.deleted();
    session.ticks();
    session.edit();
    session.save();

    assert_eq!(session.page_files(), ["pages/README.md"]);
}

#[test]
fn copying_a_mounted_file_leaves_the_page_at_its_file() {
    let mut session = Session::new("kb/Foo.md", "Foo");
    std::fs::create_dir_all(session.root.join("kb/sub")).unwrap();
    std::fs::write(session.root.join("kb/sub/Foo.md"), "- copy\n").unwrap();
    session.modified("kb/sub/Foo.md");
    session.ticks();
    session.edit();
    session.save();

    assert_eq!(session.file("kb/Foo.md"), "- edited text\n");
    assert_eq!(session.file("kb/sub/Foo.md"), "- copy\n");
}

#[test]
fn a_new_mounted_page_takes_over_no_file() {
    let mut session = Session::new("kb/Foo.md", "Foo");
    let document = &mut session.executor.document;
    let key = document.get_or_create_page("New".to_string()).key.clone();
    let page = document.get_page_mut(&key).unwrap();
    page.line_ending = LineEnding::Lf;
    page.origin = PageOrigin::Mounted {
        mount_alias: "kb".to_string(),
        relative_path: "New.md".into(),
    };
    let block = document.create_block_with_text("new");
    document.add_root_block_to_page(&key, block);
    document.mark_page_dirty(&key);
    session.key = key;
    std::fs::create_dir_all(session.root.join("kb/sub")).unwrap();
    std::fs::write(session.root.join("kb/sub/New.md"), "- other\n").unwrap();

    session.modified("kb/sub/New.md");
    session.ticks();
    session.save();

    assert_eq!(session.file("kb/sub/New.md"), "- other\n");
    assert_eq!(session.file("kb/New.md"), "- new\n");
}

#[test]
fn a_page_which_was_only_opened_is_reloaded_without_a_conflict_copy() {
    let files = [
        ("pages/Start.md", "- start\n"),
        ("pages/Foo.md", "- text\n"),
    ];
    let mut session = Session::with_files(&files, "start");
    session.key = PageKey::from_name("foo");
    for command in [
        Command::OpenPageByName {
            query: "Foo".to_string(),
        },
        Command::EnterSelectionMode,
        Command::EnterEditFromSelection,
    ] {
        assert!(session.executor.execute(command).success);
    }

    std::fs::write(session.root.join("pages/Foo.md"), "- changed outside\n").unwrap();
    session.modified("pages/Foo.md");
    session.ticks();

    assert_eq!(session.page_text(), "changed outside");
    let page = session.executor.document.get_page(&session.key).unwrap();
    assert!(!page.dirty);
    assert_eq!(session.conflict_copy("pages"), None);
}

#[test]
fn reopening_a_reloaded_page_selects_a_block_and_keeps_it_clean() {
    let files = [
        ("pages/Start.md", "- start\n"),
        ("pages/Foo.md", "- text\n"),
    ];
    let mut session = Session::with_files(&files, "start");
    session.key = PageKey::from_name("foo");
    let open = |name: &str| Command::OpenPageByName {
        query: name.to_string(),
    };
    for command in [open("Foo"), Command::EnterSelectionMode] {
        assert!(session.executor.execute(command).success);
    }
    // The runtime stores the view before it leaves a page.
    session.executor.save_current_view_state(0);
    assert!(session.executor.execute(open("Start")).success);

    std::fs::write(session.root.join("pages/Foo.md"), "- changed outside\n").unwrap();
    session.modified("pages/Foo.md");
    session.ticks();
    assert!(session.executor.execute(open("Foo")).success);

    let page = session.executor.document.get_page(&session.key).unwrap();
    assert_eq!(session.executor.selected_block(), Some(page.root_blocks[0]));
    assert!(!page.dirty);
}
