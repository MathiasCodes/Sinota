use super::*;

thread_local! {
    static TASK_TRACKING_NOW: std::cell::Cell<i64> = const { std::cell::Cell::new(1_772_600_767) };
}

fn set_task_tracking_now(timestamp: i64) {
    TASK_TRACKING_NOW.with(|now| now.set(timestamp));
}

fn task_tracking_now() -> chrono::DateTime<chrono::Utc> {
    TASK_TRACKING_NOW.with(|now| chrono::DateTime::from_timestamp(now.get(), 0).unwrap())
}

#[test]
fn task_tracking_start_pause_finish_and_undo_redo_use_sampled_instants() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor.now_fn = task_tracking_now;
    executor.execute(Command::InsertText {
        text: "TODO task\nprose\ndue:: 2026-03-05\npriority:: high\n```rust\ncode".into(),
    });

    assert!(executor.execute(Command::StartTaskTracking).success);
    let started = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    assert!(
        started.starts_with(
            "DOING task\nprose\ndue:: 2026-03-05\npriority:: high\ntime:: 2026-03-04T"
        )
    );
    assert!(started.contains(":06:07"));
    assert!(started.ends_with("```rust\ncode"));
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "TODO task\nprose\ndue:: 2026-03-05\npriority:: high\n```rust\ncode"
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        started
    );

    set_task_tracking_now(1_772_600_827);
    assert!(executor.execute(Command::PauseTaskTracking).success);
    let paused = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    assert!(paused.contains(" / 2026-03-04T"));
    assert!(paused.contains(":07:07"));
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        started
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        paused
    );

    set_task_tracking_now(1_772_600_887);
    assert!(executor.execute(Command::StartTaskTracking).success);
    set_task_tracking_now(1_772_600_947);
    assert!(executor.execute(Command::FinishTaskTracking).success);
    let finished = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    assert!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content()
            .starts_with("DONE task")
    );
    assert!(executor.execute(Command::Undo).success);
    assert!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content()
            .starts_with("DOING task")
    );
    let before_finish_redo = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        finished
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        before_finish_redo
    );
}

#[test]
fn cycle_status_closes_open_interval_at_its_source_line_not_last_interval() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor.now_fn = task_tracking_now;
    executor.execute(Command::InsertText {
        text: "DOING task\ntime:: 2026-03-04T04:00:00+00:00\ntime:: 2026-03-04T03:00:00+00:00 / 2026-03-04T03:30:00+00:00".into(),
    });
    let result = executor.execute(Command::CycleTaskStatus);
    assert!(result.success);
    let text = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    let lines: Vec<_> = text.lines().collect();
    assert!(
        lines[1].starts_with("time:: 2026-03-04T04:00:00+00:00 / 2026-03-04T"),
        "{text:?}"
    );
    assert!(lines[1].contains(":06:07"));
    assert_eq!(
        lines[2],
        "time:: 2026-03-04T03:00:00+00:00 / 2026-03-04T03:30:00+00:00"
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "DOING task\ntime:: 2026-03-04T04:00:00+00:00\ntime:: 2026-03-04T03:00:00+00:00 / 2026-03-04T03:30:00+00:00"
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        text
    );
}

