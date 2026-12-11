use super::*;
use crate::core::commands::actionable_target::ActionableTargetOutcome;
use crate::core::cursor::Cursor;
use crate::core::document::{Document, Page, PageKey, PageOrigin};
use crate::core::page_query::{PageCandidateOrigin, PageMatchSource, PageMatchTier};
use crate::core::view_mode::{DateRange, SinglePageCursorContext, StreamCursorContext, ViewMode};
use crate::core::view_state::{PaneId, ViewState, ViewTarget};

fn executor_with_text(
    text: &str,
    cursor_offset: usize,
) -> (CommandExecutor, crate::core::document::BlockId) {
    let mut document = Document::new();
    let source = PageKey::from_name("Source");
    document.get_or_create_page("Source".to_string());
    let block = document.create_block_with_text(text);
    assert!(document.add_root_block_to_page(&source, block));
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block, cursor_offset),
        index,
        1000,
    );
    executor.view_mode = ViewMode::single_page(source);
    (executor, block)
}

fn add_page(executor: &mut CommandExecutor, name: &str) -> crate::core::document::BlockId {
    let key = PageKey::from_name(name);
    executor.document.get_or_create_page(name.to_string());
    let block = executor.document.create_block();
    assert!(executor.document.add_root_block_to_page(&key, block));
    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);
    block
}

fn install_ambiguous_aliases(executor: &mut CommandExecutor) {
    for name in ["Alpha", "Beta"] {
        let key = PageKey::from_name(name);
        executor.document.get_or_create_page(name.to_string());
        executor.document.add_property_block(&key, "alias:: shared");
        add_page(executor, name);
    }
    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);
}

fn prepopulate_undo_and_redo(executor: &mut CommandExecutor) {
    let before = executor.document.clone();
    let mode = executor.editor_mode();
    executor.record_transaction(
        Command::InsertText {
            text: "first".to_string(),
        },
        before.clone(),
        mode.clone(),
    );
    executor.record_transaction(Command::DeleteForward, before, mode);
    assert_eq!(
        (executor.undo_stack_len(), executor.redo_stack_len()),
        (2, 0)
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        (executor.undo_stack_len(), executor.redo_stack_len()),
        (1, 1)
    );
}

fn selected_backlink_executor(
    self_link: bool,
) -> (
    CommandExecutor,
    PageKey,
    PageKey,
    crate::core::document::BlockId,
) {
    let mut document = Document::new();
    let host = PageKey::from_name("Host");
    let source = if self_link {
        host.clone()
    } else {
        PageKey::from_name("Source")
    };
    document.get_or_create_page("Host".to_string());
    if !self_link {
        document.get_or_create_page("Source".to_string());
    }
    let host_block = document.create_block_with_text("host");
    document.add_root_block_to_page(&host, host_block);
    let source_block = document.create_block_with_text("See [[Host]]");
    document.add_root_block_to_page(&source, source_block);
    let index = Rc::new(RefCell::new(LinkIndex::new()));
    index.borrow_mut().rebuild_from_document(&document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(host_block, 0),
        index,
        1000,
    );
    executor.view_mode = ViewMode::single_page(host.clone());
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(source_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    executor.set_single_page_cursor_context(SinglePageCursorContext::Backlinks);
    (executor, host, source, source_block)
}

#[test]
fn pck11a_single_page_backlink_resolves_exact_source_read_only() {
    let (executor, host, source, source_block) = selected_backlink_executor(false);
    let target = executor.current_view_target();
    let mode = executor.editor_mode().clone();
    let panes = executor.pane_state.clone();
    let outcome = executor.resolve_actionable_target();
    assert!(
        matches!(outcome, ActionableTargetOutcome::ExistingBlock { block_id, page_key }
        if block_id == source_block && page_key == source)
    );
    assert_eq!(executor.current_view_target(), target);
    assert_eq!(executor.editor_mode(), mode);
    assert_eq!(executor.pane_state, panes);
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::Backlinks
    );
    assert_eq!(
        executor.link_index.borrow().get_page_backlinks(&host),
        vec![source_block]
    );
}

