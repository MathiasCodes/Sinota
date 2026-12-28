//! Save conflicts at a workspace switch, in particular one that is aborted
//! (`spec/96-file-reload.md` §4.3, `spec/97-workspace-management.md` §5.4).

use std::fs;
use std::path::{Path, PathBuf};

use super::super::*;
use super::SwitchContext;
use crate::app::runtime::background_tick::process_background_tick;
use crate::core::commands::{Command, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, PageKey};
use crate::core::persistence::load_document;

const ID: &str = "7932eb1d-027d-4df5-a4eb-54b2e98bbf31";
const EXTERNAL: &str =
    "- keep\n- external [[Target]]\n  id:: 7932eb1d-027d-4df5-a4eb-54b2e98bbf31\n";

/// Why the switch is aborted.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Abort {
    /// The file of a second changed page cannot be read.
    UnreadablePage,
    /// The conflict copy of a second changed page cannot be written.
    FailedCopy,
    /// The target workspace cannot be opened.
    Target,
}

/// The reasons which can be provoked here: a failed copy needs a read-only
/// directory, which Windows and privileged users do not respect.
fn aborts() -> Vec<Abort> {
    let probe = tempfile::tempdir().unwrap();
    set_writable(probe.path(), false);
    let mut aborts = vec![Abort::UnreadablePage, Abort::Target];
    if fs::write(probe.path().join("probe"), "x").is_err() {
        aborts.push(Abort::FailedCopy);
    }
    set_writable(probe.path(), true);
    aborts
}

fn set_writable(directory: &Path, writable: bool) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if writable { 0o755 } else { 0o555 };
        fs::set_permissions(directory, fs::Permissions::from_mode(mode)).unwrap();
    }
    #[cfg(not(unix))]
    let _ = (directory, writable);
}

/// Workspace with page "First", whose second block has [`ID`], a local page
/// "Second" and a mounted page "Mounted".
struct Fixture {
    source: tempfile::TempDir,
    target: tempfile::TempDir,
    mount: tempfile::TempDir,
    context: SwitchContext,
    first: PageKey,
}

impl Fixture {
    fn new() -> Self {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let mount = tempfile::tempdir().unwrap();
        fs::create_dir_all(source.path().join("pages")).unwrap();
        fs::create_dir_all(source.path().join(".sinota")).unwrap();
        fs::create_dir_all(mount.path().join("notes")).unwrap();
        fs::write(
            source.path().join(".sinota/mounts.toml"),
            format!(
                "[mounts.kb]\npath = {}\n",
                crate::core::mounts::path_to_toml_string_for_tests(mount.path())
            ),
        )
        .unwrap();
        fs::write(
            source.path().join("pages/First.md"),
            format!("- keep\n- local\n  id:: {ID}\n"),
        )
        .unwrap();
        fs::write(source.path().join("pages/Second.md"), "- second\n").unwrap();
        fs::write(mount.path().join("notes/Mounted.md"), "- mounted\n").unwrap();

        let mut context = SwitchContext::new(source.path(), AppConfig::default());
        let document = load_document(source.path(), &context.config).unwrap();
        context
            .link_index
            .borrow_mut()
            .rebuild_from_document(&document);
        context.executor.document = document;
        context.runtime_state.workspace_ready = true;
        Fixture {
            source,
            target,
            mount,
            context,
            first: PageKey::from_name("First"),
        }
    }

    fn first_path(&self) -> PathBuf {
        self.source.path().join("pages/First.md")
    }

    fn page_with_block(&self, text: &str) -> (PageKey, BlockId) {
        let document = &self.context.executor.document;
        let block = document
            .blocks()
            .find(|block| block.text_content() == text)
            .unwrap_or_else(|| panic!("no block {text:?}"))
            .id;
        let page = document.find_page_of_block(&block).unwrap().key.clone();
        (page, block)
    }

    /// Type "my " in front of the block with `text`.
    fn type_before(&mut self, text: &str) {
        let (page, block) = self.page_with_block(text);
        let executor = &mut self.context.executor;
        executor.view_mode = ViewMode::single_page(page);
        executor.set_editor_mode(EditorMode::Edit {
            cursor: Cursor::new(block, 0),
            char_selection: None,
        });
        let insert = Command::InsertText {
            text: "my ".to_string(),
        };
        assert!(executor.execute(insert).success);
    }

