// Helper method tests
//
// Tests for:
// - wrap_block_for, visual_pos_for
// - Navigation helpers (previous_block_in_page, next_block_in_page, etc.)
// - Text helpers (word boundaries, whitespace detection)
// - Stream helpers (extension checks, boundary checks)

use super::super::test_helpers::*;
#[allow(unused_imports)]
use super::super::*;
use crate::core::commands::types::EditorMode;
use crate::core::config::{DeleteStrategy, PersistenceConfig};
use crate::core::cursor::Cursor;
use crate::core::document::Document;
#[allow(unused_imports)]
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
#[allow(unused_imports)]
use crate::core::text::TextBuffer;
use crate::core::view_state::{ViewState, ViewTarget};
#[allow(unused_imports)]
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn test_unimplemented_commands_fail() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Commands not yet implemented should fail
    // InsertText, DeleteBackward (C3), SplitBlock (C4) are now implemented

    let result = executor.execute(Command::MergeWithPrevious);
    assert!(!result.success);

    let result = executor.execute(Command::Indent);
    assert!(!result.success);

    let result = executor.execute(Command::Outdent);
    assert!(!result.success);

    let result = executor.execute(Command::Undo);
    assert!(!result.success);

    let result = executor.execute(Command::Redo);
    assert!(!result.success);

    let result = executor.execute(Command::SwitchWorkspace);
    assert!(!result.success);
}

#[test]
fn shared_document_mutation_classifies_collapse_and_creation_capable_commands() {
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();
    for command in [
        Command::ToggleBlockCollapse,
        Command::CollapseBlock,
        Command::ExpandBlock,
        Command::GoToPageProperty,
        Command::OpenPageByName {
            query: "Created".to_string(),
        },
        Command::OpenPageByNameInReferencePane {
            query: "Created".to_string(),
            mount_alias: None,
        },
        Command::FollowLink,
        Command::FollowLinkInReferencePane,
        Command::OpenFirstLink,
        Command::OpenLinkAtIndex { index: 0 },
        Command::OpenPageAndJumpToBlock {
            page_key: crate::core::document::PageKey::from_name("default"),
            block_id: crate::core::document::BlockId::new(),
        },
        Command::EnterEditFromSelection,
        Command::ClickToPosition {
            block_id: crate::core::document::BlockId::new(),
            char_offset: 0,
        },
        Command::OpenTodayJournal,
        Command::OpenJournalDate { date },
        Command::OpenPreviousDay,
        Command::OpenNextDay,
        Command::ToggleJournalStream,
        Command::OpenJournalAtDate { date },
        Command::JumpToJournalDate { date },
        Command::JumpToTodayAndEdit,
    ] {
        assert!(command.mutates_shared_document(), "{command:?}");
    }
    for command in [
        Command::JumpToPreviousDay,
        Command::JumpToNextDay,
        Command::ExtendStreamUpward,
        Command::ExtendStreamDownward,
    ] {
        assert!(!command.mutates_shared_document(), "{command:?}");
    }
}

#[test]
fn test_command_enum_all_variants() {
    // Test that all command variants can be created
    // This ensures the enum is complete and types compile

    let _cmd1 = Command::InsertText {
        text: "test".to_string(),
    };
    let _cmd2 = Command::DeleteBackward;
    let _cmd3 = Command::SplitBlock;
    let _cmd4 = Command::MergeWithPrevious;
    let _cmd5 = Command::Indent;
    let _cmd6 = Command::Outdent;
    let _cmd7 = Command::MoveUp;
    let _cmd8 = Command::MoveDown;
    let _cmd9 = Command::MoveLeft;
    let _cmd10 = Command::MoveRight;
    let _cmd11 = Command::OpenTodayJournal;
    let _cmd12 = Command::OpenJournalDate {
        date: chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap(),
    };
    let _cmd13 = Command::OpenPreviousDay;
    let _cmd14 = Command::OpenNextDay;
    let _cmd15 = Command::ToggleJournalStream;
    let _cmd16 = Command::JumpToPreviousDay;
    let _cmd17 = Command::JumpToNextDay;
    let _cmd18 = Command::JumpToJournalDate {
        date: chrono::NaiveDate::from_ymd_opt(2025, 12, 15).unwrap(),
    };
    let _cmd19 = Command::ExtendStreamUpward;
    let _cmd20 = Command::ExtendStreamDownward;
    let _cmd21 = Command::Undo;
    let _cmd22 = Command::Redo;
    let _cmd23 = Command::SwitchWorkspace;
    let _cmd24 = Command::OpenRenamePageDialog;
    let _cmd25 = Command::ConfirmRenamePage {
        new_name: "New Name".to_string(),
    };
    let _cmd26 = Command::OpenDeletePageDialog;
    let _cmd27 = Command::ConfirmDeletePage;
    let _cmd28 = Command::OpenMovePageToWorkspaceDialog;
    let _cmd29 = Command::ConfirmMovePageToWorkspace {
        target_workspace_path: std::path::PathBuf::from("/tmp/other-workspace"),
        target_workspace_creation_confirmed: true,
        keep_placeholder_page: false,
        linked_page_keys: Vec::new(),
        placeholder_text: None,
    };
}

