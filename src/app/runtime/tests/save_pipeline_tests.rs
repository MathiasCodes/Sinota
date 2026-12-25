use std::cell::RefCell;
use std::path::Path;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Instant, SystemTime};

use crate::core::commands::{Command, CommandExecutor};
use crate::core::config::AppConfig;
use crate::core::document::FileSignature;
use crate::core::index::LinkIndex;
use crate::core::persistence::{file_signature_from_path, write_prepared_page_save};
use crate::core::view_mode::ViewMode;

use super::*;

fn setup_runtime() -> (
    tempfile::TempDir,
    AppConfig,
    CommandExecutor,
    AppRuntimeState,
    PageKey,
    crate::core::document::BlockId,
) {
    let temp_dir = tempfile::tempdir().unwrap();
    let mut config =
        AppConfig::load_from_path(Path::new("/tmp/sinota-test-save-pipeline-nonexistent.toml"));
    config.reload.enabled = false;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    let page_key = executor
        .document
        .get_or_create_page("Alpha".to_string())
        .key
        .clone();
    let block_id = executor.document.create_block_with_text("hello");
    assert!(
        executor
            .document
            .add_root_block_to_page(&page_key, block_id)
    );
    executor.document.mark_page_dirty(&page_key);

    let runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), temp_dir.path(), &executor);

    (
        temp_dir,
        config,
        executor,
        runtime_state,
        page_key,
        block_id,
    )
}

#[test]
fn dual_pane_autosave_preparation_requests_each_dirty_page_once() {
    let (temp_dir, config, mut executor, _runtime_state, page_key, _block_id) = setup_runtime();
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );

    let second_key = executor
        .document
        .get_or_create_page("Beta".to_string())
        .key
        .clone();
    let second_block = executor.document.create_block_with_text("beta");
    assert!(
        executor
            .document
            .add_root_block_to_page(&second_key, second_block)
    );
    executor.document.mark_page_dirty(&second_key);

    let request = prepare_autosave_request(
        &mut executor.document,
        temp_dir.path(),
        &config,
        &std::collections::HashMap::new(),
        &Default::default(),
    )
    .unwrap()
    .expect("both dirty pages should produce one shared autosave request");
    assert_eq!(request.pages.len(), 2);
    assert_eq!(
        request
            .pages
            .iter()
            .filter(|page| page.prepared.page_key == page_key)
            .count(),
        1
    );
    assert_eq!(
        request
            .pages
            .iter()
            .filter(|page| page.prepared.page_key == second_key)
            .count(),
        1
    );
}

#[test]
fn apply_autosave_completion_clears_dirty_and_queues_git_sync_when_generation_matches() {
    let (_temp_dir, mut config, mut executor, mut runtime_state, page_key, _block_id) =
        setup_runtime();
    config.git.auto_commit_push_on_autosave = true;
    runtime_state.last_change_time = Some(Instant::now());

    let dirty_generation = executor
        .document
        .get_page(&page_key)
        .unwrap()
        .dirty_generation;

    apply_autosave_completion(
        &config,
        &mut executor,
        &mut runtime_state,
        None,
        AutosaveCompletion {
            total_pages: 1,
            requested_pages: vec![RequestedAutosavePage {
                page_key: page_key.clone(),
                dirty_generation,
            }],
            saved_pages: vec![CompletedAutosavePage {
                page_key: page_key.clone(),
                dirty_generation,
                signature: None,
                warnings: Vec::new(),
            }],
            conflicts: Vec::new(),
            error: None,
        },
    );

    assert!(
        !executor.document.get_page(&page_key).unwrap().dirty,
        "matching generation should clear dirty state"
    );
    assert!(
        runtime_state.last_change_time.is_none(),
        "clean document should clear autosave timer"
    );
    assert!(
        runtime_state.pending_autosave_git_sync,
        "clean autosave completion should queue git follow-up"
    );
}

#[test]
fn apply_autosave_completion_keeps_dirty_when_page_changed_after_snapshot() {
    let (_temp_dir, mut config, mut executor, mut runtime_state, page_key, block_id) =
        setup_runtime();
    config.git.auto_commit_push_on_autosave = true;
    runtime_state.last_change_time = Some(Instant::now());

    let stale_generation = executor
        .document
        .get_page(&page_key)
        .unwrap()
        .dirty_generation;
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(5, " world");
    executor.document.mark_page_dirty(&page_key);

    apply_autosave_completion(
        &config,
        &mut executor,
        &mut runtime_state,
        None,
        AutosaveCompletion {
            total_pages: 1,
            requested_pages: vec![RequestedAutosavePage {
                page_key: page_key.clone(),
                dirty_generation: stale_generation,
            }],
            saved_pages: vec![CompletedAutosavePage {
                page_key: page_key.clone(),
                dirty_generation: stale_generation,
                signature: None,
                warnings: Vec::new(),
            }],
            conflicts: Vec::new(),
            error: None,
        },
    );

    assert!(
        executor.document.get_page(&page_key).unwrap().dirty,
        "newer edits must keep the page dirty"
    );
    assert!(
        runtime_state.last_change_time.is_some(),
        "dirty document should keep autosave timer active"
    );
    assert!(
        !runtime_state.pending_autosave_git_sync,
        "git follow-up must wait until the latest edits are durable"
    );
}

