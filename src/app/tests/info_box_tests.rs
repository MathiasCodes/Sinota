//! Tests for info box rendering (wrap_info_box_lines, info_box_rect, hide_link_target_box_for_collision)

use ratatui::prelude::Rect;

use crate::app::main_loop_helpers::{
    hide_link_target_box_for_collision, info_box_rect, wrap_info_box_lines,
};
use crate::core::config::InfoBoxPosition;

#[test]
fn test_wrap_info_box_lines_limits_height_and_truncates() {
    let text = "one two three four five six seven eight nine ten";
    let lines = wrap_info_box_lines(text, 8, 4);
    assert_eq!(lines.len(), 4);
    assert!(lines[3].ends_with('…'));
}

#[test]
fn test_info_box_rect_respects_eighty_percent_max_width() {
    let area = Rect::new(0, 0, 100, 20);
    let lines = vec!["x".repeat(200)];
    let rect = info_box_rect(area, InfoBoxPosition::TopLeft, &lines);
    assert_eq!(rect.width, 80);
}

#[test]
fn test_info_box_rect_bottom_right_anchor() {
    let area = Rect::new(5, 3, 50, 10);
    let lines = vec!["abc".to_string()];
    let rect = info_box_rect(area, InfoBoxPosition::BottomRight, &lines);
    assert_eq!(rect.x + rect.width, area.x + area.width);
    assert_eq!(rect.y + rect.height, area.y + area.height);
}

#[test]
fn test_info_box_rect_top_left_anchor_starts_at_area_origin() {
    let area = Rect::new(7, 4, 40, 12);
    let lines = vec!["line".to_string()];
    let rect = info_box_rect(area, InfoBoxPosition::TopLeft, &lines);
    assert_eq!(rect.x, area.x);
    assert_eq!(rect.y, area.y);
}

#[test]
fn test_hide_link_target_box_when_positions_collide() {
    assert!(hide_link_target_box_for_collision(
        true,
        true,
        InfoBoxPosition::TopRight,
        InfoBoxPosition::TopRight
    ));
    assert!(!hide_link_target_box_for_collision(
        true,
        true,
        InfoBoxPosition::TopRight,
        InfoBoxPosition::BottomRight
    ));
}
