use sinota::core::commands::{Command, CommandExecutor};
use sinota::core::document::PageKey;
use sinota::core::index::LinkIndex;
use sinota::core::view_mode::ViewMode;
use std::cell::RefCell;
use std::rc::Rc;

// ============================================================================
// Acceptance Tests for Navigation History (Initiative 36)
// ============================================================================
//
// This file contains acceptance tests for the Navigation History feature
// (spec/67-navigation-history.md). Tests are organized by acceptance criteria:
//
// - AC-NH1: Navigate back restores previous page and cursor position
//   → Covered by: nav4_s1_page_switch_restores_cursor_and_scroll
//
// - AC-NH2: Navigate forward restores next page after navigating back
//   → Covered by: nh6_s2_navigate_back_and_forward
//
// - AC-NH3: New navigation clears forward history
//   → Covered by: nh6_s3_new_navigation_clears_forward_stack
//
// - AC-NH4: History limit prevents unbounded growth (max 50 entries)
//   → Covered by: nh6_s4_history_limit_removes_oldest
//
// - AC-NH5: Back/forward work in both SinglePage and JournalStream modes
//   → Covered by: nh6_s5_back_forward_in_journal_stream, nh6_s6_toggle_preserves_history
//
// - AC-NH6: Edge cases handled gracefully (back at start, forward at end)
//   → Covered by: nh6_s1_navigate_forward_and_back
//
// - AC-NH7: Keyboard bindings work (Alt+Left, Alt+Right)
//   → Covered by: test_navigation_history_bindings in src/ui/tests/integration/keymap_tests.rs
//
// ============================================================================

mod nav4_view_state_tests;
mod nh6_navigation_flow_tests;
mod nh6_stream_mode_tests;