#[test]
fn apply_autosave_completion_keeps_dirty_on_error() {
    let (_temp_dir, config, mut executor, mut runtime_state, page_key, _block_id) = setup_runtime();
    let dirty_generation = executor
        .document
        .get_page(&page_key)
        .unwrap()
        .dirty_generation;

    apply_autosave_completion(
        &config,
        &mut executor,
        &mut runtime_state,
        None,
        AutosaveCompletion {
            total_pages: 1,
            requested_pages: vec![RequestedAutosavePage {
                page_key: page_key.clone(),
                dirty_generation,
            }],
            saved_pages: Vec::new(),
            conflicts: Vec::new(),
            error: Some("write failed".to_string()),
        },
    );

    assert!(
        executor.document.get_page(&page_key).unwrap().dirty,
        "failed autosave must leave dirty state intact for retry"
    );
    assert!(
        !runtime_state.pending_autosave_git_sync,
        "failed autosave must not queue git follow-up"
    );
}

#[test]
fn apply_autosave_completion_queues_git_sync_for_mounted_page_autosave() {
    let (_temp_dir, mut config, mut executor, mut runtime_state, local_page_key, _block_id) =
        setup_runtime();
    config.git.auto_commit_push_on_autosave = true;
    let local_dirty_generation = executor
        .document
        .get_page(&local_page_key)
        .unwrap()
        .dirty_generation;
    executor
        .document
        .mark_page_clean_if_generation(&local_page_key, local_dirty_generation);

    let mounted_key = executor
        .document
        .get_or_create_page("Mounted Alpha".to_string())
        .key
        .clone();
    if let Some(page) = executor.document.get_page_mut(&mounted_key) {
        page.origin = crate::core::document::PageOrigin::Mounted {
            mount_alias: "kb".to_string(),
            relative_path: PathBuf::from("Mounted Alpha.md"),
        };
    }
    let mounted_block = executor.document.create_block_with_text("mounted");
    assert!(
        executor
            .document
            .add_root_block_to_page(&mounted_key, mounted_block)
    );
    executor.document.mark_page_dirty(&mounted_key);

    let dirty_generation = executor
        .document
        .get_page(&mounted_key)
        .unwrap()
        .dirty_generation;

    apply_autosave_completion(
        &config,
        &mut executor,
        &mut runtime_state,
        None,
        AutosaveCompletion {
            total_pages: 1,
            requested_pages: vec![RequestedAutosavePage {
                page_key: mounted_key.clone(),
                dirty_generation,
            }],
            saved_pages: vec![CompletedAutosavePage {
                page_key: mounted_key,
                dirty_generation,
                signature: None,
                warnings: Vec::new(),
            }],
            conflicts: Vec::new(),
            error: None,
        },
    );

    assert!(
        runtime_state.pending_autosave_git_sync,
        "successful mounted-page autosave must queue autosave git follow-up"
    );
}

#[test]
fn register_pending_local_saves_tracks_expected_payload_signature() {
    let (temp_dir, config, mut executor, mut runtime_state, page_key, _block_id) = setup_runtime();

    let request = prepare_autosave_request(
        &mut executor.document,
        temp_dir.path(),
        &config,
        &std::collections::HashMap::new(),
        &Default::default(),
    )
    .unwrap()
    .unwrap();
    let expected_page = request
        .pages
        .iter()
        .find(|page| page.prepared.page_key == page_key)
        .unwrap();

    register_pending_local_saves(&mut runtime_state, &request);

    let pending = runtime_state.pending_local_saves.get(&page_key).unwrap();
    assert_eq!(pending.dirty_generation, expected_page.dirty_generation);
    assert_eq!(
        pending.content_hash,
        expected_page.prepared.expected_content_hash
    );
    assert_eq!(
        pending.size_bytes,
        expected_page.prepared.expected_size_bytes
    );
}