#[test]
fn task_tracking_markdown_survives_file_backed_reload_and_can_resume() {
    let mut document = crate::core::document::Document::new();
    let page = crate::core::document::PageKey::from_name("tracking-reload");
    document.get_or_create_page("tracking-reload".to_string());
    let task = document.create_block_with_text("TODO persisted task");
    assert!(document.add_root_block_to_page(&page, task));
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(task, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.now_fn = task_tracking_now;
    assert!(executor.execute(Command::StartTaskTracking).success);
    set_task_tracking_now(1_772_600_827);
    assert!(executor.execute(Command::PauseTaskTracking).success);

    let workspace = std::env::temp_dir().join(format!(
        "sinota_task_tracking_reload_{}_{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap()
    ));
    std::fs::create_dir_all(&workspace).unwrap();
    let config = crate::core::config::AppConfig::default();
    crate::core::persistence::save_page(&mut executor.document, &page, &workspace, &config)
        .unwrap();
    let before_reload = executor.document.get_block(&task).unwrap().text_content();
    crate::core::reload::reload_page(&mut executor.document, &page, &workspace, None, &config)
        .unwrap();
    let loaded_task = executor.document.get_page(&page).unwrap().root_blocks[0];
    let persisted = executor
        .document
        .get_block(&loaded_task)
        .unwrap()
        .text_content();
    assert_eq!(persisted, before_reload);

    let mut resumed = CommandExecutor::with_document_and_cursor(
        executor.document,
        Cursor::new(loaded_task, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    resumed.now_fn = task_tracking_now;
    set_task_tracking_now(1_772_600_887);
    assert!(resumed.execute(Command::StartTaskTracking).success);
    let continued = resumed
        .document
        .get_block(&loaded_task)
        .unwrap()
        .text_content();
    assert!(continued.contains("2026-03-04T"));
    assert!(continued.contains(" / "));
    std::fs::remove_dir_all(workspace).unwrap();
}

#[test]
fn task_tracking_select_mode_and_invalid_or_stale_targets_do_not_create_transactions() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor.now_fn = task_tracking_now;
    executor.execute(Command::InsertText {
        text: "TODO selected task".into(),
    });
    set_selected_block(&mut executor, Some(block_id));
    assert!(executor.execute(Command::StartTaskTracking).success);
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "TODO selected task"
    );

    executor.document.get_block_mut(&block_id).unwrap().text =
        crate::core::text::TextBuffer::from_str("DOING bad\ntime:: invalid");
    let undo_before = executor.undo_stack_len();
    let before = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    assert!(!executor.execute(Command::FinishTaskTracking).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        before
    );
    assert_eq!(executor.undo_stack_len(), undo_before);

    assert!(executor.document.remove_block(&block_id));
    assert!(!executor.execute(Command::StartTaskTracking).success);
    assert_eq!(executor.undo_stack_len(), undo_before);
}

#[test]
fn task_tracking_noops_preserve_text_and_history_and_done_reopens_without_losing_intervals() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor.now_fn = task_tracking_now;
    executor.execute(Command::InsertText {
        text: "TODO no-op task".into(),
    });
    let initial = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    let depth = executor.undo_stack_len();
    assert!(!executor.execute(Command::FinishTaskTracking).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        initial
    );
    assert_eq!(executor.undo_stack_len(), depth);

    assert!(executor.execute(Command::StartTaskTracking).success);
    let running = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    let depth = executor.undo_stack_len();
    assert!(!executor.execute(Command::StartTaskTracking).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        running
    );
    assert_eq!(executor.undo_stack_len(), depth);

    set_task_tracking_now(1_772_600_827);
    assert!(executor.execute(Command::PauseTaskTracking).success);
    let paused = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    let depth = executor.undo_stack_len();
    assert!(!executor.execute(Command::PauseTaskTracking).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        paused
    );
    assert_eq!(executor.undo_stack_len(), depth);
    assert!(executor.execute(Command::FinishTaskTracking).success);
    let finished = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    assert!(finished.starts_with("DONE no-op task"));
    assert_eq!(finished.matches("time::").count(), 1);
    assert!(executor.execute(Command::StartTaskTracking).success);
    let reopened = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    assert!(reopened.starts_with("DOING no-op task"));
    assert!(reopened.contains(&paused[paused.find("time::").unwrap()..]));
}

#[test]
fn malformed_future_and_overlapping_time_data_reject_tracking_and_ctrl_t_without_mutation() {
    let mut inconsistent = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let inconsistent_id = cursor_block_id(&inconsistent);
    inconsistent.execute(Command::InsertText {
        text: "TODO task\ntime:: 2026-03-04T04:00:00+00:00".into(),
    });
    let inconsistent_before = inconsistent
        .document
        .get_block(&inconsistent_id)
        .unwrap()
        .text_content();
    let inconsistent_depth = inconsistent.undo_stack_len();
    assert!(!inconsistent.execute(Command::StartTaskTracking).success);
    assert_eq!(
        inconsistent
            .document
            .get_block(&inconsistent_id)
            .unwrap()
            .text_content(),
        inconsistent_before
    );
    assert_eq!(inconsistent.undo_stack_len(), inconsistent_depth);

    let mut todo = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let todo_id = cursor_block_id(&todo);
    todo.execute(Command::InsertText {
        text: "TODO task\ntime:: invalid".into(),
    });
    assert!(todo.execute(Command::CycleTaskStatus).success);
    assert_eq!(
        todo.document.get_block(&todo_id).unwrap().text_content(),
        "DOING task\ntime:: invalid"
    );

    let invalid_sources = [
        "DOING task\ntime:: invalid",
        "DOING task\ntime:: 2026-03-05T05:06:07+00:00",
        "DOING task\ntime:: 2026-03-03T08:00:00+00:00 / 2026-03-03T10:00:00+00:00\ntime:: 2026-03-03T09:00:00+00:00 / 2026-03-03T11:00:00+00:00",
    ];
    for source in invalid_sources {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let block_id = cursor_block_id(&executor);
        executor.now_fn = task_tracking_now;
        executor.execute(Command::InsertText {
            text: source.into(),
        });
        let before = executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content();
        let depth = executor.undo_stack_len();
        assert!(
            !executor.execute(Command::PauseTaskTracking).success,
            "{source}"
        );
        assert_eq!(
            executor
                .document
                .get_block(&block_id)
                .unwrap()
                .text_content(),
            before
        );
        assert_eq!(executor.undo_stack_len(), depth);
        assert!(
            !executor.execute(Command::CycleTaskStatus).success,
            "{source}"
        );
        assert_eq!(
            executor
                .document
                .get_block(&block_id)
                .unwrap()
                .text_content(),
            before
        );
        assert_eq!(executor.undo_stack_len(), depth);
    }
}

