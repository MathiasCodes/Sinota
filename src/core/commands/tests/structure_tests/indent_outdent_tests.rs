use super::*;

// ===== Indent/Outdent Tests =====

#[test]
fn test_indent_basic() {
    // Create a document with two sibling blocks
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(parent_id));

    // Set cursor in block2
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id: block2_id,
            byte_offset: 0,
            preferred_visual_x: None,
        },
        char_selection: None,
    };

    // Indent block2 - it should become child of block1
    let result = executor.execute(Command::Indent);

    assert!(result.success);

    // Verify structure
    let block1 = executor.document.get_block(&block1_id).unwrap();
    assert_eq!(block1.children.len(), 1);
    assert_eq!(block1.children[0], block2_id);

    let block2 = executor.document.get_block(&block2_id).unwrap();
    assert_eq!(block2.parent, Some(block1_id));

    // Parent should only have block1 as child now
    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.children.len(), 1);
    assert_eq!(parent.children[0], block1_id);

    // Cursor should still be in block2
    assert_eq!(cursor_block_id(&executor), block2_id);
}

#[test]
fn test_indent_root_blocks() {
    // Test indenting a root block under another root block
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create two root blocks
    let page_key = executor
        .document
        .find_page_of_block(&cursor_block_id(&executor))
        .unwrap()
        .key
        .clone();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();

    executor
        .document
        .add_root_block_to_page(&page_key, block1_id);
    executor
        .document
        .add_root_block_to_page(&page_key, block2_id);

    // Set cursor in block2
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id: block2_id,
            byte_offset: 0,
            preferred_visual_x: None,
        },
        char_selection: None,
    };

    // Indent block2 - it should become child of block1
    let result = executor.execute(Command::Indent);

    assert!(result.success);

    // Verify structure
    let block1 = executor.document.get_block(&block1_id).unwrap();
    assert_eq!(block1.children.len(), 1);
    assert_eq!(block1.children[0], block2_id);

    let block2 = executor.document.get_block(&block2_id).unwrap();
    assert_eq!(block2.parent, Some(block1_id));

    // block2 should no longer be in root_blocks
    let page = executor.document.get_page(&page_key).unwrap();
    assert!(page.root_blocks.contains(&block1_id));
    assert!(!page.root_blocks.contains(&block2_id));

    // Cursor should still be in block2
    assert_eq!(cursor_block_id(&executor), block2_id);
}

#[test]
fn test_indent_no_previous_sibling_fails() {
    // Create a document with one block
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = executor.document.create_block();
    let block_id = executor.document.create_block();

    executor.document.set_parent(&block_id, Some(parent_id));

    // Set cursor in the only block
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id,
            byte_offset: 0,
            preferred_visual_x: None,
        },
        char_selection: None,
    };

    // Indent should fail - no previous sibling
    let result = executor.execute(Command::Indent);

    assert!(!result.success);

    // Structure should be unchanged
    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.children.len(), 1);
    assert_eq!(parent.children[0], block_id);
}

#[test]
fn test_indent_multiple_levels() {
    // Create a document with three sibling blocks
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();
    let block3_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(parent_id));
    executor.document.set_parent(&block3_id, Some(parent_id));

    // Indent block2 under block1
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id: block2_id,
            byte_offset: 0,
            preferred_visual_x: None,
        },
        char_selection: None,
    };
    let result = executor.execute(Command::Indent);
    assert!(result.success);

    // Indent block3 - it should become child of block1 (previous sibling)
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id: block3_id,
            byte_offset: 0,
            preferred_visual_x: None,
        },
        char_selection: None,
    };
    let result = executor.execute(Command::Indent);
    assert!(result.success);

    // Verify structure: block1 has both block2 and block3 as children
    let block1 = executor.document.get_block(&block1_id).unwrap();
    assert_eq!(block1.children.len(), 2);
    assert_eq!(block1.children[0], block2_id);
    assert_eq!(block1.children[1], block3_id);

    let block2 = executor.document.get_block(&block2_id).unwrap();
    assert_eq!(block2.parent, Some(block1_id));

    let block3 = executor.document.get_block(&block3_id).unwrap();
    assert_eq!(block3.parent, Some(block1_id));

    // Now indent block3 again - it should become child of block2
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id: block3_id,
            byte_offset: 0,
            preferred_visual_x: None,
        },
        char_selection: None,
    };
    let result = executor.execute(Command::Indent);
    assert!(result.success);

    // Verify final structure: block1 -> block2 -> block3
    let block1 = executor.document.get_block(&block1_id).unwrap();
    assert_eq!(block1.children.len(), 1);
    assert_eq!(block1.children[0], block2_id);

    let block2 = executor.document.get_block(&block2_id).unwrap();
    assert_eq!(block2.children.len(), 1);
    assert_eq!(block2.children[0], block3_id);

    let block3 = executor.document.get_block(&block3_id).unwrap();
    assert_eq!(block3.parent, Some(block2_id));
}

