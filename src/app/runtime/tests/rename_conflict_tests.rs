//! A rename keeps a change made outside Sinota as a conflict, which the
//! background tick resolves (`spec/95-persistence.md` §7.3,
//! `spec/96-file-reload.md` §4.3).

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use crate::app::runtime::save_pipeline::{flush_autosave_pipeline, maybe_schedule_autosave};
use crate::core::commands::{Command, CommandExecutor};
use crate::core::config::AppConfig;
use crate::core::cursor::Cursor;
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
use crate::core::persistence::load_document;
use crate::core::view_mode::ViewMode;

use super::*;

#[test]
fn background_tick_keeps_both_versions_of_a_renamed_page() {
    for local_edits in [false, true] {
        let workspace = tempfile::tempdir().unwrap();
        let pages = workspace.path().join("pages");
        std::fs::create_dir_all(&pages).unwrap();
        std::fs::write(pages.join("Foo.md"), "- original\n").unwrap();

        let mut config = AppConfig::load_from_path(Path::new(
            "/tmp/sinota-test-rename-conflict-nonexistent.toml",
        ));
        config.reload.enabled = false;
        let document = load_document(workspace.path(), &config).unwrap();
        let block = document
            .get_page(&PageKey::from_name("Foo"))
            .unwrap()
            .root_blocks[0];
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        link_index.borrow_mut().rebuild_from_document(&document);
        let mut executor = CommandExecutor::with_document_and_cursor(
            document,
            Cursor::new(block, 0),
            Rc::clone(&link_index),
            1000,
        );
        executor
            .set_persistence_context(workspace.path().to_path_buf(), config.persistence.clone());
        executor.view_mode = ViewMode::single_page(PageKey::from_name("Foo"));
        let mut runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), workspace.path(), &executor);

        std::fs::write(pages.join("Foo.md"), "- changed outside\n").unwrap();
        if local_edits {
            executor
                .document
                .get_block_mut(&block)
                .unwrap()
                .insert_text(0, "local ");
            executor
                .document
                .mark_page_dirty(&PageKey::from_name("Foo"));
        }
        assert!(
            executor
                .execute(Command::ConfirmRenamePage {
                    new_name: "Bar".to_string(),
                })
                .success
        );
        maybe_schedule_autosave(&config, workspace.path(), &mut executor, &mut runtime_state);
        flush_autosave_pipeline(&config, &mut executor, &mut runtime_state, None);

        process_background_tick(
            &mut config,
            workspace.path(),
            &mut executor,
            &mut runtime_state,
            &link_index,
            None,
        );

        let page = executor
            .document
            .get_page(&PageKey::from_name("Bar"))
            .unwrap();
        assert!(!page.dirty);
        let texts: Vec<String> = page
            .root_blocks
            .iter()
            .map(|id| executor.document.get_block(id).unwrap().text_content())
            .collect();
        assert_eq!(texts, ["changed outside"], "local edits: {local_edits}");
        assert_eq!(
            std::fs::read_to_string(pages.join("Bar.md")).unwrap(),
            "- changed outside\n"
        );
        let copy = std::fs::read_dir(&pages)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.to_string_lossy().contains("(conflict "))
            .expect("conflict copy written");
        let local = if local_edits {
            "local original"
        } else {
            "original"
        };
        assert_eq!(
            std::fs::read_to_string(copy).unwrap(),
            format!("- {local}\n")
        );
    }
}