    /// Edit the pages, make the switch impossible and try it.
    fn abort_switch(&mut self, abort: Abort, change_first: impl Fn(&Self)) {
        match abort {
            Abort::UnreadablePage => self.type_before("second"),
            Abort::FailedCopy => self.type_before("mounted"),
            Abort::Target => {
                fs::create_dir_all(self.target.path().join(".sinota")).unwrap();
                fs::write(
                    self.target.path().join(".sinota/mounts.toml"),
                    "version = invalid\n",
                )
                .unwrap();
            }
        }
        self.type_before("local");

        change_first(self);
        match abort {
            Abort::UnreadablePage => {
                // A directory in place of the file cannot be read as a page.
                let path = self.source.path().join("pages/Second.md");
                fs::remove_file(&path).unwrap();
                fs::create_dir(&path).unwrap();
            }
            // The copy belongs next to the original.
            Abort::FailedCopy => {
                let notes = self.mount.path().join("notes");
                fs::write(notes.join("Mounted.md"), "- external mounted\n").unwrap();
                set_writable(&notes, false);
            }
            Abort::Target => {}
        }

        let target = self.target.path().to_path_buf();
        self.context.switch_to(&target);

        assert_eq!(self.context.workspace_dir, self.source.path(), "{abort:?}");
        assert!(
            self.context.workspace_switcher.error().is_some(),
            "{abort:?}: the dialog shows the error"
        );
    }

    fn tick(&mut self) {
        let context = &mut self.context;
        process_background_tick(
            &mut context.config,
            &context.workspace_dir,
            &mut context.executor,
            &mut context.runtime_state,
            &context.link_index,
            None,
        );
    }