#[test]
fn task_tracking_rejects_wrong_page_and_journal_source_outside_loaded_range() {
    let mut stale_document = crate::core::document::Document::new();
    let page_a = crate::core::document::PageKey::from_name("Page A");
    let page_b = crate::core::document::PageKey::from_name("Page B");
    stale_document.get_or_create_page("Page A".into());
    stale_document.get_or_create_page("Page B".into());
    let task = stale_document
        .create_block_with_text("DOING stale page A\ntime:: 2026-03-04T04:00:00+00:00");
    stale_document.add_root_block_to_page(&page_a, task);
    let mut stale = CommandExecutor::with_document_and_cursor(
        stale_document,
        Cursor::new(task, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    stale.now_fn = task_tracking_now;
    stale.view_mode = crate::core::view_mode::ViewMode::single_page(page_b);
    let before = stale.document.get_block(&task).unwrap().text_content();
    let depth = stale.undo_stack_len();
    assert!(!stale.execute(Command::CycleTaskStatus).success);
    assert_eq!(
        stale.document.get_block(&task).unwrap().text_content(),
        before
    );
    assert_eq!(stale.undo_stack_len(), depth);

    let mut document = crate::core::document::Document::new();
    let page_a = crate::core::document::PageKey::from_name("Alpha");
    let date = chrono::NaiveDate::from_ymd_opt(2026, 2, 20).unwrap();
    let journal = crate::core::document::PageKey::from_name(
        &crate::core::journal::format_journal_filename(date),
    );
    document.get_or_create_page("Alpha".into());
    document.get_or_create_page(crate::core::journal::format_journal_filename(date));
    let ordinary = document.create_block_with_text("TODO ordinary");
    let journal_task = document.create_block_with_text("TODO journal");
    document.add_root_block_to_page(&page_a, ordinary);
    document.add_root_block_to_page(&journal, journal_task);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(ordinary, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.now_fn = task_tracking_now;
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(page_a);
    set_cursor(&mut executor, journal_task, 0);
    let original = executor
        .document
        .get_block(&journal_task)
        .unwrap()
        .text_content();
    let depth = executor.undo_stack_len();
    assert!(!executor.execute(Command::StartTaskTracking).success);
    assert_eq!(
        executor
            .document
            .get_block(&journal_task)
            .unwrap()
            .text_content(),
        original
    );
    assert_eq!(executor.undo_stack_len(), depth);

    executor.view_mode = crate::core::view_mode::ViewMode::JournalStream {
        anchor_date: date,
        loaded_range: crate::core::view_mode::DateRange::single(
            chrono::NaiveDate::from_ymd_opt(2026, 2, 21).unwrap(),
        ),
    };
    assert!(!executor.execute(Command::StartTaskTracking).success);
    assert_eq!(
        executor
            .document
            .get_block(&journal_task)
            .unwrap()
            .text_content(),
        original
    );
    assert_eq!(executor.undo_stack_len(), depth);

    let mut split_document = crate::core::document::Document::new();
    let primary = crate::core::document::PageKey::from_name("Primary");
    let reference = crate::core::document::PageKey::from_name("Reference");
    split_document.get_or_create_page("Primary".into());
    split_document.get_or_create_page("Reference".into());
    let primary_task = split_document.create_block_with_text("TODO primary task");
    let reference_task = split_document.create_block_with_text("TODO reference task");
    split_document.add_root_block_to_page(&primary, primary_task);
    split_document.add_root_block_to_page(&reference, reference_task);
    let mut split = CommandExecutor::with_document_and_cursor(
        split_document,
        Cursor::new(primary_task, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    split.now_fn = task_tracking_now;
    assert!(
        split
            .execute(Command::OpenInReferencePane {
                target: crate::core::view_state::ViewTarget::SinglePage(reference),
            })
            .success
    );
    assert!(split.execute(Command::FocusOtherPane).success);
    set_cursor(&mut split, primary_task, 0);
    let primary_before = split
        .document
        .get_block(&primary_task)
        .unwrap()
        .text_content();
    let split_depth = split.undo_stack_len();
    assert!(!split.execute(Command::StartTaskTracking).success);
    assert_eq!(
        split
            .document
            .get_block(&primary_task)
            .unwrap()
            .text_content(),
        primary_before
    );
    assert_eq!(split.undo_stack_len(), split_depth);
}

#[test]
fn cycle_status_remaps_cursor_and_selection_past_inserted_end_timestamp_through_undo_redo() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor.now_fn = task_tracking_now;
    let original = "DOING task\ntime:: 2026-03-04T04:00:00+00:00\nnotes after time";
    executor.execute(Command::InsertText {
        text: original.into(),
    });
    let original = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    let notes_offset = original.find("notes").unwrap();
    set_cursor(&mut executor, block_id, original.len());
    if let EditorMode::Edit { char_selection, .. } = &mut executor.editor_mode {
        *char_selection = Some(crate::core::commands::types::CharSelection {
            anchor_offset: notes_offset + 2,
        });
    }

    assert!(executor.execute(Command::CycleTaskStatus).success);
    let changed = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    let new_notes = changed.find("notes").unwrap();
    let EditorMode::Edit {
        cursor,
        char_selection: Some(selection),
    } = &executor.editor_mode
    else {
        panic!("expected edit cursor and selection");
    };
    assert_eq!(cursor.byte_offset, changed.len());
    assert_eq!(selection.anchor_offset, new_notes + 2);
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        original
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        changed
    );
    let EditorMode::Edit {
        cursor,
        char_selection: Some(selection),
    } = &executor.editor_mode
    else {
        panic!("expected edit cursor and selection after redo");
    };
    assert_eq!(cursor.byte_offset, changed.len());
    assert_eq!(selection.anchor_offset, new_notes + 2);
}

#[test]
fn finish_task_tracking_auto_folds_running_and_paused_tasks_with_undo_redo() {
    for (running, auto_fold) in [(true, true), (false, true), (true, false), (false, false)] {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let block_id = cursor_block_id(&executor);
        executor.now_fn = task_tracking_now;
        let entry = if running {
            "DOING parent\ntime:: 2026-03-04T04:00:00+00:00".to_string()
        } else {
            "DOING parent\ntime:: 2026-03-04T04:00:00+00:00 / 2026-03-04T05:00:00+00:00".to_string()
        };
        executor.execute(Command::InsertText { text: entry });
        let child = executor.document.create_block();
        executor.document.set_parent(&child, Some(block_id));
        set_cursor(&mut executor, block_id, 0);
        executor.set_task_status_auto_fold(auto_fold);

        let result = executor.execute(Command::FinishTaskTracking);
        assert!(result.success);
        let parent = executor.document.get_block(&block_id).unwrap();
        assert_eq!(parent.collapsed, auto_fold);
        assert_eq!(
            result
                .invalidations
                .invalidations
                .contains(&crate::core::commands::Invalidation::Viewport),
            auto_fold
        );
        let finished = parent.text_content();
        if !running {
            assert!(finished.contains("2026-03-04T05:00:00+00:00"));
            assert_eq!(finished.matches(" / ").count(), 1);
        }
        assert!(executor.execute(Command::Undo).success);
        assert!(!executor.document.get_block(&block_id).unwrap().collapsed);
        assert!(
            executor
                .document
                .get_block(&block_id)
                .unwrap()
                .text_content()
                .starts_with("DOING parent")
        );
        assert!(executor.execute(Command::Redo).success);
        assert_eq!(
            executor.document.get_block(&block_id).unwrap().collapsed,
            auto_fold
        );
        assert_eq!(
            executor
                .document
                .get_block(&block_id)
                .unwrap()
                .text_content(),
            finished
        );
    }
}

#[test]
fn task_tracking_pause_and_finish_remap_notes_cursor_and_selection_through_undo_redo() {
    for command in [Command::PauseTaskTracking, Command::FinishTaskTracking] {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let block_id = cursor_block_id(&executor);
        executor.now_fn = task_tracking_now;
        let source = "DOING task\ntime:: 2026-03-04T04:00:00+00:00\nnotes below";
        executor.execute(Command::InsertText {
            text: source.into(),
        });
        let old = executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content();
        let notes = old.find("notes").unwrap();
        set_cursor(&mut executor, block_id, notes + 6);
        if let EditorMode::Edit { char_selection, .. } = &mut executor.editor_mode {
            *char_selection = Some(crate::core::commands::types::CharSelection {
                anchor_offset: notes + 2,
            });
        }

        assert!(executor.execute(command.clone()).success);
        let changed = executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content();
        let notes = changed.find("notes").unwrap();
        let EditorMode::Edit {
            cursor,
            char_selection: Some(selection),
        } = &executor.editor_mode
        else {
            panic!("expected edit mode with character selection");
        };
        assert_eq!(cursor.byte_offset, notes + 6);
        assert_eq!(selection.anchor_offset, notes + 2);
        assert!(executor.execute(Command::Undo).success);
        assert_eq!(
            executor
                .document
                .get_block(&block_id)
                .unwrap()
                .text_content(),
            old
        );
        assert!(executor.execute(Command::Redo).success);
        assert_eq!(
            executor
                .document
                .get_block(&block_id)
                .unwrap()
                .text_content(),
            changed
        );
        let EditorMode::Edit {
            cursor,
            char_selection: Some(selection),
        } = &executor.editor_mode
        else {
            panic!("expected edit mode with selection after redo");
        };
        assert_eq!(cursor.byte_offset, notes + 6);
        assert_eq!(selection.anchor_offset, notes + 2);
    }
}

#[test]
fn task_tracking_start_remaps_cursor_and_selection_across_prefix_and_fence_insertion() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor.now_fn = task_tracking_now;
    let source = "TODO task\nprose\n```rust\nfn later() {}";
    executor.execute(Command::InsertText {
        text: source.into(),
    });
    let old = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    let code = old.find("fn later").unwrap();
    set_cursor(&mut executor, block_id, code + 5);
    if let EditorMode::Edit { char_selection, .. } = &mut executor.editor_mode {
        *char_selection = Some(crate::core::commands::types::CharSelection {
            anchor_offset: code + 3,
        });
    }

    assert!(executor.execute(Command::StartTaskTracking).success);
    let changed = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    let code = changed.find("fn later").unwrap();
    let EditorMode::Edit {
        cursor,
        char_selection: Some(selection),
    } = &executor.editor_mode
    else {
        panic!("expected edit mode with character selection");
    };
    assert_eq!(cursor.byte_offset, code + 5);
    assert_eq!(selection.anchor_offset, code + 3);
    assert!(changed.contains("DOING task\nprose\ntime:: 2026-03-04T"));
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        old
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        changed
    );
    let EditorMode::Edit {
        cursor,
        char_selection: Some(selection),
    } = &executor.editor_mode
    else {
        panic!("expected edit mode with selection after redo");
    };
    assert_eq!(cursor.byte_offset, code + 5);
    assert_eq!(selection.anchor_offset, code + 3);
}

#[test]
fn task_tracking_start_remaps_edit_cursor_and_selection_in_normal_prose_after_prefix_change() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor.now_fn = task_tracking_now;
    let source =
        "TODO task\ntime:: 2026-03-03T04:00:00+00:00 / 2026-03-03T05:00:00+00:00\nnotes below";
    executor.execute(Command::InsertText {
        text: source.into(),
    });
    let old = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    let notes = old.find("notes").unwrap();
    set_cursor(&mut executor, block_id, notes + 6);
    if let EditorMode::Edit { char_selection, .. } = &mut executor.editor_mode {
        *char_selection = Some(crate::core::commands::types::CharSelection {
            anchor_offset: notes + 2,
        });
    }

    assert!(executor.execute(Command::StartTaskTracking).success);
    let changed = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    let notes = changed.find("notes").unwrap();
    let EditorMode::Edit {
        cursor,
        char_selection: Some(selection),
    } = &executor.editor_mode
    else {
        panic!("expected edit mode with character selection");
    };
    assert_eq!(cursor.byte_offset, notes + 6);
    assert_eq!(selection.anchor_offset, notes + 2);
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        old
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        changed
    );
    let EditorMode::Edit {
        cursor,
        char_selection: Some(selection),
    } = &executor.editor_mode
    else {
        panic!("expected edit mode with selection after redo");
    };
    assert_eq!(cursor.byte_offset, notes + 6);
    assert_eq!(selection.anchor_offset, notes + 2);
}

