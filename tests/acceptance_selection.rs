use sinota::core::commands::types::{CharSelection, MultiBlockSelection};
use sinota::core::commands::{Command, CommandExecutor, EditorMode};
use sinota::core::cursor::Cursor;
use sinota::core::document::{BlockId, Document, PageKey};
use sinota::core::index::LinkIndex;
use std::cell::RefCell;
use std::rc::Rc;

fn setup_page_with_blocks(texts: &[&str]) -> (CommandExecutor, PageKey, Vec<BlockId>) {
    let mut document = Document::new();
    document.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");
    let mut blocks = Vec::new();
    for text in texts {
        let block_id = document.create_block_with_text(text);
        document.add_root_block_to_page(&page_key, block_id);
        blocks.push(block_id);
    }
    let cursor = Cursor::new(blocks[0], 0);
    let executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    (executor, page_key, blocks)
}

#[test]
fn acceptance_cs1_shift_left_extends_by_grapheme() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["abcd"]);
    let block_id = blocks[0];
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, 2),
        char_selection: None,
    });

    let result = executor.execute(Command::ExtendSelectionLeft);
    assert!(result.success);

    let EditorMode::Edit {
        cursor,
        char_selection: Some(selection),
    } = executor.editor_mode()
    else {
        panic!("Expected Edit mode with char selection");
    };

    assert_eq!(selection.anchor_offset, 2);
    assert_eq!(cursor.byte_offset, 1);
    assert_eq!(executor.editor_mode().get_selection_range(), Some((1, 2)));
}

#[test]
fn acceptance_cs1_shift_right_extends_by_grapheme() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["abcd"]);
    let block_id = blocks[0];
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, 1),
        char_selection: None,
    });

    let result = executor.execute(Command::ExtendSelectionRight);
    assert!(result.success);

    let EditorMode::Edit {
        cursor,
        char_selection: Some(selection),
    } = executor.editor_mode()
    else {
        panic!("Expected Edit mode with char selection");
    };

    assert_eq!(selection.anchor_offset, 1);
    assert_eq!(cursor.byte_offset, 2);
    assert_eq!(executor.editor_mode().get_selection_range(), Some((1, 2)));
}

#[test]
fn acceptance_cs2_shift_up_moves_by_visual_line() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["abcdefghij"]);
    let block_id = blocks[0];
    executor.set_wrap_width(4);
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, 5),
        char_selection: None,
    });

    let result = executor.execute(Command::ExtendSelectionUp);
    assert!(result.success);

    let EditorMode::Edit {
        cursor,
        char_selection: Some(selection),
    } = executor.editor_mode()
    else {
        panic!("Expected Edit mode with char selection");
    };

    assert_eq!(selection.anchor_offset, 5);
    assert!(cursor.byte_offset < 4);
}

#[test]
fn acceptance_cs2_shift_down_moves_by_visual_line() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["abcdefghij"]);
    let block_id = blocks[0];
    executor.set_wrap_width(4);
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, 2),
        char_selection: None,
    });

    let result = executor.execute(Command::ExtendSelectionDown);
    assert!(result.success);

    let EditorMode::Edit {
        cursor,
        char_selection: Some(selection),
    } = executor.editor_mode()
    else {
        panic!("Expected Edit mode with char selection");
    };

    assert_eq!(selection.anchor_offset, 2);
    assert!(cursor.byte_offset >= 4);
}

#[test]
fn acceptance_cs3_horizontal_selection_stops_at_block_start() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["abc"]);
    let block_id = blocks[0];
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, 0),
        char_selection: None,
    });

    let result = executor.execute(Command::ExtendSelectionLeft);
    assert!(result.success);

    let EditorMode::Edit {
        cursor,
        char_selection,
    } = executor.editor_mode()
    else {
        panic!("Expected Edit mode");
    };

    assert_eq!(cursor.byte_offset, 0);
    assert!(char_selection.is_none());
}