#[test]
fn apply_autosave_completion_clears_pending_local_save_after_failure() {
    let (temp_dir, config, mut executor, mut runtime_state, page_key, _block_id) = setup_runtime();

    let request = prepare_autosave_request(
        &mut executor.document,
        temp_dir.path(),
        &config,
        &std::collections::HashMap::new(),
        &Default::default(),
    )
    .unwrap()
    .unwrap();
    let requested_pages = requested_pages_from_request(&request);
    register_pending_local_saves(&mut runtime_state, &request);

    apply_autosave_completion(
        &config,
        &mut executor,
        &mut runtime_state,
        None,
        AutosaveCompletion {
            total_pages: requested_pages.len(),
            requested_pages,
            saved_pages: Vec::new(),
            conflicts: Vec::new(),
            error: Some("write failed".to_string()),
        },
    );

    assert!(
        !runtime_state.pending_local_saves.contains_key(&page_key),
        "failed autosave must not leave stale suppression metadata behind"
    );
}

#[test]
fn start_autosave_request_clears_pending_local_save_when_worker_is_unavailable() {
    let (temp_dir, config, mut executor, mut runtime_state, page_key, _block_id) = setup_runtime();
    runtime_state.save_pipeline.shutdown();

    let request = prepare_autosave_request(
        &mut executor.document,
        temp_dir.path(),
        &config,
        &std::collections::HashMap::new(),
        &Default::default(),
    )
    .unwrap()
    .unwrap();

    let error = start_autosave_request(&mut runtime_state, request).unwrap_err();
    assert!(error.contains("autosave worker unavailable"));
    assert!(
        !runtime_state.pending_local_saves.contains_key(&page_key),
        "queue failure must roll back pending own-save metadata"
    );
}

#[test]
fn prepared_autosave_request_records_expected_signature_for_rendered_payload() {
    let (temp_dir, config, mut executor, _runtime_state, page_key, _block_id) = setup_runtime();

    let request = prepare_autosave_request(
        &mut executor.document,
        temp_dir.path(),
        &config,
        &std::collections::HashMap::new(),
        &Default::default(),
    )
    .unwrap()
    .unwrap();
    let prepared = &request
        .pages
        .iter()
        .find(|page| page.prepared.page_key == page_key)
        .unwrap()
        .prepared;

    std::fs::create_dir_all(prepared.path.parent().unwrap()).unwrap();
    std::fs::write(&prepared.path, prepared.rendered_markdown.as_bytes()).unwrap();

    let signature = file_signature_from_path(&prepared.path).unwrap();
    assert_eq!(signature.size_bytes, prepared.expected_size_bytes);
    assert_eq!(signature.content_hash, prepared.expected_content_hash);
}

#[test]
fn prepared_autosave_request_for_crlf_page_records_signature_of_crlf_payload() {
    let (temp_dir, config, mut executor, _runtime_state, page_key, _block_id) = setup_runtime();
    executor
        .document
        .get_page_mut(&page_key)
        .unwrap()
        .line_ending = crate::core::document::LineEnding::Crlf;

    let request = prepare_autosave_request(
        &mut executor.document,
        temp_dir.path(),
        &config,
        &std::collections::HashMap::new(),
        &Default::default(),
    )
    .unwrap()
    .unwrap();
    let prepared = &request
        .pages
        .iter()
        .find(|page| page.prepared.page_key == page_key)
        .unwrap()
        .prepared;
    assert_eq!(prepared.rendered_markdown, "- hello\r\n");

    let signature = write_prepared_page_save(prepared).unwrap().unwrap();
    assert_eq!(signature.size_bytes, prepared.expected_size_bytes);
    assert_eq!(signature.content_hash, prepared.expected_content_hash);
    assert_eq!(std::fs::read(&prepared.path).unwrap(), b"- hello\r\n");
}

#[test]
fn flush_autosave_pipeline_waits_for_in_flight_and_discards_queued_snapshot() {
    let (temp_dir, config, mut executor, mut runtime_state, page_key, block_id) = setup_runtime();

    let initial_request = prepare_autosave_request(
        &mut executor.document,
        temp_dir.path(),
        &config,
        &std::collections::HashMap::new(),
        &Default::default(),
    )
    .unwrap()
    .unwrap();
    runtime_state
        .save_pipeline
        .start_autosave(initial_request)
        .expect("initial autosave should queue");

    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(5, " updated");
    executor.document.mark_page_dirty(&page_key);

    let queued_request = prepare_autosave_request(
        &mut executor.document,
        temp_dir.path(),
        &config,
        &std::collections::HashMap::new(),
        &Default::default(),
    )
    .unwrap()
    .unwrap();
    runtime_state.save_pipeline.queue_autosave(queued_request);

    flush_autosave_pipeline(&config, &mut executor, &mut runtime_state, None);

    assert!(
        !runtime_state.save_pipeline.has_in_flight_autosave(),
        "flush should wait for the running autosave"
    );
    assert!(
        !runtime_state.save_pipeline.has_queued_autosave(),
        "flush should discard queued autosave work before a synchronous save"
    );
    assert!(
        executor.document.get_page(&page_key).unwrap().dirty,
        "newer edits must remain dirty so the caller's synchronous save persists them"
    );
}