#[test]
fn task_tracking_start_keeps_old_end_cursor_before_appended_time_line() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor.now_fn = task_tracking_now;
    executor.execute(Command::InsertText {
        text: "TODO task".into(),
    });
    let original = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    set_cursor(&mut executor, block_id, original.len());
    if let EditorMode::Edit { char_selection, .. } = &mut executor.editor_mode {
        *char_selection = Some(crate::core::commands::types::CharSelection {
            anchor_offset: original.len(),
        });
    }

    assert!(executor.execute(Command::StartTaskTracking).success);
    let started = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    let task_end = started.find('\n').unwrap();
    let EditorMode::Edit {
        cursor,
        char_selection: Some(selection),
    } = &executor.editor_mode
    else {
        panic!("expected edit mode with character selection");
    };
    assert_eq!(cursor.byte_offset, task_end);
    assert_eq!(selection.anchor_offset, task_end);

    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        original
    );
    let EditorMode::Edit {
        cursor,
        char_selection: Some(selection),
    } = &executor.editor_mode
    else {
        panic!("expected edit mode with selection after undo");
    };
    assert_eq!(cursor.byte_offset, original.len());
    assert_eq!(selection.anchor_offset, original.len());

    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        started
    );
    let EditorMode::Edit {
        cursor,
        char_selection: Some(selection),
    } = &executor.editor_mode
    else {
        panic!("expected edit mode with selection after redo");
    };
    assert_eq!(cursor.byte_offset, task_end);
    assert_eq!(selection.anchor_offset, task_end);
    assert!(
        executor
            .execute(Command::InsertText { text: "X".into() })
            .success
    );
    assert!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content()
            .starts_with("DOING taskX\ntime:: 2026-03-04T")
    );
}