#[test]
fn pck11a_single_page_self_backlink_resolves_only_from_backlinks_context() {
    let (mut executor, _, source, source_block) = selected_backlink_executor(true);
    assert!(matches!(executor.resolve_actionable_target(),
        ActionableTargetOutcome::ExistingBlock { block_id, page_key }
            if block_id == source_block && page_key == source));
    executor.set_single_page_cursor_context(SinglePageCursorContext::MainContent);
    assert!(matches!(
        executor.resolve_actionable_target(),
        ActionableTargetOutcome::NoTarget
    ));
}

#[test]
fn pck11a_journal_stream_backlink_resolves_only_in_matching_host_context() {
    let (mut executor, host, source, source_block) = selected_backlink_executor(false);
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap(),
        loaded_range: DateRange::new(
            chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap(),
        ),
    };
    executor.set_stream_cursor_context(StreamCursorContext::Backlinks {
        host_page_key: host,
    });
    assert!(matches!(executor.resolve_actionable_target(),
        ActionableTargetOutcome::ExistingBlock { block_id, page_key }
            if block_id == source_block && page_key == source));
    executor.set_stream_cursor_context(StreamCursorContext::Backlinks {
        host_page_key: PageKey::from_name("Other"),
    });
    assert!(matches!(
        executor.resolve_actionable_target(),
        ActionableTargetOutcome::NoTarget
    ));
}

#[test]
fn pck11a_excluded_select_surfaces_remain_no_target() {
    let (mut executor, _, _, source_block) = selected_backlink_executor(false);
    executor.view_mode = ViewMode::BlockExcerpt {
        source_page: PageKey::from_name("Source"),
        root_block_id: source_block,
    };
    assert!(matches!(
        executor.resolve_actionable_target(),
        ActionableTargetOutcome::NoTarget
    ));
    executor.view_mode = ViewMode::single_page(PageKey::from_name("Host"));
    executor.set_single_page_cursor_context(SinglePageCursorContext::MainContent);
    assert!(matches!(
        executor.resolve_actionable_target(),
        ActionableTargetOutcome::NoTarget
    ));
}

#[test]
fn pck10_resolver_returns_no_target_without_exact_edit_cursor_link() {
    let (mut executor, block) = executor_with_text("before [[Target]] after", 0);
    assert!(matches!(
        executor.resolve_actionable_target(),
        ActionableTargetOutcome::NoTarget
    ));
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block, 10),
        char_selection: None,
    });
    assert!(!matches!(
        executor.resolve_actionable_target(),
        ActionableTargetOutcome::NoTarget
    ));
}

#[test]
fn pck10_resolver_returns_existing_page_with_complete_match() {
    let (mut executor, _) = executor_with_text("[[Target]]", 3);
    add_page(&mut executor, "Target");
    assert!(matches!(
        executor.resolve_actionable_target(),
        ActionableTargetOutcome::ExistingPage { query, selected_match }
            if query == "Target"
                && selected_match.page_key == PageKey::from_name("Target")
                && selected_match.display_name == "Target"
                && selected_match.tier == PageMatchTier::Exact
                && selected_match.source == PageMatchSource::Name
                && selected_match.origin == PageCandidateOrigin::Existing
    ));
}

#[test]
fn pck10_resolver_returns_ambiguous_page_with_deterministic_match() {
    let (mut executor, _) = executor_with_text("[[shared]]", 3);
    install_ambiguous_aliases(&mut executor);
    assert!(matches!(
        executor.resolve_actionable_target(),
        ActionableTargetOutcome::AmbiguousPage { query, selected_match }
            if query == "shared"
                && selected_match.page_key == PageKey::from_name("Alpha")
                && selected_match.display_name == "Alpha"
                && selected_match.tier == PageMatchTier::Exact
                && selected_match.source == PageMatchSource::Alias
                && selected_match.origin == PageCandidateOrigin::Existing
    ));
}

