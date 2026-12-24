//! A page rename saves the rewritten links of all pages
//! (`spec/95-persistence.md` §7.3).

use crate::core::commands::{Command, CommandExecutor};
use crate::core::config::AppConfig;
use crate::core::cursor::Cursor;
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
use crate::core::persistence::{SaveConflictKind, load_document, save_dirty_pages};
use crate::core::view_mode::ViewMode;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

/// Workspace with page "Foo", which is shown and renamed.
struct Fixture {
    workspace: tempfile::TempDir,
    executor: CommandExecutor,
}

impl Fixture {
    /// `files` are paths below the workspace and their Markdown.
    fn new(files: &[(&str, &str)]) -> Self {
        let workspace = tempfile::tempdir().unwrap();
        for folder in ["pages", "journals/2025"] {
            std::fs::create_dir_all(workspace.path().join(folder)).unwrap();
        }
        for (path, markdown) in files {
            std::fs::write(workspace.path().join(path), markdown).unwrap();
        }

        let document = load_document(workspace.path(), &AppConfig::default()).unwrap();
        let page = PageKey::from_name("Foo");
        let first = document.get_page(&page).unwrap().root_blocks[0];
        let index = Rc::new(RefCell::new(LinkIndex::new()));
        index.borrow_mut().rebuild_from_document(&document);
        let mut executor =
            CommandExecutor::with_document_and_cursor(document, Cursor::new(first, 0), index, 1000);
        executor.set_persistence_context(
            workspace.path().to_path_buf(),
            AppConfig::default().persistence,
        );
        executor.view_mode = ViewMode::single_page(page);
        assert_eq!(executor.document.dirty_page_count(), 0);
        Fixture {
            workspace,
            executor,
        }
    }

    fn rename(&mut self, new_name: &str) {
        let result = self.executor.execute(Command::ConfirmRenamePage {
            new_name: new_name.to_string(),
        });
        assert!(result.success);
    }

    fn changed_pages(&self) -> BTreeSet<String> {
        let pages = self.executor.document.pages();
        pages
            .filter(|page| page.dirty)
            .map(|page| page.display_name.clone())
            .collect()
    }

    /// Save as the application does.
    fn save(&mut self) {
        let report = save_dirty_pages(
            &mut self.executor.document,
            self.workspace.path(),
            &AppConfig::default(),
        )
        .unwrap();
        assert!(report.conflicts.is_empty(), "{:?}", report.conflicts);
    }

    fn file(&self, path: &str) -> String {
        std::fs::read_to_string(self.workspace.path().join(path)).unwrap()
    }
}

#[test]
fn rename_saves_the_links_of_every_page() {
    let mut fixture = Fixture::new(&[
        ("pages/Foo.md", "- target, see [[Foo]]\n"),
        ("pages/Nested.md", "- one\n    - two [Label]([[foo]])\n"),
        ("pages/Property.md", "ref:: [[Foo]]\n- text\n"),
        ("journals/2026_03_04.md", "- met [[Foo]]\n"),
        ("pages/Other.md", "- Foo and [[Food]]\n"),
    ]);

    fixture.rename("Bar");

    let expected = ["2026-03-04", "Bar", "Nested", "Property"].map(str::to_string);
    assert_eq!(fixture.changed_pages(), BTreeSet::from(expected));

    fixture.save();

    assert_eq!(fixture.file("pages/Bar.md"), "- target, see [[Bar]]\n");
    assert_eq!(
        fixture.file("pages/Nested.md"),
        "- one\n    - two [Label]([[Bar]])\n"
    );
    assert_eq!(fixture.file("pages/Property.md"), "ref:: [[Bar]]\n- text\n");
    assert_eq!(fixture.file("journals/2026_03_04.md"), "- met [[Bar]]\n");
    assert_eq!(fixture.file("pages/Other.md"), "- Foo and [[Food]]\n");
    assert!(!fixture.workspace.path().join("pages/Foo.md").exists());
}