// ===== CycleTaskStatus Tests (TSD-2) =====

#[test]
fn test_cycle_task_status_edit_mode_advances_todo_to_doing() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    executor.execute(Command::InsertText {
        text: "TODO Plan release".to_string(),
    });
    set_cursor(&mut executor, block_id, "TODO Plan".len());

    let result = executor.execute(Command::CycleTaskStatus);
    assert!(result.success);

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "DOING Plan release");
    assert_eq!(cursor_byte_offset(&executor), "DOING Plan".len());
}

#[test]
fn test_cycle_task_status_edit_mode_removes_done_prefix() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    executor.execute(Command::InsertText {
        text: "DONE Ship v1.0".to_string(),
    });
    set_cursor(&mut executor, block_id, "DONE Ship".len());

    let result = executor.execute(Command::CycleTaskStatus);
    assert!(result.success);

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "Ship v1.0");
    assert_eq!(cursor_byte_offset(&executor), "Ship".len());
}

#[test]
fn test_cycle_task_status_edit_mode_adds_todo_to_plain_text() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    executor.execute(Command::InsertText {
        text: "Write docs".to_string(),
    });
    set_cursor(&mut executor, block_id, 0);

    let result = executor.execute(Command::CycleTaskStatus);
    assert!(result.success);

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "TODO Write docs");
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_cycle_task_status_select_mode_preserves_selection() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    executor.execute(Command::InsertText {
        text: "DOING Review PR".to_string(),
    });
    set_selected_block(&mut executor, Some(block_id));

    let result = executor.execute(Command::CycleTaskStatus);
    assert!(result.success);

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "DONE Review PR");
    assert!(matches!(
        executor.editor_mode,
        EditorMode::Select {
            selected_block: Some(id),
            ..
        } if id == block_id
    ));
}

