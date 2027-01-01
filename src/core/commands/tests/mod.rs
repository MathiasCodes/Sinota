// Test module for commands
//
// This module organizes tests by functionality:
// - navigation_tests: MoveLeft, MoveRight, MoveUp, MoveDown, MoveWord*, Home, End, DocumentHome, DocumentEnd
// - editing_tests: InsertText, DeleteBackward, DeleteForward, DeleteWord*, merge operations
// - structure_tests: SplitBlock, MergeWithPrevious, Indent, Outdent
// - journal_tests: OpenTodayJournal, OpenPreviousDay, ToggleJournalStream, stream navigation
// - selection_tests: EnterSelectionMode, SelectNextBlock, DeleteSelectionSubtree, CopyBlockReference
// - undo_tests: Undo, Redo, transaction management, history
// - helper_tests: wrap_block_for, visual_pos_for, navigation helpers, text helpers
// - link_tests: FollowLink command for page links, block refs, HTTP links
// - mouse_tests: ClickToPosition, CtrlClickLink (Initiative 31)
// - property_editing_tests: Property block editing (PP-21)
// - property_split_tests: Property block splitting (PP-22)
// - property_merge_tests: Property block merging (PP-23)
// - integration_tests: Cross-cutting tests, acceptance tests, lifecycle tests

#[cfg(test)]
mod autocomplete_tests;
#[cfg(test)]
mod block_excerpt_tests;
#[cfg(test)]
mod clipboard_tests;
#[cfg(test)]
mod config_open_tests;
#[cfg(test)]
mod day_history_tests;
#[cfg(test)]
mod editing_tests;
#[cfg(test)]
mod editor_mode_tests;
#[cfg(test)]
mod git_command_mode_tests;
#[cfg(test)]
mod helper_tests;
#[cfg(test)]
mod history_identity_tests;
#[cfg(test)]
mod integration_tests;
#[cfg(test)]
mod journal_tests;
#[cfg(test)]
mod lifecycle_tests;
#[cfg(test)]
mod link_index_sync_tests;
#[cfg(test)]
mod link_tests;
#[cfg(test)]
mod merge_undo_tests;
#[cfg(test)]
mod mode_carry_over_tests;
#[cfg(test)]
mod mouse_tests;
#[cfg(test)]
mod multi_block_indent_undo_tests;
#[cfg(test)]
mod namespace_tag_target_tests;
#[cfg(test)]
mod navigation_tests;
#[cfg(test)]
mod numbered_list_entry_tests;
#[cfg(test)]
mod numbered_list_line_tests;
#[cfg(test)]
mod numbered_list_tests;
#[cfg(test)]
mod open_clean_tests;
#[cfg(test)]
mod page_name_creation_tests;
#[cfg(test)]
mod page_removal_history_tests;
#[cfg(test)]
mod property_editing_tests;
#[cfg(test)]
mod property_merge_tests;
#[cfg(test)]
mod property_split_tests;
#[cfg(test)]
mod query_result_row_tests;
#[cfg(test)]
mod rename_link_undo_tests;
#[cfg(test)]
mod rename_save_tests;
#[cfg(test)]
mod rename_undo_tests;
#[cfg(test)]
mod restored_block_identity_tests;
#[cfg(test)]
mod selection_tests;
#[cfg(test)]
mod split_view_tests;
#[cfg(test)]
mod stale_selection_tests;
#[cfg(test)]
mod structure_tests;
#[cfg(test)]
mod table_editor_parsing_tests;
#[cfg(test)]
mod table_editor_tests;
#[cfg(test)]
mod tasks_overview_tests;
#[cfg(test)]
mod template_tests;
#[cfg(test)]
mod undo_redo_target_tests;
#[cfg(test)]
mod undo_tests;
#[cfg(test)]
mod view_selection_boundary_tests;