#[test]
fn acceptance_cs4_shift_up_at_boundary_enters_select() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["first", "second"]);
    let first = blocks[0];
    let second = blocks[1];
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(second, 0),
        char_selection: None,
    });

    let result = executor.execute(Command::ExtendSelectionUp);
    assert!(result.success);

    // Per spec §11.3: "Both blocks (start block and target block) become selected"
    match executor.editor_mode() {
        EditorMode::Select {
            selected_block,
            multi_block_selection,
            ..
        } => {
            // selected_block is the anchor (original block where we started)
            assert_eq!(selected_block, Some(second));
            // Multi-block selection includes both blocks
            let mbs = multi_block_selection
                .as_ref()
                .expect("Expected multi-block selection");
            assert_eq!(mbs.anchor_block_id, second);
            assert_eq!(mbs.selected_block_ids.len(), 2);
            assert!(mbs.selected_block_ids.contains(&first));
            assert!(mbs.selected_block_ids.contains(&second));
        }
        _ => panic!("Expected Select mode"),
    }
}

#[test]
fn acceptance_cs5_backspace_deletes_selected_characters() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["hello"]);
    let block_id = blocks[0];
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, 3),
        char_selection: Some(CharSelection { anchor_offset: 0 }),
    });

    let result = executor.execute(Command::DeleteBackward);
    assert!(result.success);

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text.to_string(), "lo");

    let EditorMode::Edit { cursor, .. } = executor.editor_mode() else {
        panic!("Expected Edit mode");
    };
    assert_eq!(cursor.byte_offset, 0);
}

#[test]
fn acceptance_cs6_typing_replaces_selected_text() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["hello"]);
    let block_id = blocks[0];
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, 5),
        char_selection: Some(CharSelection { anchor_offset: 0 }),
    });

    let result = executor.execute(Command::InsertText {
        text: "x".to_string(),
    });
    assert!(result.success);

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text.to_string(), "x");

    let EditorMode::Edit { cursor, .. } = executor.editor_mode() else {
        panic!("Expected Edit mode");
    };
    assert_eq!(cursor.byte_offset, 1);
}

#[test]
fn acceptance_cs7_escape_clears_selection_in_edit() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["hello"]);
    let block_id = blocks[0];
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, 2),
        char_selection: Some(CharSelection { anchor_offset: 0 }),
    });

    let result = executor.execute(Command::EnterSelectionMode);
    assert!(result.success);

    let EditorMode::Edit { char_selection, .. } = executor.editor_mode() else {
        panic!("Expected Edit mode");
    };
    assert!(char_selection.is_none());
}

#[test]
fn acceptance_mb1_shift_up_down_extends_and_shrinks() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["A", "B", "C"]);
    let block_b = blocks[1];
    let block_c = blocks[2];

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_b),
        multi_block_selection: None,
        table_row_selection: None,
    });

    executor.execute(Command::ExtendBlockSelectionDown);
    let EditorMode::Select {
        multi_block_selection: Some(selection),
        ..
    } = executor.editor_mode()
    else {
        panic!("Expected multi-block selection");
    };
    assert!(selection.selected_block_ids.contains(&block_b));
    assert!(selection.selected_block_ids.contains(&block_c));

    executor.execute(Command::ExtendBlockSelectionUp);
    let EditorMode::Select {
        multi_block_selection: Some(selection),
        ..
    } = executor.editor_mode()
    else {
        panic!("Expected multi-block selection");
    };
    assert!(selection.selected_block_ids.contains(&block_b));
    assert!(!selection.selected_block_ids.contains(&block_c));
}

#[test]
fn acceptance_mb2_selection_grows_both_directions() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["A", "B", "C"]);
    let block_a = blocks[0];
    let block_b = blocks[1];

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_b),
        multi_block_selection: None,
        table_row_selection: None,
    });

    executor.execute(Command::ExtendBlockSelectionDown);
    executor.execute(Command::ExtendBlockSelectionUp);
    executor.execute(Command::ExtendBlockSelectionUp);

    let EditorMode::Select {
        multi_block_selection: Some(selection),
        ..
    } = executor.editor_mode()
    else {
        panic!("Expected multi-block selection");
    };

    assert!(selection.selected_block_ids.contains(&block_a));
    assert!(selection.selected_block_ids.contains(&block_b));
}