#[test]
fn pck10_resolver_returns_missing_page_with_source_mount_origin() {
    let mut document = Document::new();
    let source_page = Page::new_mounted("Source".to_string(), "kb".to_string(), "Source.md".into());
    let source = source_page.key.clone();
    document.insert_page(source_page);
    let block = document.create_block_with_text("[[Missing]]");
    document.add_root_block_to_page(&source, block);
    let executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block, 3),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    assert!(
        matches!(executor.resolve_actionable_target(), ActionableTargetOutcome::MissingPage { query, create_origin: PageOrigin::Mounted { mount_alias, relative_path } } if query == "Missing" && mount_alias == "kb" && relative_path == std::path::Path::new("Missing.md"))
    );
}

#[test]
fn pck10_resolver_returns_existing_and_missing_block_variants() {
    let target = crate::core::document::BlockId::new();
    let (mut executor, source) = executor_with_text(&format!("(({target}))"), 3);
    assert!(
        matches!(executor.resolve_actionable_target(), ActionableTargetOutcome::MissingBlock { block_id } if block_id == target)
    );
    executor.document.get_or_create_page("Target".to_string());
    let target = executor.document.create_block();
    assert!(
        executor
            .document
            .add_root_block_to_page(&PageKey::from_name("Target"), target)
    );
    let source_text = executor.document.get_block_mut(&source).unwrap();
    let old_len = source_text.text.len_bytes();
    source_text.text.delete(0, old_len);
    source_text.text.insert(0, &format!("(({target}))"));
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(source, 3),
        char_selection: None,
    });
    assert!(
        matches!(executor.resolve_actionable_target(), ActionableTargetOutcome::ExistingBlock { block_id, .. } if block_id == target)
    );
}

#[test]
fn pck10_resolver_distinguishes_external_and_video_variants() {
    let (external, _) = executor_with_text("https://example.com", 8);
    assert!(matches!(
        external.resolve_actionable_target(),
        ActionableTargetOutcome::External { .. }
    ));
    let (video, _) = executor_with_text("{{video https://example.com/v}}", 12);
    assert!(matches!(
        video.resolve_actionable_target(),
        ActionableTargetOutcome::Video { .. }
    ));
}

#[test]
fn pck10_resolver_is_read_only_for_every_variant() {
    fn assert_read_only(executor: CommandExecutor) {
        let pages = executor.document.pages().count();
        let blocks = executor.document.blocks().count();
        let target = executor.current_view_target();
        let panes = executor.pane_state.clone();
        let history = executor.navigation_history.clone();
        let alert = executor.status_alert().cloned();
        let _ = executor.resolve_actionable_target();
        assert_eq!(executor.document.pages().count(), pages);
        assert_eq!(executor.document.blocks().count(), blocks);
        assert_eq!(executor.current_view_target(), target);
        assert_eq!(executor.pane_state, panes);
        assert_eq!(executor.navigation_history, history);
        assert_eq!(executor.status_alert(), alert.as_ref());
        assert_eq!(
            (executor.undo_stack_len(), executor.redo_stack_len()),
            (0, 0)
        );
    }

    assert_read_only(executor_with_text("plain", 2).0);
    assert_read_only(executor_with_text("[[Missing]]", 3).0);
    assert_read_only(executor_with_text("https://example.com", 8).0);
    assert_read_only(executor_with_text("{{video https://example.com/v}}", 12).0);

    let (mut existing_page, _) = executor_with_text("[[Target]]", 3);
    add_page(&mut existing_page, "Target");
    assert_read_only(existing_page);

    let (mut ambiguous_page, _) = executor_with_text("[[shared]]", 3);
    install_ambiguous_aliases(&mut ambiguous_page);
    assert_read_only(ambiguous_page);

    let missing_block = crate::core::document::BlockId::new();
    assert_read_only(executor_with_text(&format!("(({missing_block}))"), 3).0);

    let (mut existing_block, source) = executor_with_text("plain", 0);
    let target = add_page(&mut existing_block, "Block Target");
    let block = existing_block.document.get_block_mut(&source).unwrap();
    block.text.delete(0, block.text.len_bytes());
    block.text.insert(0, &format!("(({target}))"));
    existing_block.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(source, 3),
        char_selection: None,
    });
    assert_read_only(existing_block);
}