/// The external version must not become the agreed base of the renamed page
/// (`spec/96-file-reload.md` §4.3).
#[test]
fn save_after_rename_reports_a_change_made_outside_as_conflict() {
    for local_edits in [false, true] {
        let mut fixture = Fixture::new(&[("pages/Foo.md", "- target\n")]);
        let external = "- changed outside Sinota\n";
        std::fs::write(fixture.workspace.path().join("pages/Foo.md"), external).unwrap();
        if local_edits {
            let block = fixture.executor.cursor_block_id();
            let document = &mut fixture.executor.document;
            document
                .get_block_mut(&block)
                .unwrap()
                .insert_text(0, "local ");
            document.mark_page_dirty(&PageKey::from_name("Foo"));
        }

        fixture.rename("Bar");
        let report = save_dirty_pages(
            &mut fixture.executor.document,
            fixture.workspace.path(),
            &AppConfig::default(),
        )
        .unwrap();

        let conflicts: Vec<_> = report
            .conflicts
            .iter()
            .map(|conflict| (conflict.page_key.clone(), conflict.kind))
            .collect();
        assert_eq!(
            conflicts,
            [(PageKey::from_name("Bar"), SaveConflictKind::Modified)],
            "local edits: {local_edits}"
        );
        assert_eq!(fixture.file("pages/Bar.md"), external);
        assert!(!fixture.workspace.path().join("pages/Foo.md").exists());
    }
}

#[test]
fn save_after_rename_of_an_unchanged_file_has_no_conflict() {
    let mut fixture = Fixture::new(&[("pages/Foo.md", "- target\n")]);

    fixture.rename("Bar");
    fixture.save();

    assert_eq!(fixture.file("pages/Bar.md"), "- target\n");
    assert!(!fixture.workspace.path().join("pages/Foo.md").exists());
    let block = fixture.executor.cursor_block_id();
    let document = &mut fixture.executor.document;
    document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, "renamed ");
    document.mark_page_dirty(&PageKey::from_name("Bar"));
    fixture.save();
    assert_eq!(fixture.file("pages/Bar.md"), "- renamed target\n");
}

/// Files where a new page would not be put.
#[test]
fn rename_saves_the_links_in_pages_outside_the_computed_path() {
    let elsewhere = ["README.md", "journals/2025/2025_12_20.md"];
    let mut fixture = Fixture::new(&[
        ("pages/Foo.md", "- target\n"),
        (elsewhere[0], "- see [[Foo]]\n"),
        (elsewhere[1], "- see [[Foo]]\n"),
    ]);

    fixture.rename("Bar");
    fixture.save();

    for path in elsewhere {
        assert_eq!(fixture.file(path), "- see [[Bar]]\n");
    }
    assert!(!fixture.workspace.path().join("pages/README.md").exists());
}

#[test]
fn rename_keeps_the_folder_of_a_page() {
    let mut fixture = Fixture::new(&[("Foo.md", "- target\n")]);

    fixture.rename("Bar");
    fixture.save();

    assert_eq!(fixture.file("Bar.md"), "- target\n");
    assert!(!fixture.workspace.path().join("Foo.md").exists());
    assert!(!fixture.workspace.path().join("pages/Bar.md").exists());
}

#[test]
fn rename_does_not_overwrite_a_file_in_the_folder_of_the_page() {
    let mut fixture = Fixture::new(&[("Foo.md", "- target\n")]);
    std::fs::write(fixture.workspace.path().join("Bar.md"), "- other\n").unwrap();

    let result = fixture.executor.execute(Command::ConfirmRenamePage {
        new_name: "Bar".to_string(),
    });

    assert!(!result.success);
    assert_eq!(fixture.file("Foo.md"), "- target\n");
    assert_eq!(fixture.file("Bar.md"), "- other\n");
}

#[test]
fn delete_removes_the_file_the_page_was_loaded_from() {
    let mut fixture = Fixture::new(&[("Foo.md", "- target\n")]);
    let mut persistence = AppConfig::default().persistence;
    persistence.delete.strategy = crate::core::config::DeleteStrategy::HardDelete;
    fixture
        .executor
        .set_persistence_context(fixture.workspace.path().to_path_buf(), persistence);

    assert!(fixture.executor.execute(Command::ConfirmDeletePage).success);

    assert!(!fixture.workspace.path().join("Foo.md").exists());
}