#[test]
fn apply_autosave_completion_invalidates_page_stats_for_current_page_on_successful_write() {
    let (_temp_dir, config, mut executor, mut runtime_state, page_key, _block_id) = setup_runtime();
    executor.view_mode = ViewMode::single_page(page_key.clone());
    executor.page_stats_dirty = false;

    let dirty_generation = executor
        .document
        .get_page(&page_key)
        .unwrap()
        .dirty_generation;

    apply_autosave_completion(
        &config,
        &mut executor,
        &mut runtime_state,
        None,
        AutosaveCompletion {
            total_pages: 1,
            requested_pages: vec![RequestedAutosavePage {
                page_key: page_key.clone(),
                dirty_generation,
            }],
            saved_pages: vec![CompletedAutosavePage {
                page_key: page_key.clone(),
                dirty_generation,
                signature: Some(FileSignature {
                    modified: SystemTime::now(),
                    size_bytes: 42,
                    content_hash: 0xdead_beef,
                }),
                warnings: Vec::new(),
            }],
            conflicts: Vec::new(),
            error: None,
        },
    );

    assert!(
        executor.page_stats_dirty,
        "writing the currently-displayed page must invalidate the status-bar stats cache \
         so the next render recomputes last_modified from the fresh mtime"
    );
}

#[test]
fn apply_autosave_completion_keeps_page_stats_cache_when_saved_page_is_not_current() {
    let (_temp_dir, config, mut executor, mut runtime_state, page_key, _block_id) = setup_runtime();
    let other_key = executor
        .document
        .get_or_create_page("Beta".to_string())
        .key
        .clone();
    executor.view_mode = ViewMode::single_page(other_key);
    executor.page_stats_dirty = false;

    let dirty_generation = executor
        .document
        .get_page(&page_key)
        .unwrap()
        .dirty_generation;

    apply_autosave_completion(
        &config,
        &mut executor,
        &mut runtime_state,
        None,
        AutosaveCompletion {
            total_pages: 1,
            requested_pages: vec![RequestedAutosavePage {
                page_key: page_key.clone(),
                dirty_generation,
            }],
            saved_pages: vec![CompletedAutosavePage {
                page_key: page_key.clone(),
                dirty_generation,
                signature: Some(FileSignature {
                    modified: SystemTime::now(),
                    size_bytes: 42,
                    content_hash: 0xdead_beef,
                }),
                warnings: Vec::new(),
            }],
            conflicts: Vec::new(),
            error: None,
        },
    );

    assert!(
        !executor.page_stats_dirty,
        "saving a page the user isn't looking at must not invalidate the cached stats"
    );
}

#[test]
fn apply_autosave_completion_keeps_page_stats_cache_when_no_signature_produced() {
    let (_temp_dir, config, mut executor, mut runtime_state, page_key, _block_id) = setup_runtime();
    executor.view_mode = ViewMode::single_page(page_key.clone());
    executor.page_stats_dirty = false;

    let dirty_generation = executor
        .document
        .get_page(&page_key)
        .unwrap()
        .dirty_generation;

    apply_autosave_completion(
        &config,
        &mut executor,
        &mut runtime_state,
        None,
        AutosaveCompletion {
            total_pages: 1,
            requested_pages: vec![RequestedAutosavePage {
                page_key: page_key.clone(),
                dirty_generation,
            }],
            saved_pages: vec![CompletedAutosavePage {
                page_key: page_key.clone(),
                dirty_generation,
                signature: None,
                warnings: Vec::new(),
            }],
            conflicts: Vec::new(),
            error: None,
        },
    );

    assert!(
        !executor.page_stats_dirty,
        "no signature means the on-disk mtime did not move, so the cached stats are still valid"
    );
}

// --- Save-conflict protection (spec/96-file-reload.md section 4.3) ---

mod save_conflicts {
    use std::collections::HashMap;

    use super::*;
    use crate::app::runtime::background_tick::process_background_tick;
    use crate::core::file_watcher::FileEvent;
    use crate::core::persistence::{SaveConflictKind, page_file_path, save_page};

    struct Fixture {
        temp_dir: tempfile::TempDir,
        config: AppConfig,
        executor: CommandExecutor,
        runtime_state: AppRuntimeState,
        link_index: Rc<RefCell<LinkIndex>>,
        page_key: PageKey,
        path: PathBuf,
    }