#[test]
fn test_indent_undo() {
    // Create a document with two sibling blocks
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(parent_id));

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id: block2_id,
            byte_offset: 0,
            preferred_visual_x: None,
        },
        char_selection: None,
    };

    // Indent block2
    executor.execute(Command::Indent);

    // Verify indented
    let block2 = executor.document.get_block(&block2_id).unwrap();
    assert_eq!(block2.parent, Some(block1_id));

    // Undo
    let result = executor.execute(Command::Undo);
    assert!(result.success);

    // Verify structure restored
    let block1 = executor.document.get_block(&block1_id).unwrap();
    assert_eq!(block1.children.len(), 0);

    let block2 = executor.document.get_block(&block2_id).unwrap();
    assert_eq!(block2.parent, Some(parent_id));

    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.children.len(), 2);
    assert_eq!(parent.children[0], block1_id);
    assert_eq!(parent.children[1], block2_id);

    // Cursor should be restored
    assert_eq!(cursor_block_id(&executor), block2_id);
}

#[test]
fn test_outdent_basic() {
    // Create a document with nested blocks
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(block1_id));

    // Set cursor in block2
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id: block2_id,
            byte_offset: 0,
            preferred_visual_x: None,
        },
        char_selection: None,
    };

    // Outdent block2 - it should become sibling of block1
    let result = executor.execute(Command::Outdent);

    assert!(result.success);

    // Verify structure
    let block1 = executor.document.get_block(&block1_id).unwrap();
    assert_eq!(block1.children.len(), 0);

    let block2 = executor.document.get_block(&block2_id).unwrap();
    assert_eq!(block2.parent, Some(parent_id));

    // Parent should have both blocks as children
    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.children.len(), 2);
    assert_eq!(parent.children[0], block1_id);
    assert_eq!(parent.children[1], block2_id);

    // Cursor should still be in block2
    assert_eq!(cursor_block_id(&executor), block2_id);
}

#[test]
fn test_outdent_no_parent_fails() {
    // Create a document with a root-level block (already at root level)
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // The initial block created by OpenTodayJournal is already at root level
    let root_block_id = cursor_block_id(&executor);

    // Outdent should fail - block is already at root level
    let result = executor.execute(Command::Outdent);

    assert!(!result.success);

    // Block should still be a root block with no parent
    let block = executor.document.get_block(&root_block_id).unwrap();
    assert!(block.parent.is_none());
}

#[test]
fn test_outdent_to_root_level() {
    // Create a document with a block that has a root-level parent
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let page_key = executor
        .document
        .find_page_of_block(&cursor_block_id(&executor))
        .unwrap()
        .key
        .clone();
    let parent_id = executor.document.create_block();
    let block_id = executor.document.create_block();

    // Set up: parent is a root block, block is child of parent
    executor
        .document
        .add_root_block_to_page(&page_key, parent_id);
    executor.document.set_parent(&block_id, Some(parent_id));

    // Set cursor in the child block
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id,
            byte_offset: 0,
            preferred_visual_x: None,
        },
        char_selection: None,
    };

    // Outdent should succeed - block becomes a root block after parent
    let result = executor.execute(Command::Outdent);

    assert!(result.success);

    // Block should now be a root block (no parent)
    let block = executor.document.get_block(&block_id).unwrap();
    assert!(block.parent.is_none());

    // Parent should have no children
    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.children.len(), 0);

    // Both should be root blocks in the page
    let page = executor.document.get_page(&page_key).unwrap();
    assert!(page.root_blocks.contains(&parent_id));
    assert!(page.root_blocks.contains(&block_id));
}