#[test]
fn pck10_select_visual_and_excluded_surfaces_resolve_no_target() {
    let (mut executor, block) = executor_with_text("[[Missing]]", 3);
    for mode in [
        EditorMode::Select {
            selected_block: Some(block),
            multi_block_selection: None,
            table_row_selection: None,
        },
        EditorMode::Visual {
            anchor: Cursor::new(block, 3),
            head: Cursor::new(block, 4),
        },
    ] {
        executor.set_editor_mode(mode);
        assert!(matches!(
            executor.resolve_actionable_target(),
            ActionableTargetOutcome::NoTarget
        ));
    }
    executor.view_mode = ViewMode::BlockExcerpt {
        source_page: PageKey::from_name("Source"),
        root_block_id: block,
    };
    assert!(matches!(
        executor.resolve_actionable_target(),
        ActionableTargetOutcome::NoTarget
    ));
}

#[test]
fn pck10_active_page_restores_state_or_defaults_to_unselected_select() {
    let (mut executor, _) = executor_with_text("[[Target]]", 3);
    let target_block = add_page(&mut executor, "Target");
    prepopulate_undo_and_redo(&mut executor);
    let result = executor.execute(Command::OpenActionableTarget);
    assert!(result.success);
    assert!(matches!(
        executor.editor_mode(),
        EditorMode::Select {
            selected_block: None,
            ..
        }
    ));
    assert_eq!(
        (executor.undo_stack_len(), executor.redo_stack_len()),
        (0, 0)
    );
    executor.view_mode = ViewMode::single_page(PageKey::from_name("Source"));
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(
            executor
                .document
                .blocks_for_page(&PageKey::from_name("Source"))[0]
                .id,
            3,
        ),
        char_selection: None,
    });
    executor.view_state_store.insert(
        ViewTarget::SinglePage(PageKey::from_name("Target")),
        ViewState::new(
            EditorMode::Edit {
                cursor: Cursor::new(target_block, 0),
                char_selection: None,
            },
            19,
            None,
        ),
    );
    prepopulate_undo_and_redo(&mut executor);
    let result = executor.execute(Command::OpenActionableTarget);
    assert_eq!(result.restored_scroll_top, Some(19));
    assert_eq!(
        executor.editor_mode().cursor().unwrap().block_id,
        target_block
    );
    assert_eq!(
        (executor.undo_stack_len(), executor.redo_stack_len()),
        (0, 0)
    );
}

#[test]
fn pck10_active_ambiguous_page_warns_and_opens_selected_match() {
    let (mut executor, _) = executor_with_text("[[shared]]", 3);
    install_ambiguous_aliases(&mut executor);
    prepopulate_undo_and_redo(&mut executor);
    assert!(executor.execute(Command::OpenActionableTarget).success);
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::SinglePage(PageKey::from_name("Alpha"))
    );
    assert!(
        executor
            .status_alert()
            .unwrap()
            .message
            .contains("Ambiguous page match")
    );
    assert_eq!(
        (executor.undo_stack_len(), executor.redo_stack_len()),
        (0, 0)
    );
}

#[test]
fn pck10_active_missing_page_materializes_origin_and_reports_target_mutation() {
    let (mut executor, _) = executor_with_text("[[Missing]]", 3);
    let result = executor.execute(Command::OpenActionableTarget);
    let key = PageKey::from_name("Missing");
    assert_eq!(result.shared_document_mutation, Some(true));
    assert!(result.invalidations.affected_pages.contains(&key));
    assert_eq!(
        executor.document.get_page(&key).unwrap().root_blocks.len(),
        1
    );
    assert!(executor.document.get_page(&key).unwrap().dirty);
    assert!(matches!(
        executor.editor_mode(),
        EditorMode::Select {
            selected_block: None,
            ..
        }
    ));
}

#[test]
fn pck10_reference_existing_page_updates_only_reference_pane_and_history() {
    let (mut executor, _) = executor_with_text("[[Target]]", 3);
    add_page(&mut executor, "Target");
    prepopulate_undo_and_redo(&mut executor);
    let active = executor.current_view_target();
    let history = executor.navigation_history.clone();
    assert!(
        executor
            .execute(Command::OpenActionableTargetInReferencePane)
            .success
    );
    assert_eq!(executor.current_view_target(), active);
    assert_eq!(executor.navigation_history, history);
    assert_eq!(
        executor.pane_state.reference().unwrap().target,
        ViewTarget::SinglePage(PageKey::from_name("Target"))
    );
    assert_eq!(
        (executor.undo_stack_len(), executor.redo_stack_len()),
        (1, 1)
    );
}