    /// A saved page "Alpha" that is edited locally afterwards (dirty).
    fn saved_then_edited() -> Fixture {
        let (temp_dir, config, mut executor, runtime_state, page_key, block_id) = setup_runtime();
        save_page(&mut executor.document, &page_key, temp_dir.path(), &config).unwrap();
        executor.document.mark_page_clean(&page_key);
        let path = page_file_path(
            &page_key,
            "Alpha",
            temp_dir.path(),
            &config.persistence,
            false,
        )
        .unwrap();
        edit_block(&mut executor, &page_key, block_id, "local edit");
        let link_index = Rc::clone(executor.link_index());
        Fixture {
            temp_dir,
            config,
            executor,
            runtime_state,
            link_index,
            page_key,
            path,
        }
    }

    fn edit_block(
        executor: &mut CommandExecutor,
        page_key: &PageKey,
        block_id: crate::core::document::BlockId,
        text: &str,
    ) {
        let block = executor.document.get_block_mut(&block_id).unwrap();
        let len = block.text_len_bytes();
        block.delete_text(0, len);
        block.insert_text(0, text);
        executor.document.mark_page_dirty(page_key);
    }

    fn write_externally(path: &Path, content: &str) {
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(path, content).unwrap();
    }

    fn tick(fixture: &mut Fixture) {
        let Fixture {
            temp_dir,
            config,
            executor,
            runtime_state,
            link_index,
            ..
        } = fixture;
        process_background_tick(
            config,
            temp_dir.path(),
            executor,
            runtime_state,
            link_index,
            None,
        );
    }