#[test]
fn acceptance_mb3_children_are_implicitly_selected() {
    let mut document = Document::new();
    document.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);

    let child = document.create_block_with_text("child");
    document.set_parent(&child, Some(block_b));

    let cursor = Cursor::new(block_b, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_b),
        multi_block_selection: Some(MultiBlockSelection {
            anchor_block_id: block_b,
            selected_block_ids: vec![block_b],
        }),
        table_row_selection: None,
    });

    let result = executor.execute(Command::DeleteMultiBlockSelection);
    assert!(result.success);

    assert!(executor.document.get_block(&block_a).is_some());
    assert!(executor.document.get_block(&block_b).is_none());
    assert!(executor.document.get_block(&child).is_none());
}

#[test]
fn acceptance_mb4_delete_removes_all_selected_blocks() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["A", "B", "C"]);
    let block_a = blocks[0];
    let block_b = blocks[1];
    let block_c = blocks[2];

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_b),
        multi_block_selection: None,
        table_row_selection: None,
    });

    executor.execute(Command::ExtendBlockSelectionDown);
    executor.execute(Command::ExtendBlockSelectionDown);

    let result = executor.execute(Command::DeleteMultiBlockSelection);
    assert!(result.success);

    assert!(executor.document.get_block(&block_a).is_some());
    assert!(executor.document.get_block(&block_b).is_none());
    assert!(executor.document.get_block(&block_c).is_none());
}

#[test]
fn acceptance_mb5_indent_outdent_apply_to_all_selected() {
    let (mut executor, page_key, blocks) = setup_page_with_blocks(&["A", "B", "C"]);
    let block_a = blocks[0];
    let block_b = blocks[1];
    let block_c = blocks[2];

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_b),
        multi_block_selection: None,
        table_row_selection: None,
    });

    executor.execute(Command::ExtendBlockSelectionDown);
    executor.execute(Command::ExtendBlockSelectionDown);

    let indent_result = executor.execute(Command::IndentMultiBlockSelection);
    assert!(indent_result.success);

    let block_b_after = executor.document.get_block(&block_b).unwrap();
    let block_c_after = executor.document.get_block(&block_c).unwrap();
    assert_eq!(block_b_after.parent, Some(block_a));
    assert_eq!(block_c_after.parent, Some(block_a));

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_b),
        multi_block_selection: Some(MultiBlockSelection {
            anchor_block_id: block_b,
            selected_block_ids: vec![block_b, block_c],
        }),
        table_row_selection: None,
    });

    let outdent_result = executor.execute(Command::OutdentMultiBlockSelection);
    assert!(outdent_result.success);

    let page = executor.document.get_page(&page_key).unwrap();
    assert!(page.root_blocks.contains(&block_b));
    assert!(page.root_blocks.contains(&block_c));
}

#[test]
fn acceptance_mb6_indent_aborts_if_any_block_invalid() {
    let (mut executor, page_key, blocks) = setup_page_with_blocks(&["A", "B"]);
    let block_a = blocks[0];
    let block_b = blocks[1];

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_a),
        multi_block_selection: Some(MultiBlockSelection {
            anchor_block_id: block_a,
            selected_block_ids: vec![block_a, block_b],
        }),
        table_row_selection: None,
    });

    let result = executor.execute(Command::IndentMultiBlockSelection);
    assert!(!result.success);

    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![block_a, block_b]);
}

#[test]
fn acceptance_mb7_return_to_edit_uses_anchor() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["Alpha", "Beta"]);
    let block_a = blocks[0];
    let block_b = blocks[1];

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_b),
        multi_block_selection: Some(MultiBlockSelection {
            anchor_block_id: block_a,
            selected_block_ids: vec![block_a, block_b],
        }),
        table_row_selection: None,
    });

    let result = executor.execute(Command::EnterEditFromSelection);
    assert!(result.success);

    let EditorMode::Edit { cursor, .. } = executor.editor_mode() else {
        panic!("Expected Edit mode");
    };
    let block = executor.document.get_block(&block_a).unwrap();
    assert_eq!(cursor.block_id, block_a);
    assert_eq!(cursor.byte_offset, block.text.len_bytes());
}

