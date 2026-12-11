use super::*;

// ===== DeleteForward Tests (K1) =====

#[test]
fn test_delete_forward_basic() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    executor.execute(Command::InsertText {
        text: "abc".to_string(),
    });
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = 1; // between a|bc
    }

    let result = executor.execute(Command::DeleteForward);

    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 1); // cursor stays
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "ac");
}

#[test]
fn test_delete_forward_grapheme_aware() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    executor.execute(Command::InsertText {
        text: "👍a".to_string(),
    });
    let block_id = cursor_block_id(&executor);
    set_cursor(&mut executor, block_id, 0);

    executor.execute(Command::DeleteForward);

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "a");
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_delete_forward_at_end_no_next_fails() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    executor.execute(Command::InsertText {
        text: "hi".to_string(),
    });
    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = 2;
    } // end

    let result = executor.execute(Command::DeleteForward);

    assert!(!result.success);
}

#[test]
fn test_delete_forward_merge_basic() {
    // Acceptance test A7: Delete at block end merges
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create parent and two child blocks
    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(parent_id));

    {
        let block1 = executor.document.get_block_mut(&block1_id).unwrap();
        block1.insert_text(0, "abc");
    }
    {
        let block2 = executor.document.get_block_mut(&block2_id).unwrap();
        block2.insert_text(0, "def");
    }

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id: block1_id,
            byte_offset: 3,
            preferred_visual_x: None,
        },
        char_selection: None,
    };

    let result = executor.execute(Command::DeleteForward);

    assert!(result.success);
    let block1 = executor.document.get_block(&block1_id).unwrap();
    assert_eq!(block1.text_content(), "abcdef");
    assert_eq!(cursor_block_id(&executor), block1_id);
    assert_eq!(cursor_byte_offset(&executor), 3); // merge boundary
    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.children.len(), 1);
    assert!(executor.document.get_block(&block2_id).is_none());
    assert!(
        result
            .invalidations
            .invalidations
            .contains(&Invalidation::Block(block1_id))
    );
    assert!(
        result
            .invalidations
            .invalidations
            .contains(&Invalidation::Viewport)
    );
}

#[test]
fn test_delete_forward_merges_first_child_when_at_end() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = cursor_block_id(&executor);
    executor.execute(Command::InsertText {
        text: "parent".to_string(),
    });
    let child_id = executor.document.create_block();
    executor.document.set_parent(&child_id, Some(parent_id));
    executor
        .document
        .get_block_mut(&child_id)
        .unwrap()
        .insert_text(0, "child");

    set_cursor(&mut executor, parent_id, "parent".len());

    let result = executor.execute(Command::DeleteForward);

    assert!(result.success);
    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.text_content(), "parentchild");
    assert!(executor.document.get_block(&child_id).is_none());
    assert!(parent.children.is_empty());
    assert_eq!(cursor_block_id(&executor), parent_id);
    assert_eq!(cursor_byte_offset(&executor), "parent".len());
}

#[test]
fn test_delete_forward_merges_child_with_children_and_reparents_grandchildren() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = cursor_block_id(&executor);
    executor.execute(Command::InsertText {
        text: "parent".to_string(),
    });
    let child_id = executor.document.create_block();
    executor.document.set_parent(&child_id, Some(parent_id));
    executor
        .document
        .get_block_mut(&child_id)
        .unwrap()
        .insert_text(0, "child");

    let grandchild_id = executor.document.create_block();
    executor.document.set_parent(&grandchild_id, Some(child_id));

    set_cursor(&mut executor, parent_id, "parent".len());

    let result = executor.execute(Command::DeleteForward);

    assert!(result.success);
    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.text_content(), "parentchild");
    assert!(executor.document.get_block(&child_id).is_none());
    assert_eq!(parent.children.len(), 1);
    assert_eq!(parent.children[0], grandchild_id);
    assert_eq!(
        executor.document.get_block(&grandchild_id).unwrap().parent,
        Some(parent_id)
    );
}

#[test]
fn test_delete_forward_merges_next_sibling_with_children_and_reparents() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let page_key = PageKey::from_name(Page::DEFAULT_NAME);
    let block1_id = cursor_block_id(&executor);
    executor.execute(Command::InsertText {
        text: "".to_string(),
    });
    let block2_id = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&page_key, block2_id);
    executor
        .document
        .get_block_mut(&block2_id)
        .unwrap()
        .insert_text(0, "Block 2");

    let grandchild_id = executor.document.create_block();
    executor
        .document
        .set_parent(&grandchild_id, Some(block2_id));
    executor
        .document
        .get_block_mut(&grandchild_id)
        .unwrap()
        .insert_text(0, "Block 2.1");

    set_cursor(&mut executor, block1_id, 0);
    let result = executor.execute(Command::DeleteForward);

    assert!(result.success);
    assert_eq!(
        executor
            .document
            .get_block(&block1_id)
            .unwrap()
            .text_content(),
        "Block 2"
    );
    assert!(executor.document.get_block(&block2_id).is_none());
    let merged = executor.document.get_block(&block1_id).unwrap();
    assert_eq!(merged.children, vec![grandchild_id]);
    assert_eq!(
        executor.document.get_block(&grandchild_id).unwrap().parent,
        Some(block1_id)
    );
}