#[test]
fn move_to_another_workspace_removes_the_source_file() {
    for target_is_mount in [false, true] {
        let target_dir = tempfile::tempdir().unwrap();
        // Mount paths are compared as resolved.
        let target = std::fs::canonicalize(target_dir.path()).unwrap();
        let mut fixture = Fixture::new(&[("Foo.md", "- target\n")]);
        if target_is_mount {
            let path = crate::core::mounts::path_to_toml_string_for_tests(&target);
            std::fs::create_dir_all(fixture.workspace.path().join(".sinota")).unwrap();
            std::fs::write(
                fixture.workspace.path().join(".sinota/mounts.toml"),
                format!("[mounts.kb]\npath = {path}\n"),
            )
            .unwrap();
        }

        let result = fixture
            .executor
            .execute(Command::ConfirmMovePageToWorkspace {
                target_workspace_path: target.clone(),
                target_workspace_creation_confirmed: true,
                keep_placeholder_page: false,
                linked_page_keys: Vec::new(),
                placeholder_text: None,
            });

        assert!(result.success);
        assert!(!fixture.workspace.path().join("Foo.md").exists());
        let moved = target.join("pages/Foo.md");
        assert_eq!(std::fs::read_to_string(&moved).unwrap(), "- target\n");
        // A move into a mount keeps the page, which is now saved there.
        if target_is_mount {
            let page = fixture
                .executor
                .document
                .get_page(&PageKey::from_name("Foo"))
                .unwrap();
            let path = crate::core::persistence::page_file_path_for_page(
                page,
                fixture.workspace.path(),
                &AppConfig::default().persistence,
                false,
            )
            .unwrap();
            assert_eq!(path, moved);
        }
    }
}

/// Saving would write the whole file in the form Sinota uses.
#[test]
#[cfg(not(windows))]
fn rename_does_not_save_a_page_which_has_the_new_name_already() {
    let markdown = "# Heading\n\nsee [[FOO]]\n\n* star\n";
    let mut fixture = Fixture::new(&[("pages/Foo.md", "- target\n"), ("pages/Links.md", markdown)]);

    fixture.rename("FOO");

    assert_eq!(fixture.changed_pages(), BTreeSet::from(["FOO".to_string()]));
    fixture.save();
    assert_eq!(fixture.file("pages/Links.md"), markdown);
}

/// Autosave marks a page as saved only if it did not change since the save was
/// prepared, which it recognises by the generation of the page.
#[test]
fn save_prepared_before_the_rename_does_not_cover_the_new_links() {
    // With "FOO" the page key stays the same. On Windows this rename fails,
    // because the page's own file counts as an existing target.
    let other_case = if cfg!(windows) { "C" } else { "FOO" };
    for new_name in ["Bar", other_case] {
        let mut fixture = Fixture::new(&[
            ("pages/Foo.md", "- target, see [[Foo]]\n"),
            ("pages/Links.md", "- see [[Foo]]\n"),
        ]);
        let document = &mut fixture.executor.document;
        let keys = ["Foo", "Links"].map(PageKey::from_name);
        for key in &keys {
            document.mark_page_dirty(key);
        }
        let prepared = keys.map(|key| {
            let generation = document.get_page(&key).unwrap().dirty_generation;
            (key, generation)
        });

        fixture.rename(new_name);
        for (key, generation) in &prepared {
            let document = &mut fixture.executor.document;
            document.mark_page_clean_if_generation(key, *generation);
        }

        assert_eq!(
            fixture.changed_pages(),
            BTreeSet::from([new_name.to_string(), "Links".to_string()])
        );
        fixture.save();
        assert_eq!(
            fixture.file("pages/Links.md"),
            format!("- see [[{new_name}]]\n")
        );
    }
}