#[test]
fn acceptance_mb8_root_level_sibling_traversal_preserves_implicit_children() {
    let mut document = Document::new();
    document.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let block_a = document.create_block_with_text("A");
    document.add_root_block_to_page(&page_key, block_a);
    let child_a = document.create_block_with_text("A1");
    document.set_parent(&child_a, Some(block_a));

    let block_b = document.create_block_with_text("B");
    document.add_root_block_to_page(&page_key, block_b);

    let cursor = Cursor::new(block_a, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_a),
        multi_block_selection: None,
        table_row_selection: None,
    });

    let result = executor.execute(Command::ExtendBlockSelectionDown);
    assert!(result.success);

    let EditorMode::Select {
        selected_block: Some(selected_block),
        multi_block_selection: Some(selection),
        ..
    } = executor.editor_mode()
    else {
        panic!("Expected multi-block selection");
    };
    assert_eq!(selected_block, block_a);
    assert_eq!(selection.anchor_block_id, block_a);
    assert_eq!(selection.selected_block_ids, vec![block_a, block_b]);
}

#[test]
fn acceptance_mb9_nested_sibling_traversal_preserves_implicit_children() {
    let mut document = Document::new();
    document.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let parent = document.create_block_with_text("Parent");
    document.add_root_block_to_page(&page_key, parent);

    let block_a = document.create_block_with_text("A");
    document.set_parent(&block_a, Some(parent));
    let child_a = document.create_block_with_text("A1");
    document.set_parent(&child_a, Some(block_a));

    let block_b = document.create_block_with_text("B");
    document.set_parent(&block_b, Some(parent));
    let child_b = document.create_block_with_text("B1");
    document.set_parent(&child_b, Some(block_b));

    let cursor = Cursor::new(block_a, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_a),
        multi_block_selection: None,
        table_row_selection: None,
    });

    let result = executor.execute(Command::ExtendBlockSelectionDown);
    assert!(result.success);

    let EditorMode::Select {
        selected_block: Some(selected_block),
        multi_block_selection: Some(selection),
        ..
    } = executor.editor_mode()
    else {
        panic!("Expected multi-block selection");
    };
    assert_eq!(selected_block, block_a);
    assert_eq!(selection.anchor_block_id, block_a);
    assert_eq!(selection.selected_block_ids, vec![block_a, block_b]);
}

#[test]
fn acceptance_mb10_multi_block_selection_shrinks_and_grows_in_both_directions() {
    let (mut executor, _page_key, blocks) = setup_page_with_blocks(&["A", "B", "C"]);
    let block_a = blocks[0];
    let block_b = blocks[1];
    let block_c = blocks[2];

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_b),
        multi_block_selection: None,
        table_row_selection: None,
    });

    executor.execute(Command::ExtendBlockSelectionDown);
    let EditorMode::Select {
        multi_block_selection: Some(selection),
        ..
    } = executor.editor_mode()
    else {
        panic!("Expected multi-block selection");
    };
    assert_eq!(selection.selected_block_ids, vec![block_b, block_c]);

    executor.execute(Command::ExtendBlockSelectionUp);
    let EditorMode::Select {
        multi_block_selection: Some(selection),
        ..
    } = executor.editor_mode()
    else {
        panic!("Expected multi-block selection");
    };
    assert_eq!(selection.selected_block_ids, vec![block_b]);

    executor.execute(Command::ExtendBlockSelectionUp);
    let EditorMode::Select {
        multi_block_selection: Some(selection),
        ..
    } = executor.editor_mode()
    else {
        panic!("Expected multi-block selection");
    };
    assert_eq!(selection.selected_block_ids, vec![block_a, block_b]);

    executor.execute(Command::ExtendBlockSelectionDown);
    let EditorMode::Select {
        multi_block_selection: Some(selection),
        ..
    } = executor.editor_mode()
    else {
        panic!("Expected multi-block selection");
    };
    assert_eq!(selection.selected_block_ids, vec![block_b]);

    executor.execute(Command::ExtendBlockSelectionDown);
    let EditorMode::Select {
        multi_block_selection: Some(selection),
        ..
    } = executor.editor_mode()
    else {
        panic!("Expected multi-block selection");
    };
    assert_eq!(selection.selected_block_ids, vec![block_b, block_c]);
}
