//! Tests for wheel scroll suppression and anchor positioning

use crate::app::main_loop_helpers::{
    ScrollFollowScope, ScrollFollowTarget, should_follow_cursor_after_wheel,
    should_reset_wheel_scroll_suppression_for_command, wheel_anchor_position_for_stream,
};
use crate::core::commands::Command;
use crate::core::document::BlockId;

#[test]
fn test_wheel_anchor_position_uses_bottom_row_for_scroll_down() {
    // offset 10, viewport 5, total 20 -> bottom visible row index is 14.
    let (anchor_index, row_on_screen) =
        wheel_anchor_position_for_stream(10, 5, 20, 3).expect("anchor");
    assert_eq!(row_on_screen, 4);
    assert_eq!(anchor_index, 14);

    // Scroll up anchors top row.
    let (anchor_index_up, row_on_screen_up) =
        wheel_anchor_position_for_stream(10, 5, 20, -3).expect("anchor");
    assert_eq!(row_on_screen_up, 0);
    assert_eq!(anchor_index_up, 10);
}

#[test]
fn test_should_follow_cursor_after_wheel_stays_suppressed_for_same_target() {
    let target = ScrollFollowTarget {
        scope: ScrollFollowScope::SinglePage,
        block_id: BlockId::new(),
        byte_offset: Some(3),
    };

    assert!(!should_follow_cursor_after_wheel(
        Some(&target),
        Some(&target),
    ));
}

#[test]
fn test_should_follow_cursor_after_wheel_resumes_after_target_change() {
    let suppressed = ScrollFollowTarget {
        scope: ScrollFollowScope::SinglePage,
        block_id: BlockId::new(),
        byte_offset: Some(3),
    };
    let moved = ScrollFollowTarget {
        scope: ScrollFollowScope::SinglePage,
        block_id: suppressed.block_id,
        byte_offset: Some(4),
    };

    assert!(should_follow_cursor_after_wheel(
        Some(&suppressed),
        Some(&moved),
    ));
}

#[test]
fn test_should_follow_cursor_after_wheel_stays_suppressed_when_target_unavailable() {
    let suppressed = ScrollFollowTarget {
        scope: ScrollFollowScope::JournalStream,
        block_id: BlockId::new(),
        byte_offset: Some(0),
    };

    assert!(!should_follow_cursor_after_wheel(Some(&suppressed), None));
}

#[test]
fn test_wheel_suppression_resets_for_arrow_navigation_commands() {
    assert!(should_reset_wheel_scroll_suppression_for_command(
        &Command::MoveUp
    ));
    assert!(should_reset_wheel_scroll_suppression_for_command(
        &Command::MoveDown
    ));
    assert!(should_reset_wheel_scroll_suppression_for_command(
        &Command::MoveLeft
    ));
    assert!(should_reset_wheel_scroll_suppression_for_command(
        &Command::MoveRight
    ));
    assert!(should_reset_wheel_scroll_suppression_for_command(
        &Command::SelectPrevBlock
    ));
    assert!(should_reset_wheel_scroll_suppression_for_command(
        &Command::SelectNextBlock
    ));
}

#[test]
fn test_wheel_suppression_resets_for_enter_commands() {
    assert!(should_reset_wheel_scroll_suppression_for_command(
        &Command::SplitBlock
    ));
    assert!(should_reset_wheel_scroll_suppression_for_command(
        &Command::EnterEditFromSelection
    ));
    assert!(should_reset_wheel_scroll_suppression_for_command(
        &Command::OpenTaskSourceFromSelection
    ));
    assert!(!should_reset_wheel_scroll_suppression_for_command(
        &Command::Undo
    ));
}

#[test]
fn test_wheel_suppression_resets_for_link_follow_commands() {
    assert!(should_reset_wheel_scroll_suppression_for_command(
        &Command::OpenLinkAtIndex { index: 0 }
    ));
    assert!(should_reset_wheel_scroll_suppression_for_command(
        &Command::OpenLinkAtIndex { index: 1 }
    ));
    assert!(should_reset_wheel_scroll_suppression_for_command(
        &Command::OpenFirstLink
    ));
    assert!(should_reset_wheel_scroll_suppression_for_command(
        &Command::FollowLink
    ));
}