    fn conflict_copies(&self) -> Vec<(String, String)> {
        fs::read_dir(self.source.path().join("pages"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.to_string_lossy().contains("(conflict "))
            .map(|path| {
                let name = path.file_stem().unwrap().to_string_lossy().into_owned();
                (name, fs::read_to_string(&path).unwrap())
            })
            .collect()
    }

    fn save(&mut self) {
        save_dirty_pages(
            &mut self.context.executor.document,
            self.source.path(),
            &self.context.config,
        )
        .unwrap();
    }

    /// The one conflict copy holds the local text, and the notice names it.
    fn assert_one_announced_copy(&self, abort: Abort) {
        let copies = self.conflict_copies();
        assert_eq!(copies.len(), 1, "{abort:?}: {copies:?}");
        let (name, content) = &copies[0];
        assert!(content.contains("my local"), "{abort:?}: {content}");
        let message = self.context.runtime_state.flash_message.as_deref();
        assert!(
            message.is_some_and(|message| message.contains(name.as_str())),
            "{abort:?}: {message:?}"
        );
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Otherwise the temporary directory cannot be removed.
        set_writable(&self.mount.path().join("notes"), true);
    }
}

#[test]
fn undo_after_an_aborted_switch_keeps_the_external_version() {
    for abort in aborts() {
        let mut fixture = Fixture::new();
        fixture.abort_switch(abort, |fixture| {
            fs::write(fixture.first_path(), EXTERNAL).unwrap();
        });
        assert_eq!(
            fs::read_to_string(fixture.first_path()).unwrap(),
            EXTERNAL,
            "{abort:?}"
        );

        fixture.tick();

        fixture.assert_one_announced_copy(abort);
        let executor = &mut fixture.context.executor;
        assert!(!executor.document.get_page(&fixture.first).unwrap().dirty);
        let external = BlockId::from_str(ID).unwrap();
        let text = |executor: &CommandExecutor| {
            let block = executor.document.get_block(&external).unwrap();
            block.text_content()
        };
        assert_eq!(text(executor), "external [[Target]]", "{abort:?}");
        // The cursor is on a block which exists.
        let cursor = executor.editor_mode().cursor().unwrap().block_id;
        assert!(executor.document.get_block(&cursor).is_some(), "{abort:?}");

        while executor.execute(Command::Undo).success {}
        assert_eq!(text(executor), "external [[Target]]", "{abort:?}");
        assert!(!executor.document.get_page(&fixture.first).unwrap().dirty);

        fixture.save();
        assert_eq!(
            fs::read_to_string(fixture.first_path()).unwrap(),
            EXTERNAL,
            "{abort:?}"
        );
    }
}

#[test]
fn an_aborted_switch_keeps_the_page_which_caused_it() {
    for abort in aborts() {
        let text = match abort {
            Abort::UnreadablePage => "my second",
            Abort::FailedCopy => "my mounted",
            Abort::Target => continue,
        };
        let mut fixture = Fixture::new();
        fixture.abort_switch(abort, |fixture| {
            fs::write(fixture.first_path(), EXTERNAL).unwrap();
        });
        for _ in 0..3 {
            fixture.tick();
        }

        let (page, _) = fixture.page_with_block(text);
        let document = &fixture.context.executor.document;
        assert!(document.get_page(&page).unwrap().dirty, "{abort:?}");
        if abort == Abort::FailedCopy {
            let mounted = fixture.mount.path().join("notes/Mounted.md");
            assert_eq!(fs::read_to_string(mounted).unwrap(), "- external mounted\n");
        }
    }
}

#[test]
fn a_copy_written_before_another_copy_failed_is_reused() {
    if !aborts().contains(&Abort::FailedCopy) {
        return;
    }
    // The order of the conflicts is that of a hash map.
    let mut fixture = (0..100)
        .find_map(|_| {
            let mut fixture = Fixture::new();
            fixture.abort_switch(Abort::FailedCopy, |fixture| {
                fs::write(fixture.first_path(), EXTERNAL).unwrap();
            });
            (fixture.conflict_copies().len() == 1).then_some(fixture)
        })
        .expect("the copy of the first page is written before the other one fails");

    fixture.tick();

    fixture.assert_one_announced_copy(Abort::FailedCopy);
}

#[test]
fn undo_between_an_aborted_switch_and_its_resolution_keeps_every_version() {
    let mut fixture = Fixture::new();
    fixture.abort_switch(Abort::Target, |fixture| {
        fs::write(fixture.first_path(), EXTERNAL).unwrap();
    });
    assert!(fixture.context.executor.execute(Command::Undo).success);

    fixture.tick();

    // The copy written by the switch no longer matches the page.
    let mut copies: Vec<_> = fixture
        .conflict_copies()
        .into_iter()
        .map(|(_, content)| content)
        .collect();
    copies.sort();
    assert_eq!(copies, ["- keep\n- local\n", "- keep\n- my local\n"]);
    fixture.page_with_block("external [[Target]]");
    assert_eq!(fs::read_to_string(fixture.first_path()).unwrap(), EXTERNAL);
}

#[test]
fn an_aborted_switch_removes_an_externally_deleted_page_after_copying_it() {
    for abort in aborts() {
        let mut fixture = Fixture::new();
        fixture.abort_switch(abort, |fixture| {
            fs::remove_file(fixture.first_path()).unwrap();
        });
        // A deletion is confirmed by a second check.
        fixture.tick();
        fixture.tick();

        fixture.assert_one_announced_copy(abort);
        while fixture.context.executor.execute(Command::Undo).success {}
        let document = &fixture.context.executor.document;
        assert!(document.get_page(&fixture.first).is_none(), "{abort:?}");
        assert!(!fixture.first_path().exists(), "{abort:?}");
    }
}

#[test]
fn a_successful_switch_copies_the_local_version_and_announces_it() {
    let mut fixture = Fixture::new();
    fixture.type_before("local");
    fs::write(fixture.first_path(), EXTERNAL).unwrap();

    let target = fixture.target.path().to_path_buf();
    fixture.context.switch_to(&target);

    assert_ne!(fixture.context.workspace_dir, fixture.source.path());
    fixture.assert_one_announced_copy(Abort::Target);
    assert_eq!(fs::read_to_string(fixture.first_path()).unwrap(), EXTERNAL);
    let runtime_state = &fixture.context.runtime_state;
    assert!(runtime_state.conflict_blocked_pages.is_empty());
    assert!(runtime_state.conflict_copy_records.is_empty());
}

#[test]
fn a_switch_copies_the_edits_over_an_unloadable_file_and_reuses_the_copy() {
    let mut fixture = Fixture::new();
    let unloadable = [0xffu8, 0xfe];
    fixture.abort_switch(Abort::Target, |fixture| {
        fs::write(fixture.first_path(), unloadable).unwrap();
    });
    let target = fixture.target.path().to_path_buf();

    for _ in 0..3 {
        fixture.tick();
    }
    // The copy exists, so the error names it.
    fixture.assert_one_announced_copy(Abort::Target);
    fixture.context.switch_to(&target);
    assert_eq!(fixture.conflict_copies().len(), 1);

    // Renamed in Sinota, it is still the copy.
    let old_name = fixture.conflict_copies()[0].0.clone();
    let old_key = PageKey::from_name(&old_name);
    let context = &mut fixture.context;
    context.executor.view_mode = ViewMode::single_page(old_key.clone());
    let persistence = context.config.persistence.clone();
    context
        .executor
        .set_persistence_context(context.workspace_dir.clone(), persistence);
    let rename = Command::ConfirmRenamePage {
        new_name: "Kept".to_string(),
    };
    assert!(context.executor.execute(rename).success);
    crate::app::runtime::conflict_resolution::follow_renamed_page(
        &context.config,
        &context.workspace_dir,
        &context.executor.document,
        &mut context.runtime_state,
        &old_key,
        &PageKey::from_name("Kept"),
    );
    let kept = fixture.source.path().join("pages/Kept.md");
    assert!(kept.exists());
    fixture.context.switch_to(&target);
    assert_eq!(fixture.conflict_copies(), []);

    // Deleted, it is written again.
    fs::remove_file(kept).unwrap();
    fixture.context.switch_to(&target);
    assert_eq!(fixture.conflict_copies().len(), 1);
    assert_eq!(fs::read(fixture.first_path()).unwrap(), unloadable);
}