#[test]
fn test_outdent_undo() {
    // Create a document with nested blocks
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(block1_id));

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id: block2_id,
            byte_offset: 0,
            preferred_visual_x: None,
        },
        char_selection: None,
    };

    // Outdent block2
    executor.execute(Command::Outdent);

    // Verify outdented
    let block2 = executor.document.get_block(&block2_id).unwrap();
    assert_eq!(block2.parent, Some(parent_id));

    // Undo
    let result = executor.execute(Command::Undo);
    assert!(result.success);

    // Verify structure restored
    let block1 = executor.document.get_block(&block1_id).unwrap();
    assert_eq!(block1.children.len(), 1);
    assert_eq!(block1.children[0], block2_id);

    let block2 = executor.document.get_block(&block2_id).unwrap();
    assert_eq!(block2.parent, Some(block1_id));

    // Cursor should be restored
    assert_eq!(cursor_block_id(&executor), block2_id);
}

#[test]
fn test_indent_outdent_roundtrip() {
    // Create a document with two sibling blocks
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(parent_id));

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id: block2_id,
            byte_offset: 0,
            preferred_visual_x: None,
        },
        char_selection: None,
    };

    // Indent block2
    executor.execute(Command::Indent);

    // Verify indented
    let block2 = executor.document.get_block(&block2_id).unwrap();
    assert_eq!(block2.parent, Some(block1_id));

    // Outdent block2
    executor.execute(Command::Outdent);

    // Verify back to original structure
    let block1 = executor.document.get_block(&block1_id).unwrap();
    assert_eq!(block1.children.len(), 0);

    let block2 = executor.document.get_block(&block2_id).unwrap();
    assert_eq!(block2.parent, Some(parent_id));

    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.children.len(), 2);
    assert_eq!(parent.children[0], block1_id);
    assert_eq!(parent.children[1], block2_id);
}

#[test]
fn test_indent_preserves_children() {
    // Create a document with blocks that have children
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();
    let block2_child_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(parent_id));
    executor
        .document
        .set_parent(&block2_child_id, Some(block2_id));

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id: block2_id,
            byte_offset: 0,
            preferred_visual_x: None,
        },
        char_selection: None,
    };

    // Indent block2 (which has a child)
    let result = executor.execute(Command::Indent);
    assert!(result.success);

    // Verify block2 still has its child
    let block2 = executor.document.get_block(&block2_id).unwrap();
    assert_eq!(block2.children.len(), 1);
    assert_eq!(block2.children[0], block2_child_id);

    // Verify block2_child still has block2 as parent
    let block2_child = executor.document.get_block(&block2_child_id).unwrap();
    assert_eq!(block2_child.parent, Some(block2_id));
}

#[test]
fn test_outdent_preserves_children() {
    // Create a document with nested blocks
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();
    let block2_child_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(block1_id));
    executor
        .document
        .set_parent(&block2_child_id, Some(block2_id));

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id: block2_id,
            byte_offset: 0,
            preferred_visual_x: None,
        },
        char_selection: None,
    };

    // Outdent block2 (which has a child)
    let result = executor.execute(Command::Outdent);
    assert!(result.success);

    // Verify block2 still has its child
    let block2 = executor.document.get_block(&block2_id).unwrap();
    assert_eq!(block2.children.len(), 1);
    assert_eq!(block2.children[0], block2_child_id);

    // Verify block2_child still has block2 as parent
    let block2_child = executor.document.get_block(&block2_child_id).unwrap();
    assert_eq!(block2_child.parent, Some(block2_id));
}

