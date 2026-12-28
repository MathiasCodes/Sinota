//! File events which arrive while a save of the page is running
//! (`spec/96-file-reload.md` §4.3).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::app::runtime::background_tick::process_background_tick;
use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;
use crate::core::document::BlockId;
use crate::core::index::LinkIndex;
use crate::core::persistence::{page_file_path, save_page};

use super::*;

struct Fixture {
    temp_dir: tempfile::TempDir,
    config: AppConfig,
    executor: CommandExecutor,
    runtime_state: AppRuntimeState,
    link_index: Rc<RefCell<LinkIndex>>,
}

struct TestPage {
    key: PageKey,
    block: BlockId,
    path: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp_dir = tempfile::tempdir().unwrap();
        let mut config =
            AppConfig::load_from_path(&temp_dir.path().join("nonexistent-config.toml"));
        config.reload.enabled = false;
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), temp_dir.path(), &executor);
        Self {
            temp_dir,
            config,
            executor,
            runtime_state,
            link_index,
        }
    }

    /// A saved, clean page with the one block `text`.
    fn saved_page(&mut self, name: &str) -> TestPage {
        let document = &mut self.executor.document;
        let key = document.get_or_create_page(name.to_string()).key.clone();
        let block = document.create_block_with_text("text");
        assert!(document.add_root_block_to_page(&key, block));
        save_page(document, &key, self.temp_dir.path(), &self.config).unwrap();
        document.mark_page_clean(&key);
        let path = page_file_path(
            &key,
            name,
            self.temp_dir.path(),
            &self.config.persistence,
            false,
        )
        .unwrap();
        TestPage { key, block, path }
    }

    fn edit(&mut self, page: &TestPage, text: &str) {
        let block = self.executor.document.get_block_mut(&page.block).unwrap();
        let len = block.text_len_bytes();
        block.delete_text(0, len);
        block.insert_text(0, text);
        self.executor.document.mark_page_dirty(&page.key);
    }

    fn autosave(&mut self) {
        maybe_schedule_autosave(
            &self.config,
            self.temp_dir.path(),
            &mut self.executor,
            &mut self.runtime_state,
        );
    }

    /// Wait until the worker is done, without applying its completion: the
    /// save still counts as running.
    fn finish_writing(&mut self) -> AutosaveCompletion {
        self.runtime_state
            .save_pipeline
            .wait_for_completion()
            .expect("a running autosave")
    }

    fn apply(&mut self, completion: AutosaveCompletion) {
        apply_autosave_completion(
            &self.config,
            &mut self.executor,
            &mut self.runtime_state,
            None,
            completion,
        );
    }

    fn event(&mut self, page: &TestPage) {
        self.runtime_state
            .pending_file_events
            .push_back(FileEvent::Modified(
                page.key.as_str().to_string(),
                page.path.clone(),
            ));
    }

    fn tick(&mut self) {
        process_background_tick(
            &mut self.config,
            self.temp_dir.path(),
            &mut self.executor,
            &mut self.runtime_state,
            &self.link_index,
            None,
        );
    }

    fn text(&self, page: &TestPage) -> String {
        let block = self.executor.document.get_block(&page.block);
        let block = block.or_else(|| {
            let loaded = self.executor.document.get_page(&page.key)?;
            self.executor.document.get_block(&loaded.root_blocks[0])
        });
        block.unwrap().text.to_string()
    }

    fn is_dirty(&self, page: &TestPage) -> bool {
        self.executor.document.get_page(&page.key).unwrap().dirty
    }

    fn copies(&self) -> Vec<String> {
        let pages_dir = self
            .temp_dir
            .path()
            .join(&self.config.persistence.pages_directory);
        std::fs::read_dir(pages_dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.to_string_lossy().contains("(conflict "))
            .map(|path| std::fs::read_to_string(path).unwrap())
            .collect()
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// A page whose edit `edited text` has been written, but whose save has not
/// completed yet.
fn written_but_pending() -> (Fixture, TestPage, AutosaveCompletion) {
    let mut fixture = Fixture::new();
    let page = fixture.saved_page("Alpha");
    fixture.edit(&page, "edited text");
    fixture.autosave();
    let completion = fixture.finish_writing();
    assert!(read(&page.path).contains("edited text"));
    (fixture, page, completion)
}

#[test]
fn former_text_restored_during_a_save_is_loaded_afterwards() {
    let (mut fixture, page, completion) = written_but_pending();
    std::fs::write(&page.path, "- text\n").unwrap();
    fixture.event(&page);

    fixture.tick();
    assert_eq!(fixture.text(&page), "edited text");

    fixture.apply(completion);
    fixture.tick();
    assert_eq!(fixture.text(&page), "text");
    assert!(!fixture.is_dirty(&page));
    assert!(fixture.copies().is_empty());
}

#[test]
fn change_during_a_save_is_loaded_without_a_copy() {
    let (mut fixture, page, completion) = written_but_pending();
    std::fs::write(&page.path, "- outside\n").unwrap();
    fixture.event(&page);

    fixture.tick();
    fixture.apply(completion);
    fixture.tick();

    assert_eq!(fixture.text(&page), "outside");
    assert!(!fixture.is_dirty(&page));
    assert!(fixture.copies().is_empty());
}

#[test]
fn edit_during_a_save_is_copied_once_and_not_saved_first() {
    let (mut fixture, page, completion) = written_but_pending();
    std::fs::write(&page.path, "- outside\n").unwrap();
    fixture.event(&page);
    fixture.tick();
    fixture.edit(&page, "newer text");
    fixture.apply(completion);

    fixture.autosave();
    assert!(!fixture.runtime_state.save_pipeline.has_in_flight_autosave());
    assert!(fixture.runtime_state.pending_local_saves.is_empty());

    fixture.tick();
    fixture.tick();
    let copies = fixture.copies();
    assert_eq!(copies.len(), 1);
    assert!(copies[0].contains("newer text"));
    assert_eq!(fixture.text(&page), "outside");
    assert_eq!(read(&page.path), "- outside\n");
}

#[test]
fn event_for_what_the_running_save_writes_is_dropped() {
    let (mut fixture, page, completion) = written_but_pending();
    fixture.event(&page);

    fixture.tick();
    assert!(fixture.runtime_state.pending_file_events.is_empty());

    fixture.apply(completion);
    assert_eq!(fixture.text(&page), "edited text");
    assert!(!fixture.is_dirty(&page));
    assert!(fixture.copies().is_empty());
}

#[test]
fn event_is_handled_after_a_failed_save() {
    let (mut fixture, page, mut completion) = written_but_pending();
    std::fs::write(&page.path, "- outside\n").unwrap();
    fixture.event(&page);
    fixture.tick();

    completion.saved_pages.clear();
    completion.failed.push(SaveFailure {
        page_key: page.key.clone(),
        error: "disk full".to_string(),
    });
    fixture.apply(completion);
    fixture.tick();

    assert_eq!(fixture.text(&page), "outside");
    let copies = fixture.copies();
    assert_eq!(copies.len(), 1);
    assert!(copies[0].contains("edited text"));
}

#[test]
fn event_is_handled_after_a_save_which_met_a_conflict() {
    let mut fixture = Fixture::new();
    let page = fixture.saved_page("Alpha");
    fixture.edit(&page, "edited text");
    std::fs::write(&page.path, "- outside\n").unwrap();
    fixture.autosave();
    let completion = fixture.finish_writing();
    assert_eq!(completion.conflicts.len(), 1);
    fixture.event(&page);
    fixture.tick();
    assert_eq!(fixture.text(&page), "edited text");

    fixture.apply(completion);
    fixture.tick();
    fixture.tick();

    assert_eq!(fixture.text(&page), "outside");
    let copies = fixture.copies();
    assert_eq!(copies.len(), 1);
    assert!(copies[0].contains("edited text"));
}

#[test]
fn completion_keeps_a_base_which_changed_since_the_save_was_prepared() {
    let (mut fixture, page, completion) = written_but_pending();
    let newer = fixture.executor.document.get_page_mut(&page.key).unwrap();
    newer.file_signature = None;

    fixture.apply(completion);

    let loaded = fixture.executor.document.get_page(&page.key).unwrap();
    assert_eq!(loaded.file_signature, None);
    assert!(loaded.dirty);
}

#[test]
fn events_of_other_pages_are_not_held_back() {
    let mut fixture = Fixture::new();
    let alpha = fixture.saved_page("Alpha");
    let beta = fixture.saved_page("Beta");
    fixture.edit(&alpha, "edited text");
    fixture.autosave();
    let completion = fixture.finish_writing();
    std::fs::write(&beta.path, "- outside\n").unwrap();
    fixture.event(&beta);

    fixture.tick();
    assert_eq!(fixture.text(&beta), "outside");
    fixture.apply(completion);
}