#[test]
fn pck10_reference_ambiguous_page_warns_without_active_change() {
    let (mut executor, _) = executor_with_text("[[shared]]", 3);
    install_ambiguous_aliases(&mut executor);
    prepopulate_undo_and_redo(&mut executor);
    let active = executor.current_view_target();
    assert!(
        executor
            .execute(Command::OpenActionableTargetInReferencePane)
            .success
    );
    assert_eq!(executor.current_view_target(), active);
    assert!(executor.status_alert().is_some());
    assert_eq!(
        (executor.undo_stack_len(), executor.redo_stack_len()),
        (1, 1)
    );
}

#[test]
fn pck10_reference_missing_page_reports_target_mutation_and_reconciles() {
    let (mut executor, _) = executor_with_text("[[Missing]]", 3);
    let result = executor.execute(Command::OpenActionableTargetInReferencePane);
    let key = PageKey::from_name("Missing");
    assert_eq!(result.shared_document_mutation, Some(true));
    assert!(result.invalidations.affected_pages.contains(&key));
    assert!(
        executor
            .link_index
            .borrow()
            .display_name_for_page_target(&key)
            .is_some()
    );
    assert_eq!(
        executor.pane_state.reference().unwrap().target,
        ViewTarget::SinglePage(key)
    );
    assert!(matches!(
        executor.pane_state.reference().unwrap().state.editor_mode,
        EditorMode::Select {
            selected_block: None,
            ..
        }
    ));
}

#[test]
fn pck10_active_existing_block_enters_edit_at_exact_block() {
    let (mut executor, source) = executor_with_text("plain", 0);
    let target = add_page(&mut executor, "Target");
    executor
        .document
        .get_block_mut(&source)
        .unwrap()
        .insert_text(0, &format!("(({target}))"));
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(source, 3),
        char_selection: None,
    });
    prepopulate_undo_and_redo(&mut executor);
    assert!(executor.execute(Command::OpenActionableTarget).success);
    let mode = executor.editor_mode();
    let cursor = mode.cursor().unwrap();
    assert_eq!((cursor.block_id, cursor.byte_offset), (target, 0));
    assert_eq!(
        (executor.undo_stack_len(), executor.redo_stack_len()),
        (0, 0)
    );
}

#[test]
fn pck10_reference_existing_block_sets_exact_reveal_without_selection() {
    let (mut executor, source) = executor_with_text("plain", 0);
    let target = add_page(&mut executor, "Target");
    executor
        .document
        .get_block_mut(&source)
        .unwrap()
        .insert_text(0, &format!("(({target}))"));
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(source, 3),
        char_selection: None,
    });
    prepopulate_undo_and_redo(&mut executor);
    assert!(
        executor
            .execute(Command::OpenActionableTargetInReferencePane)
            .success
    );
    let reference = executor.pane_state.reference().unwrap();
    assert_eq!(reference.state.source_reveal_block, Some(target));
    assert!(matches!(
        reference.state.editor_mode,
        EditorMode::Select {
            selected_block: None,
            ..
        }
    ));
    assert_eq!(
        (executor.undo_stack_len(), executor.redo_stack_len()),
        (1, 1)
    );
}

#[test]
fn pck10_missing_block_warns_without_state_change_for_both_destinations() {
    let missing = crate::core::document::BlockId::new();
    for command in [
        Command::OpenActionableTarget,
        Command::OpenActionableTargetInReferencePane,
    ] {
        let (mut executor, _) = executor_with_text(&format!("(({missing}))"), 3);
        prepopulate_undo_and_redo(&mut executor);
        let target = executor.current_view_target();
        let pane = executor.pane_state.clone();
        assert!(executor.execute(command).success);
        assert_eq!(executor.current_view_target(), target);
        assert_eq!(executor.pane_state, pane);
        assert_eq!(executor.status_alert().unwrap().message, "Block not found");
        assert_eq!(
            (executor.undo_stack_len(), executor.redo_stack_len()),
            (1, 1)
        );
    }
}