#[test]
fn test_outdent_line_stable_adopts_following_siblings() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let page_key = PageKey::from_name(Page::DEFAULT_NAME);
    let parent_id = executor.document.create_block();
    let block_11_id = executor.document.create_block();
    let new_empty_id = executor.document.create_block();
    let block_12_id = executor.document.create_block();

    executor
        .document
        .add_root_block_to_page(&page_key, parent_id);
    executor.document.set_parent(&block_11_id, Some(parent_id));
    executor.document.set_parent(&new_empty_id, Some(parent_id));
    executor.document.set_parent(&block_12_id, Some(parent_id));

    set_cursor(&mut executor, new_empty_id, 0);
    let result = executor.execute(Command::Outdent);
    assert!(result.success);

    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.children, vec![block_11_id]);

    let new_empty = executor.document.get_block(&new_empty_id).unwrap();
    assert_eq!(new_empty.parent, None);
    assert_eq!(new_empty.children, vec![block_12_id]);

    let block_12 = executor.document.get_block(&block_12_id).unwrap();
    assert_eq!(block_12.parent, Some(new_empty_id));
}

#[test]
fn test_outdent_line_stable_undo_restores_following_sibling_parentage() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let page_key = PageKey::from_name(Page::DEFAULT_NAME);
    let parent_id = executor.document.create_block();
    let block_11_id = executor.document.create_block();
    let new_empty_id = executor.document.create_block();
    let block_12_id = executor.document.create_block();

    executor
        .document
        .add_root_block_to_page(&page_key, parent_id);
    executor.document.set_parent(&block_11_id, Some(parent_id));
    executor.document.set_parent(&new_empty_id, Some(parent_id));
    executor.document.set_parent(&block_12_id, Some(parent_id));

    set_cursor(&mut executor, new_empty_id, 0);
    assert!(executor.execute(Command::Outdent).success);

    let undo_result = executor.execute(Command::Undo);
    assert!(undo_result.success);

    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(
        parent.children,
        vec![block_11_id, new_empty_id, block_12_id]
    );

    let new_empty = executor.document.get_block(&new_empty_id).unwrap();
    assert_eq!(new_empty.parent, Some(parent_id));
    assert!(new_empty.children.is_empty());

    let block_12 = executor.document.get_block(&block_12_id).unwrap();
    assert_eq!(block_12.parent, Some(parent_id));
}

#[test]
fn test_outdent_line_stable_undo_redo_roundtrip() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let page_key = PageKey::from_name(Page::DEFAULT_NAME);
    let parent_id = executor.document.create_block();
    let block_11_id = executor.document.create_block();
    let new_empty_id = executor.document.create_block();
    let block_12_id = executor.document.create_block();

    executor
        .document
        .add_root_block_to_page(&page_key, parent_id);
    executor.document.set_parent(&block_11_id, Some(parent_id));
    executor.document.set_parent(&new_empty_id, Some(parent_id));
    executor.document.set_parent(&block_12_id, Some(parent_id));

    set_cursor(&mut executor, new_empty_id, 0);
    assert!(executor.execute(Command::Outdent).success);
    assert!(executor.execute(Command::Undo).success);
    assert!(executor.execute(Command::Redo).success);

    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.children, vec![block_11_id]);
    let outdented = executor.document.get_block(&new_empty_id).unwrap();
    assert!(outdented.parent.is_none());
    assert_eq!(outdented.children, vec![block_12_id]);
    assert_eq!(
        executor.document.get_block(&block_12_id).unwrap().parent,
        Some(new_empty_id)
    );
}

#[test]
fn test_indent_invalidates_viewport() {
    // Create a document with two sibling blocks
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(parent_id));

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id: block2_id,
            byte_offset: 0,
            preferred_visual_x: None,
        },
        char_selection: None,
    };

    // Indent block2
    let result = executor.execute(Command::Indent);

    assert!(result.success);
    assert!(
        result
            .invalidations
            .invalidations
            .contains(&Invalidation::Viewport)
    );
}

#[test]
fn test_outdent_invalidates_viewport() {
    // Create a document with nested blocks
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(block1_id));

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id: block2_id,
            byte_offset: 0,
            preferred_visual_x: None,
        },
        char_selection: None,
    };

    // Outdent block2
    let result = executor.execute(Command::Outdent);

    assert!(result.success);
    assert!(
        result
            .invalidations
            .invalidations
            .contains(&Invalidation::Viewport)
    );
}