#[test]
fn test_invalidation_set_multiple_invalidations() {
    let mut inv_set = InvalidationSet::new();

    let block_id1 = crate::core::document::BlockId::new();
    let block_id2 = crate::core::document::BlockId::new();

    inv_set.add_block(block_id1);
    inv_set.add_block(block_id2);
    inv_set.add_viewport();
    inv_set.add_layout();

    assert_eq!(inv_set.invalidations.len(), 4);

    // Check that all invalidations are present
    assert!(matches!(inv_set.invalidations[0], Invalidation::Block(_)));
    assert!(matches!(inv_set.invalidations[1], Invalidation::Block(_)));
    assert!(matches!(inv_set.invalidations[2], Invalidation::Viewport));
    assert!(matches!(inv_set.invalidations[3], Invalidation::Layout));
}

#[test]
fn test_command_result_with_invalidations() {
    let mut inv_set = InvalidationSet::new();
    let block_id = crate::core::document::BlockId::new();
    inv_set.add_block(block_id);

    let result = CommandResult::success(inv_set);
    assert!(result.success);
    assert_eq!(result.invalidations.invalidations.len(), 1);
}

#[test]
fn test_command_clone() {
    // Test that commands can be cloned (required for undo/redo)
    let cmd1 = Command::InsertText {
        text: "hello".to_string(),
    };
    let cmd2 = cmd1.clone();

    assert_eq!(cmd1, cmd2);
}

#[test]
fn test_command_debug() {
    // Test that commands can be debugged (useful for logging)
    let cmd = Command::InsertText {
        text: "test".to_string(),
    };
    let debug_str = format!("{:?}", cmd);
    assert!(debug_str.contains("InsertText"));
    assert!(debug_str.contains("test"));
}

#[test]
fn test_invalidation_clone() {
    let block_id = crate::core::document::BlockId::new();
    let inv1 = Invalidation::Block(block_id);
    let inv2 = inv1.clone();

    assert_eq!(inv1, inv2);
}

#[test]
fn test_command_executor_determinism() {
    // Test that executing the same command sequence produces the same result
    // This is a basic test for determinism (required by spec)

    let mut executor1 = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let mut executor2 = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Execute same navigation commands
    executor1.execute(Command::MoveRight);
    executor1.execute(Command::MoveDown);

    executor2.execute(Command::MoveRight);
    executor2.execute(Command::MoveDown);

    // Both executors should have the same cursor position
    // (This is a placeholder test - full determinism will be tested in later phases)
    let cursor1 = match &executor1.editor_mode {
        EditorMode::Edit { cursor, .. } => cursor.byte_offset,
        _ => panic!("Expected Edit mode"),
    };
    let cursor2 = match &executor2.editor_mode {
        EditorMode::Edit { cursor, .. } => cursor.byte_offset,
        _ => panic!("Expected Edit mode"),
    };
    assert_eq!(cursor1, cursor2);
}
// ===== Phase C1: Command execution pipeline tests =====

#[test]
fn test_command_executor_creation() {
    let executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Should have a document with a default page
    assert!(executor.document.get_page_by_name("default").is_some());

    // Cursor should be positioned at a valid block
    let cursor_block = executor.document.get_block(&cursor_block_id(&executor));
    assert!(cursor_block.is_some());
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_command_executor_with_custom_document() {
    let mut document = Document::new();
    let block_id = document.create_block();
    let cursor = Cursor::new(block_id, 0);

    let executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    assert_eq!(cursor_block_id(&executor), block_id);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_executor_refresh_page_link_autocomplete_after_split() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let _ = executor.execute(Command::InsertText {
        text: "[".to_string(),
    });
    let _ = executor.execute(Command::InsertText {
        text: "[".to_string(),
    });
    let _ = executor.execute(Command::InsertText {
        text: "Task".to_string(),
    });

    executor.refresh_page_link_autocomplete();
    let state = executor
        .page_link_autocomplete
        .as_ref()
        .expect("autocomplete state should be detected");
    assert_eq!(state.query, "Task");
}

#[test]
fn test_executor_active_block_id_select_mode_after_split() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_id),
        multi_block_selection: None,
        table_row_selection: None,
    });

    assert_eq!(executor.active_block_id(), Some(block_id));
}

#[test]
fn test_command_enum_variants() {
    let cmd = Command::InsertText {
        text: "test".to_string(),
    };
    assert!(matches!(cmd, Command::InsertText { .. }));
}