    fn copy_files(fixture: &Fixture) -> Vec<PathBuf> {
        let pages_dir = fixture
            .temp_dir
            .path()
            .join(&fixture.config.persistence.pages_directory);
        std::fs::read_dir(pages_dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .contains("(conflict ")
            })
            .collect()
    }

    fn block_text(fixture: &Fixture, page_key: &PageKey) -> String {
        let page = fixture.executor.document.get_page(page_key).unwrap();
        fixture
            .executor
            .document
            .get_block(&page.root_blocks[0])
            .unwrap()
            .text
            .to_string()
    }

    #[test]
    fn poll_event_for_dirty_page_keeps_both_versions() {
        let mut fixture = saved_then_edited();
        write_externally(&fixture.path, "- external version\n");
        fixture
            .runtime_state
            .pending_file_events
            .push_back(FileEvent::Modified(
                fixture.page_key.as_str().to_string(),
                fixture.path.clone(),
            ));

        tick(&mut fixture);

        let copies = copy_files(&fixture);
        assert_eq!(copies.len(), 1);
        assert!(
            std::fs::read_to_string(&copies[0])
                .unwrap()
                .contains("local edit")
        );
        let page = fixture
            .executor
            .document
            .get_page(&fixture.page_key)
            .unwrap();
        assert!(!page.dirty);
        assert_eq!(block_text(&fixture, &fixture.page_key), "external version");
        assert_eq!(
            std::fs::read_to_string(&fixture.path).unwrap(),
            "- external version\n"
        );
        let alert = fixture.executor.status_alert().expect("conflict warning");
        assert!(alert.message.contains("Alpha"), "{}", alert.message);
        assert!(
            alert.message.contains("Alpha (conflict "),
            "{}",
            alert.message
        );
        assert!(fixture.runtime_state.conflict_blocked_pages.is_empty());
        // The copy is a normal page in memory.
        let copy_key = PageKey::from_name(&crate::core::persistence::display_name_from_filename(
            &copies[0].file_name().unwrap().to_string_lossy(),
        ));
        assert!(fixture.executor.document.get_page(&copy_key).is_some());
    }

    #[test]
    fn own_save_signature_is_not_a_conflict() {
        let mut fixture = saved_then_edited();
        // Event for the unchanged file of a dirty page: nothing happens.
        fixture
            .runtime_state
            .pending_file_events
            .push_back(FileEvent::Modified(
                fixture.page_key.as_str().to_string(),
                fixture.path.clone(),
            ));

        tick(&mut fixture);

        assert!(copy_files(&fixture).is_empty());
        assert!(
            fixture
                .executor
                .document
                .get_page(&fixture.page_key)
                .unwrap()
                .dirty
        );
        assert_eq!(block_text(&fixture, &fixture.page_key), "local edit");
    }

    #[test]
    fn external_deletion_of_dirty_page_keeps_local_version_as_copy() {
        let mut fixture = saved_then_edited();
        std::fs::remove_file(&fixture.path).unwrap();
        fixture
            .runtime_state
            .pending_file_events
            .push_back(FileEvent::Deleted(fixture.page_key.as_str().to_string()));

        for _ in 0..3 {
            tick(&mut fixture);
        }

        assert!(
            fixture
                .executor
                .document
                .get_page(&fixture.page_key)
                .is_none()
        );
        let copies = copy_files(&fixture);
        assert_eq!(copies.len(), 1);
        assert!(
            std::fs::read_to_string(&copies[0])
                .unwrap()
                .contains("local edit")
        );
        assert!(!fixture.path.exists());
        assert!(
            fixture
                .executor
                .status_alert()
                .is_some_and(|alert| alert.message.contains("deleted on disk"))
        );
    }

    #[cfg(unix)]
    #[test]
    fn failing_copy_write_blocks_saving_and_leaves_disk_and_page_untouched() {
        let mut fixture = saved_then_edited();
        write_externally(&fixture.path, "- external version\n");
        let pages_dir = fixture
            .temp_dir
            .path()
            .join(&fixture.config.persistence.pages_directory);
        // A read-only pages directory makes the copy write fail while the
        // original file stays readable.
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&pages_dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        if std::fs::write(pages_dir.join("probe"), "x").is_ok() {
            // Running with privileges that ignore directory permissions.
            std::fs::set_permissions(&pages_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
            return;
        }
        fixture
            .runtime_state
            .pending_file_events
            .push_back(FileEvent::Modified(
                fixture.page_key.as_str().to_string(),
                fixture.path.clone(),
            ));

        tick(&mut fixture);

        assert!(
            fixture
                .executor
                .document
                .get_page(&fixture.page_key)
                .unwrap()
                .dirty
        );
        assert_eq!(block_text(&fixture, &fixture.page_key), "local edit");
        assert!(
            fixture
                .runtime_state
                .conflict_blocked_pages
                .contains_key(&fixture.page_key)
        );
        assert!(fixture.executor.status_alert().is_some_and(|alert| {
            alert.level == crate::core::commands::StatusAlertLevel::Error
        }));
        assert_eq!(
            std::fs::read_to_string(&fixture.path).unwrap(),
            "- external version\n"
        );

        // Autosave skips the blocked page.
        let request = prepare_autosave_request(
            &mut fixture.executor.document,
            fixture.temp_dir.path(),
            &fixture.config,
            &fixture.runtime_state.conflict_blocked_pages,
            &Default::default(),
        )
        .unwrap();
        assert!(request.is_none());

        // Once the directory is back, the retry resolves the conflict.
        std::fs::set_permissions(&pages_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        fixture
            .runtime_state
            .conflict_blocked_pages
            .insert(fixture.page_key.clone(), Instant::now());
        tick(&mut fixture);
        tick(&mut fixture);
        assert_eq!(copy_files(&fixture).len(), 1);
        assert!(
            !fixture
                .executor
                .document
                .get_page(&fixture.page_key)
                .unwrap()
                .dirty
        );
        assert!(fixture.runtime_state.conflict_blocked_pages.is_empty());
    }

    #[test]
    fn change_between_poll_and_write_is_caught_at_the_save_boundary() {
        let mut fixture = saved_then_edited();
        let request = prepare_autosave_request(
            &mut fixture.executor.document,
            fixture.temp_dir.path(),
            &fixture.config,
            &HashMap::new(),
            &Default::default(),
        )
        .unwrap()
        .unwrap();
        // The external edit lands after preparing, before the worker writes.
        write_externally(&fixture.path, "- external version\n");

        let mut written = HashMap::new();
        let completion = execute_autosave_request(request, &mut written);

        assert_eq!(completion.conflicts.len(), 1);
        assert_eq!(completion.conflicts[0].kind, SaveConflictKind::Modified);
        assert!(completion.saved_pages.is_empty());
        assert_eq!(
            std::fs::read_to_string(&fixture.path).unwrap(),
            "- external version\n"
        );

        apply_autosave_completion(
            &fixture.config,
            &mut fixture.executor,
            &mut fixture.runtime_state,
            None,
            completion,
        );
        assert!(
            fixture
                .executor
                .document
                .get_page(&fixture.page_key)
                .unwrap()
                .dirty
        );
        assert!(
            fixture
                .runtime_state
                .conflict_blocked_pages
                .contains_key(&fixture.page_key)
        );

        tick(&mut fixture);
        assert_eq!(copy_files(&fixture).len(), 1);
        assert!(
            !fixture
                .executor
                .document
                .get_page(&fixture.page_key)
                .unwrap()
                .dirty
        );
        assert_eq!(block_text(&fixture, &fixture.page_key), "external version");
    }

    #[test]
    fn deletion_between_poll_and_write_is_caught_at_the_save_boundary() {
        let mut fixture = saved_then_edited();
        let request = prepare_autosave_request(
            &mut fixture.executor.document,
            fixture.temp_dir.path(),
            &fixture.config,
            &HashMap::new(),
            &Default::default(),
        )
        .unwrap()
        .unwrap();
        std::fs::remove_file(&fixture.path).unwrap();

        let completion = execute_autosave_request(request, &mut HashMap::new());

        assert_eq!(completion.conflicts.len(), 1);
        assert_eq!(completion.conflicts[0].kind, SaveConflictKind::Deleted);
        assert!(!fixture.path.exists());
    }

    #[test]
    fn consecutive_worker_requests_do_not_conflict_with_each_other() {
        let mut fixture = saved_then_edited();
        let page_key = fixture.page_key.clone();
        let block_id = fixture
            .executor
            .document
            .get_page(&page_key)
            .unwrap()
            .root_blocks[0];
        let mut written = HashMap::new();

        for text in ["first", "second"] {
            edit_block(&mut fixture.executor, &page_key, block_id, text);
            let request = prepare_autosave_request(
                &mut fixture.executor.document,
                fixture.temp_dir.path(),
                &fixture.config,
                &HashMap::new(),
                &Default::default(),
            )
            .unwrap()
            .unwrap();
            // The completion is deliberately not applied: the main thread has
            // not yet recorded the first write when the second request runs.
            let completion = execute_autosave_request(request, &mut written);
            assert!(completion.conflicts.is_empty());
            assert_eq!(completion.saved_pages.len(), 1);
        }
        assert!(
            std::fs::read_to_string(&fixture.path)
                .unwrap()
                .contains("second")
        );
    }

    #[test]
    fn unrelated_dirty_page_is_written_while_another_conflicts() {
        let mut fixture = saved_then_edited();
        let other_key = fixture
            .executor
            .document
            .get_or_create_page("Beta".to_string())
            .key
            .clone();
        let other_block = fixture.executor.document.create_block_with_text("beta");
        assert!(
            fixture
                .executor
                .document
                .add_root_block_to_page(&other_key, other_block)
        );
        fixture.executor.document.mark_page_dirty(&other_key);
        let request = prepare_autosave_request(
            &mut fixture.executor.document,
            fixture.temp_dir.path(),
            &fixture.config,
            &HashMap::new(),
            &Default::default(),
        )
        .unwrap()
        .unwrap();
        write_externally(&fixture.path, "- external version\n");

        let completion = execute_autosave_request(request, &mut HashMap::new());

        assert_eq!(completion.conflicts.len(), 1);
        assert_eq!(completion.saved_pages.len(), 1);
        assert_eq!(completion.saved_pages[0].page_key, other_key);
    }
}

mod save_conflict_reload_failure {
    use super::*;
    use crate::app::runtime::background_tick::process_background_tick;
    use crate::app::runtime::persistence_tick::process_persistence_tick;
    use crate::core::file_watcher::FileEvent;
    use crate::core::persistence::{page_file_path, save_page};

    #[test]
    fn failing_reload_after_copy_writes_one_copy_blocks_the_page_and_skips_recovery() {
        let (temp_dir, mut config, mut executor, mut runtime_state, page_key, block_id) =
            setup_runtime();
        save_page(&mut executor.document, &page_key, temp_dir.path(), &config).unwrap();
        executor.document.mark_page_clean(&page_key);
        let path = page_file_path(
            &page_key,
            "Alpha",
            temp_dir.path(),
            &config.persistence,
            false,
        )
        .unwrap();
        let block = executor.document.get_block_mut(&block_id).unwrap();
        let len = block.text_len_bytes();
        block.delete_text(0, len);
        block.insert_text(0, "local edit");
        executor.document.mark_page_dirty(&page_key);
        // Invalid UTF-8: the disk version cannot be loaded into the page.
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&path, [0xffu8, 0xfe, 0xfd]).unwrap();
        let link_index = Rc::clone(executor.link_index());

        for _ in 0..6 {
            runtime_state
                .pending_file_events
                .push_back(FileEvent::Modified(
                    page_key.as_str().to_string(),
                    path.clone(),
                ));
            // Make every retry due immediately.
            runtime_state
                .conflict_blocked_pages
                .iter_mut()
                .for_each(|(_, due)| *due = Instant::now());
            runtime_state.retry_manager.clear(&page_key);
            process_background_tick(
                &mut config,
                temp_dir.path(),
                &mut executor,
                &mut runtime_state,
                &link_index,
                None,
            );
        }

        let pages_dir = temp_dir.path().join(&config.persistence.pages_directory);
        let copies = std::fs::read_dir(&pages_dir)
            .unwrap()
            .filter(|entry| {
                entry
                    .as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .contains("(conflict ")
            })
            .count();
        assert_eq!(copies, 1, "retries must reuse the copy");
        assert!(executor.document.get_page(&page_key).unwrap().dirty);
        assert!(runtime_state.conflict_blocked_pages.contains_key(&page_key));
        assert!(executor.status_alert().is_some_and(|alert| {
            alert.level == crate::core::commands::StatusAlertLevel::Error
        }));
        assert_eq!(std::fs::read(&path).unwrap(), vec![0xffu8, 0xfe, 0xfd]);

        // The page is not recovered over the original after a crash.
        process_persistence_tick(
            &config,
            temp_dir.path(),
            &mut executor,
            &mut runtime_state,
            None,
        );
        assert!(
            !crate::core::persistence::recovery_artifact_path_for_tests(temp_dir.path()).exists()
        );

        // Shutdown must not write a duplicate copy for the covered page.
        crate::app::runtime::shutdown::process_shutdown(
            &config,
            temp_dir.path(),
            &mut executor,
            &mut runtime_state,
        );
        assert_eq!(count_copies(temp_dir.path(), &config), 1);
    }

    fn count_copies(workspace: &Path, config: &AppConfig) -> usize {
        std::fs::read_dir(workspace.join(&config.persistence.pages_directory))
            .unwrap()
            .filter(|entry| {
                entry
                    .as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .contains("(conflict ")
            })
            .count()
    }

    #[test]
    fn page_edited_after_the_copy_is_part_of_the_recovery_artifact() {
        let (temp_dir, mut config, mut executor, mut runtime_state, page_key, block_id) =
            setup_runtime();
        save_page(&mut executor.document, &page_key, temp_dir.path(), &config).unwrap();
        executor.document.mark_page_clean(&page_key);
        let path = page_file_path(
            &page_key,
            "Alpha",
            temp_dir.path(),
            &config.persistence,
            false,
        )
        .unwrap();
        let edit = |executor: &mut CommandExecutor, text: &str| {
            let block = executor.document.get_block_mut(&block_id).unwrap();
            let len = block.text_len_bytes();
            block.delete_text(0, len);
            block.insert_text(0, text);
            executor.document.mark_page_dirty(&page_key);
        };
        edit(&mut executor, "local edit");
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&path, [0xffu8, 0xfe]).unwrap();
        let link_index = Rc::clone(executor.link_index());
        runtime_state
            .pending_file_events
            .push_back(FileEvent::Modified(
                page_key.as_str().to_string(),
                path.clone(),
            ));
        process_background_tick(
            &mut config,
            temp_dir.path(),
            &mut executor,
            &mut runtime_state,
            &link_index,
            None,
        );
        assert!(runtime_state.conflict_copy_records.contains_key(&page_key));

        edit(&mut executor, "edited after the copy");
        process_persistence_tick(
            &config,
            temp_dir.path(),
            &mut executor,
            &mut runtime_state,
            None,
        );

        let artifact = std::fs::read_to_string(
            crate::core::persistence::recovery_artifact_path_for_tests(temp_dir.path()),
        )
        .unwrap();
        assert!(artifact.contains("edited after the copy"));
    }

    #[test]
    fn recovery_conflicts_are_returned_and_shown_with_both_page_names() {
        use crate::core::persistence::{load_document, write_recovery_artifact};
        let (temp_dir, config, mut executor, mut runtime_state, page_key, block_id) =
            setup_runtime();
        save_page(&mut executor.document, &page_key, temp_dir.path(), &config).unwrap();
        let path = page_file_path(
            &page_key,
            "Alpha",
            temp_dir.path(),
            &config.persistence,
            false,
        )
        .unwrap();
        let block = executor.document.get_block_mut(&block_id).unwrap();
        let len = block.text_len_bytes();
        block.delete_text(0, len);
        block.insert_text(0, "unsaved local");
        executor.document.mark_page_dirty(&page_key);
        write_recovery_artifact(&executor.document, temp_dir.path()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&path, "- external\n").unwrap();
        drop(load_document(temp_dir.path(), &config).unwrap());

        let preparation =
            crate::app::workspace_open::prepare_workspace_open(temp_dir.path(), &config).unwrap();

        assert_eq!(preparation.recovered_conflicts.len(), 1);
        let mut new_executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        new_executor.document = preparation.document;
        crate::app::runtime::conflict_resolution::show_resolved_conflicts(
            &config,
            temp_dir.path(),
            &mut new_executor,
            &mut runtime_state,
            preparation.recovered_conflicts,
        );
        let alert = new_executor.status_alert().expect("warning shown");
        assert!(alert.message.contains("Alpha"), "{}", alert.message);
        assert!(alert.message.contains("(conflict "), "{}", alert.message);
    }
}