#[test]
fn test_delete_forward_merge_with_reparented_children_undo_restores_structure() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let page_key = PageKey::from_name(Page::DEFAULT_NAME);
    let block1_id = cursor_block_id(&executor);
    let block2_id = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&page_key, block2_id);
    executor
        .document
        .get_block_mut(&block2_id)
        .unwrap()
        .insert_text(0, "Block 2");
    let grandchild_id = executor.document.create_block();
    executor
        .document
        .set_parent(&grandchild_id, Some(block2_id));

    set_cursor(&mut executor, block1_id, 0);
    let merge_result = executor.execute(Command::DeleteForward);
    assert!(merge_result.success);
    let undo_result = executor.execute(Command::Undo);
    assert!(undo_result.success);

    assert!(executor.document.get_block(&block2_id).is_some());
    assert_eq!(
        executor
            .document
            .get_block(&block1_id)
            .unwrap()
            .children
            .len(),
        0
    );
    assert_eq!(
        executor.document.get_block(&block2_id).unwrap().children,
        vec![grandchild_id]
    );
    assert_eq!(
        executor.document.get_block(&grandchild_id).unwrap().parent,
        Some(block2_id)
    );
}

#[test]
fn test_delete_forward_merge_unicode() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(parent_id));

    {
        let block1 = executor.document.get_block_mut(&block1_id).unwrap();
        block1.insert_text(0, "hello 👍");
    }
    {
        let block2 = executor.document.get_block_mut(&block2_id).unwrap();
        block2.insert_text(0, "🌍 world");
    }

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id: block1_id,
            byte_offset: 10,
            preferred_visual_x: None,
        },
        char_selection: None,
    };

    let result = executor.execute(Command::DeleteForward);

    assert!(result.success);
    let block1 = executor.document.get_block(&block1_id).unwrap();
    assert_eq!(block1.text_content(), "hello 👍🌍 world");
    assert_eq!(cursor_byte_offset(&executor), 10);
    assert!(executor.document.get_block(&block2_id).is_none());
}

#[test]
fn test_delete_forward_merge_undo() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(parent_id));

    {
        let block1 = executor.document.get_block_mut(&block1_id).unwrap();
        block1.insert_text(0, "first");
    }
    {
        let block2 = executor.document.get_block_mut(&block2_id).unwrap();
        block2.insert_text(0, "second");
    }
    set_cursor(&mut executor, block1_id, 5);

    executor.execute(Command::DeleteForward);

    // Undo merge
    let result = executor.execute(Command::Undo);
    assert!(result.success);

    // Verify blocks restored
    let block1 = executor.document.get_block(&block1_id).unwrap();
    let block2 = executor.document.get_block(&block2_id).unwrap();
    assert_eq!(block1.text_content(), "first");
    assert_eq!(block2.text_content(), "second");

    // Cursor restored to end of first block
    assert_eq!(cursor_block_id(&executor), block1_id);
    assert_eq!(cursor_byte_offset(&executor), 5);

    // Parent restored with both children
    let parent = executor.document.get_block(&parent_id).unwrap();
    assert_eq!(parent.children.len(), 2);
}

#[test]
fn test_delete_forward_merge_wrap_mapping_stays_consistent() {
    // Regression: after merge, visual mapping should roundtrip at cursor with current wrap width
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.set_wrap_width(2);

    let parent_id = executor.document.create_block();
    let block1_id = executor.document.create_block();
    let block2_id = executor.document.create_block();

    executor.document.set_parent(&block1_id, Some(parent_id));
    executor.document.set_parent(&block2_id, Some(parent_id));

    {
        let block1 = executor.document.get_block_mut(&block1_id).unwrap();
        block1.insert_text(0, "abc");
    }
    {
        let block2 = executor.document.get_block_mut(&block2_id).unwrap();
        block2.insert_text(0, "def");
    }

    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor {
            block_id: block1_id,
            byte_offset: 10,
            preferred_visual_x: None,
        },
        char_selection: None,
    };

    let result = executor.execute(Command::DeleteForward);
    assert!(result.success);

    let wrapped = executor.wrap_block_for(block1_id).unwrap();
    let (line, x) = wrapped
        .byte_offset_to_visual_pos(cursor_byte_offset(&executor))
        .unwrap();
    let roundtrip = wrapped.visual_pos_to_byte_offset(line, x).unwrap();

    assert_eq!(roundtrip, cursor_byte_offset(&executor));
    assert_eq!(wrapped.text, "abcdef");
    // With width=2 we expect 3 rows: "ab","cd","ef"
    assert_eq!(wrapped.rows.len(), 3);
}