#[test]
fn invalid_doing_tracking_rejection_has_specific_reason_and_preserves_state() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor.execute(Command::InsertText {
        text: "DOING Repair this\ntime:: invalid".to_string(),
    });
    set_selected_block(&mut executor, Some(block_id));
    let original = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    let revision = executor.document.get_block(&block_id).unwrap().revision;
    let dirty_before = executor
        .document
        .get_page(&PageKey::from_name("default"))
        .unwrap()
        .dirty;
    let undo_before = executor.undo_stack_len();

    let result = executor.execute(Command::CycleTaskStatus);

    assert!(!result.success);
    assert_eq!(
        result.failure_reason,
        Some(crate::core::commands::types::CommandFailureReason::InvalidTaskTrackingData)
    );
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), original);
    assert_eq!(block.revision, revision);
    assert_eq!(
        executor
            .document
            .get_page(&PageKey::from_name("default"))
            .unwrap()
            .dirty,
        dirty_before
    );
    assert_eq!(executor.undo_stack_len(), undo_before);
}

#[test]
fn invalid_doing_tracking_rejection_in_edit_mode_preserves_revision_and_history() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor.execute(Command::InsertText {
        text: "DOING Repair this\ntime:: invalid".to_string(),
    });
    set_cursor(&mut executor, block_id, 0);
    let original = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    let revision = executor.document.get_block(&block_id).unwrap().revision;
    let undo_before = executor.undo_stack_len();

    let result = executor.execute(Command::CycleTaskStatus);

    assert!(!result.success);
    assert_eq!(
        result.failure_reason,
        Some(crate::core::commands::types::CommandFailureReason::InvalidTaskTrackingData)
    );
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), original);
    assert_eq!(block.revision, revision);
    assert_eq!(executor.undo_stack_len(), undo_before);
}