#[test]
fn pck10_active_external_and_video_use_existing_launcher() {
    for (text, offset) in [
        ("https://example.com", 8),
        ("{{video https://example.com/v}}", 12),
    ] {
        let (mut executor, _) = executor_with_text(text, offset);
        prepopulate_undo_and_redo(&mut executor);
        assert!(executor.execute(Command::OpenActionableTarget).success);
        assert!(executor.status_alert().is_none());
        assert_eq!(
            (executor.undo_stack_len(), executor.redo_stack_len()),
            (1, 1)
        );
    }
}

#[test]
fn pck10_reference_external_and_video_are_silent_noop() {
    for (text, offset) in [
        ("https://example.com", 8),
        ("{{video https://example.com/v}}", 12),
    ] {
        let (mut executor, _) = executor_with_text(text, offset);
        prepopulate_undo_and_redo(&mut executor);
        let panes = executor.pane_state.clone();
        let result = executor.execute(Command::OpenActionableTargetInReferencePane);
        assert!(result.success);
        assert_eq!(result.shared_document_mutation, Some(false));
        assert_eq!(executor.pane_state, panes);
        assert!(executor.status_alert().is_none());
        assert_eq!(
            (executor.undo_stack_len(), executor.redo_stack_len()),
            (1, 1)
        );
    }
}

#[test]
fn pck10_non_mutating_outcomes_do_not_dirty_or_reconcile_document() {
    let (mut executor, _) = executor_with_text("plain", 2);
    prepopulate_undo_and_redo(&mut executor);
    executor.document.clear_all_dirty_flags();
    let panes = executor.pane_state.clone();
    let result = executor.execute(Command::OpenActionableTarget);
    assert_eq!(result.shared_document_mutation, Some(false));
    assert!(
        !executor
            .document
            .get_page(&PageKey::from_name("Source"))
            .unwrap()
            .dirty
    );
    assert_eq!(executor.pane_state, panes);
    assert_eq!(
        (executor.undo_stack_len(), executor.redo_stack_len()),
        (1, 1)
    );
}

#[test]
fn pck10_missing_page_materialization_is_non_undoable_and_clears_stacks() {
    for command in [
        Command::FollowLink,
        Command::FollowLinkInReferencePane,
        Command::OpenFirstLink,
        Command::OpenLinkAtIndex { index: 0 },
        Command::OpenActionableTarget,
        Command::OpenActionableTargetInReferencePane,
    ] {
        let (mut executor, _) = executor_with_text("[[Missing]]", 3);
        if matches!(
            command,
            Command::OpenFirstLink | Command::OpenLinkAtIndex { .. }
        ) {
            let source = executor.editor_mode().cursor().unwrap().block_id;
            executor.set_editor_mode(EditorMode::Select {
                selected_block: Some(source),
                multi_block_selection: None,
                table_row_selection: None,
            });
        }
        prepopulate_undo_and_redo(&mut executor);
        assert!(executor.execute(command.clone()).success);
        assert_eq!(
            (executor.undo_stack_len(), executor.redo_stack_len()),
            (0, 0)
        );
        let before = executor.document.clone();
        let mode = executor.editor_mode();
        executor.record_transaction(command, before, mode);
        assert_eq!(
            (executor.undo_stack_len(), executor.redo_stack_len()),
            (0, 0)
        );
    }
}

#[test]
fn pck10_legacy_edit_follow_commands_share_typed_resolver_behavior() {
    for command in [Command::FollowLink, Command::FollowLinkInReferencePane] {
        let (mut executor, _) = executor_with_text("plain", 2);
        let result = executor.execute(command);
        assert!(result.success);
        assert_eq!(result.shared_document_mutation, Some(false));
    }
}

#[test]
fn pck10_indexed_select_link_commands_remain_separate() {
    let (mut executor, block) = executor_with_text("[[Missing]]", 3);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(executor.execute(Command::OpenFirstLink).success);
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::SinglePage(PageKey::from_name("Missing"))
    );
    assert_eq!(executor.pane_state.active_pane(), PaneId::Primary);
}
