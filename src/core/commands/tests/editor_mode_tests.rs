// Unit tests for EditorMode helpers.
//
// Currently focused on `carry_over_to`, the destination-mode resolver used by
// view-target navigation per spec/20-editor-interaction.md §2.3.1 (c).

use crate::core::commands::types::{CharSelection, EditorMode, MultiBlockSelection};
use crate::core::cursor::Cursor;
use crate::core::document::BlockId;

#[test]
fn carry_over_from_edit_lands_in_edit_at_target_offset_zero() {
    let source_block = BlockId::new();
    let target_block = BlockId::new();
    let source = EditorMode::Edit {
        cursor: Cursor::new(source_block, 17),
        char_selection: Some(CharSelection { anchor_offset: 5 }),
    };

    let dest = source.carry_over_to(target_block);

    match dest {
        EditorMode::Edit {
            cursor,
            char_selection,
        } => {
            assert_eq!(cursor.block_id, target_block);
            assert_eq!(cursor.byte_offset, 0);
            assert!(
                char_selection.is_none(),
                "char_selection must be cleared on navigation"
            );
        }
        other => panic!("expected Edit destination, got {other:?}"),
    }
}

#[test]
fn carry_over_from_select_lands_in_select_with_target_selected() {
    let prev_block = BlockId::new();
    let other_block = BlockId::new();
    let target_block = BlockId::new();
    let source = EditorMode::Select {
        selected_block: Some(prev_block),
        multi_block_selection: Some(MultiBlockSelection {
            anchor_block_id: prev_block,
            selected_block_ids: vec![prev_block, other_block],
        }),
        table_row_selection: None,
    };

    let dest = source.carry_over_to(target_block);

    match dest {
        EditorMode::Select {
            selected_block,
            multi_block_selection,
            table_row_selection,
        } => {
            assert_eq!(selected_block, Some(target_block));
            assert!(
                multi_block_selection.is_none(),
                "multi_block_selection must not carry across navigation"
            );
            assert!(
                table_row_selection.is_none(),
                "table_row_selection must not carry across navigation"
            );
        }
        other => panic!("expected Select destination, got {other:?}"),
    }
}

#[test]
fn carry_over_from_select_with_no_selection_still_selects_target() {
    let target_block = BlockId::new();
    let source = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };

    let dest = source.carry_over_to(target_block);

    assert_eq!(dest.selected_block(), Some(target_block));
    assert!(dest.is_select_mode());
}

#[test]
fn carry_over_from_visual_collapses_to_select_on_target() {
    let anchor_block = BlockId::new();
    let head_block = BlockId::new();
    let target_block = BlockId::new();
    let source = EditorMode::Visual {
        anchor: Cursor::new(anchor_block, 3),
        head: Cursor::new(head_block, 9),
    };

    let dest = source.carry_over_to(target_block);

    assert!(
        dest.is_select_mode(),
        "Visual must collapse to Select on navigation"
    );
    assert_eq!(dest.selected_block(), Some(target_block));
}