#[test]
fn test_cycle_task_status_empty_block_full_cycle() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        ""
    );

    executor.execute(Command::CycleTaskStatus);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "TODO "
    );
    assert_eq!(cursor_byte_offset(&executor), "TODO ".len());

    executor.execute(Command::CycleTaskStatus);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "DOING "
    );

    executor.execute(Command::CycleTaskStatus);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "DONE "
    );

    executor.execute(Command::CycleTaskStatus);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        ""
    );
}

#[test]
fn test_cycle_task_status_undo_redo_roundtrip() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor.execute(Command::InsertText {
        text: "TODO Plan release".to_string(),
    });

    let cycle = executor.execute(Command::CycleTaskStatus);
    assert!(cycle.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "DOING Plan release"
    );

    let undo = executor.execute(Command::Undo);
    assert!(undo.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "TODO Plan release"
    );

    let redo = executor.execute(Command::Redo);
    assert!(redo.success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "DOING Plan release"
    );
}

#[test]
fn test_cycle_task_status_auto_collapses_on_doing_to_done_with_children() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let parent_id = cursor_block_id(&executor);
    executor.execute(Command::InsertText {
        text: "DOING Parent".to_string(),
    });
    let _child_id = executor.document.create_block();
    executor.document.set_parent(&_child_id, Some(parent_id));
    set_cursor(&mut executor, parent_id, "DOING Parent".len());
    executor.set_task_status_auto_fold(true);

    let result = executor.execute(Command::CycleTaskStatus);
    assert!(result.success);

    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.text_content(), "DONE Parent");
    assert!(parent.collapsed);
}

#[test]
fn test_cycle_task_status_auto_expands_on_done_to_none_with_children() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let parent_id = cursor_block_id(&executor);
    executor.execute(Command::InsertText {
        text: "DONE Parent".to_string(),
    });
    let _child_id = executor.document.create_block();
    executor.document.set_parent(&_child_id, Some(parent_id));
    executor
        .document
        .get_block_mut(&parent_id)
        .unwrap()
        .collapsed = true;
    set_cursor(&mut executor, parent_id, "DONE Parent".len());
    executor.set_task_status_auto_fold(true);

    let result = executor.execute(Command::CycleTaskStatus);
    assert!(result.success);

    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.text_content(), "Parent");
    assert!(!parent.collapsed);
}

#[test]
fn test_cycle_task_status_does_not_change_fold_state_when_auto_fold_disabled() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let parent_id = cursor_block_id(&executor);
    executor.execute(Command::InsertText {
        text: "DOING Parent".to_string(),
    });
    let _child_id = executor.document.create_block();
    executor.document.set_parent(&_child_id, Some(parent_id));
    set_cursor(&mut executor, parent_id, "DOING Parent".len());
    executor.set_task_status_auto_fold(false);

    let result = executor.execute(Command::CycleTaskStatus);
    assert!(result.success);

    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.text_content(), "DONE Parent");
    assert!(!parent.collapsed);
}