#[test]
fn test_status_alert_persists_until_dismissed() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    executor.set_status_warning("warn".to_string());
    let alert = executor.status_alert().expect("alert should be set");
    assert_eq!(alert.level, StatusAlertLevel::Warning);
    assert_eq!(alert.message, "warn");

    let result = executor.execute(Command::MoveRight);
    assert!(result.success);
    assert!(executor.status_alert().is_some(), "alert should persist");

    let dismiss = executor.execute(Command::DismissAlerts);
    assert!(dismiss.success);
    assert!(executor.status_alert().is_none());
}

#[test]
fn test_indent_under_property_block_is_rejected_with_warning() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let property = crate::core::document::Block::new_property("# Heading");
    let content = crate::core::document::Block::with_text("Content");
    let property_id = property.id;
    let content_id = content.id;
    document.insert_block(property);
    document.insert_block(content);
    document.add_root_block_to_page(&page_key, property_id);
    document.add_root_block_to_page(&page_key, content_id);

    let cursor = Cursor::new(content_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    let result = executor.execute(Command::Indent);
    assert!(!result.success);
    assert_eq!(
        executor.document.get_block(&content_id).unwrap().parent,
        None
    );
    let alert = executor.status_alert().expect("warning should be set");
    assert_eq!(alert.level, StatusAlertLevel::Warning);
    assert_eq!(
        alert.message,
        "Indent not possible: frontmatter lines cannot have child blocks."
    );
}

#[test]
fn test_invalidation_set() {
    let mut inv_set = InvalidationSet::new();
    assert!(inv_set.invalidations.is_empty());

    inv_set.add_viewport();
    assert_eq!(inv_set.invalidations.len(), 1);
    assert!(matches!(inv_set.invalidations[0], Invalidation::Viewport));
}

#[test]
fn test_enter_tasks_overview_forces_select_mode() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    executor.enter_tasks_overview("Tasks".to_string());

    assert!(matches!(
        executor.view_mode,
        crate::core::view_mode::ViewMode::TasksOverview { .. }
    ));
    assert!(matches!(executor.editor_mode(), EditorMode::Select { .. }));
    assert_eq!(executor.current_view_target(), ViewTarget::TasksOverview);
}

#[test]
fn test_set_persistence_context_updates_delete_strategy_and_workspace() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let _tmp_guard = tempfile::TempDir::new().unwrap();
    let workspace = _tmp_guard.path().to_path_buf();
    let mut persistence = PersistenceConfig::default();
    persistence.delete.strategy = DeleteStrategy::HardDelete;

    executor.set_persistence_context(workspace.clone(), persistence.clone());

    assert_eq!(executor.delete_strategy, DeleteStrategy::HardDelete);
    assert_eq!(executor.workspace_dir.as_ref(), Some(&workspace));
    assert_eq!(
        executor.persistence_config.delete.strategy,
        DeleteStrategy::HardDelete
    );
}

#[test]
fn test_mutating_command_marks_page_dirty_in_edit_mode() {
    let mut document = Document::new();
    let page = document.get_or_create_page("RSN2 Dirty Page".to_string());
    let page_key = page.key.clone();
    let block_id = document.create_block();
    assert!(document.add_root_block_to_page(&page_key, block_id));

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block_id, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );

    executor.document.clear_all_dirty_flags();
    assert_eq!(executor.document.dirty_page_count(), 0);

    let result = executor.execute(Command::InsertText {
        text: "x".to_string(),
    });
    assert!(result.success);

    assert_eq!(executor.document.dirty_page_count(), 1);
    assert!(
        executor
            .document
            .get_page(&page_key)
            .expect("page should exist")
            .dirty
    );
}

#[test]
fn test_non_mutating_command_does_not_mark_page_dirty() {
    let mut document = Document::new();
    let page = document.get_or_create_page("RSN2 Clean Page".to_string());
    let page_key = page.key.clone();
    let block_id = document.create_block();
    assert!(document.add_root_block_to_page(&page_key, block_id));

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block_id, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.document.clear_all_dirty_flags();

    let result = executor.execute(Command::MoveRight);
    assert!(result.success);

    assert_eq!(executor.document.dirty_page_count(), 0);
    assert!(
        !executor
            .document
            .get_page(&page_key)
            .expect("page should exist")
            .dirty
    );
}

#[test]
fn test_restore_tasks_overview_view_state_forces_select_mode() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    let stored = ViewState::new(
        EditorMode::Edit {
            cursor: Cursor::new(block_id, 0),
            char_selection: None,
        },
        7,
        None,
    );

    executor
        .view_state_store
        .insert(ViewTarget::TasksOverview, stored);

    let restored_scroll = executor.restore_view_state_for(&ViewTarget::TasksOverview);

    assert_eq!(restored_scroll, Some(7));
    assert!(matches!(executor.editor_mode(), EditorMode::Select { .. }));
}

#[test]
fn test_command_result() {
    let result = CommandResult::success(InvalidationSet::new());
    assert!(result.success);

    let failure = CommandResult::failure();
    assert!(!failure.success);
}
