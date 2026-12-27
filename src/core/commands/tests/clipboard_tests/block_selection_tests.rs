use super::*;

#[test]
fn copy_block_selection_serializes_subtree_to_markdown() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let parent = document.create_block_with_text("Parent");
    let child = document.create_block_with_text("Child");
    document.add_root_block_to_page(&page_key, parent);
    document.set_parent(&child, Some(parent));

    let cursor = Cursor::new(parent, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(parent));

    let state = Rc::new(RefCell::new(ClipboardState::default()));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::CopyBlockSelection);
    assert!(result.success);
    assert_eq!(
        state.borrow().text.as_deref(),
        Some("- Parent\n    - Child")
    );
    assert!(executor.document.get_block(&parent).is_some());
    assert!(executor.document.get_block(&child).is_some());

    clear_test_backend();
}

#[test]
fn task_overview_clipboard_markdown_roundtrip_preserves_properties_without_virtual_page() {
    let mut document = Document::new();
    let source_page = PageKey::from_name("Tasks source");
    let archive_page = PageKey::from_name("Archive");
    document.get_or_create_page("Tasks source".to_string());
    document.get_or_create_page("Archive".to_string());
    let task =
        document.create_block_with_text("TODO linked task\ndue:: [[2026-10-27]]\npriority:: high");
    let archive_anchor = document.create_block_with_text("Archive anchor");
    assert!(document.add_root_block_to_page(&source_page, task));
    assert!(document.add_root_block_to_page(&archive_page, archive_anchor));
    let cursor = Cursor::new(task, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    assert!(executor.execute(Command::OpenTasksOverview).success);
    assert_eq!(executor.selected_block(), Some(task));
    let virtual_page = PageKey::from_name(&crate::core::config::TasksConfig::default().page_title);
    assert!(executor.document.get_page(&virtual_page).is_none());

    let state = Rc::new(RefCell::new(ClipboardState::default()));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));
    assert!(executor.execute(Command::CopyBlockSelection).success);
    let markdown = state.borrow().text.clone().expect("copied Markdown");
    assert_eq!(
        markdown,
        "- TODO linked task\n  due:: [[2026-10-27]]\n  priority:: high"
    );

    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "Archive".to_string(),
            })
            .success
    );
    set_selected_block(&mut executor, Some(archive_anchor));
    assert!(executor.execute(Command::PasteBlocksFromClipboard).success);
    let pasted = executor
        .document
        .get_page(&archive_page)
        .unwrap()
        .root_blocks
        .iter()
        .copied()
        .find(|id| *id != archive_anchor)
        .expect("pasted task block");
    assert_eq!(
        executor
            .document
            .get_block(&pasted)
            .unwrap()
            .text
            .to_string(),
        "TODO linked task\ndue:: [[2026-10-27]]\npriority:: high"
    );
    assert!(executor.document.get_page(&virtual_page).is_none());
    assert_eq!(
        executor.document.get_block(&task).unwrap().text.to_string(),
        "TODO linked task\ndue:: [[2026-10-27]]\npriority:: high"
    );
    clear_test_backend();
}

#[test]
fn copy_block_selection_multi_block_filters_nested_children() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    let child_b = document.create_block_with_text("child");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);
    document.set_parent(&child_b, Some(block_b));

    let cursor = Cursor::new(block_a, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(block_a),
        multi_block_selection: Some(MultiBlockSelection {
            anchor_block_id: block_a,
            selected_block_ids: vec![block_a, block_b, child_b],
        }),
        table_row_selection: None,
    };

    let state = Rc::new(RefCell::new(ClipboardState::default()));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::CopyBlockSelection);
    assert!(result.success);
    assert_eq!(
        state.borrow().text.as_deref(),
        Some("- A\n- B\n    - child")
    );

    clear_test_backend();
}

#[test]
fn copy_block_selection_uses_active_table_row_scope() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block_with_text(
        "| Name | Link |\n| --- | --- |\n| One | [[Page A]] |\n| Two | [[Page B]] |",
    );
    document.add_root_block_to_page(&page_key, block_id);

    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(block_id),
        multi_block_selection: None,
        table_row_selection: Some(TableRowSelection {
            table_start_offset: 0,
            anchor_row_index: 1,
            head_row_index: 1,
            source_page_key: None,
            source_block_id: None,
        }),
    };

    let state = Rc::new(RefCell::new(ClipboardState::default()));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::CopyBlockSelection);
    assert!(result.success);
    assert_eq!(state.borrow().text.as_deref(), Some("| Two | [[Page B]] |"));

    clear_test_backend();
}

#[test]
fn cut_block_selection_copies_then_deletes_subtree() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let parent = document.create_block_with_text("Parent");
    let child = document.create_block_with_text("Child");
    document.add_root_block_to_page(&page_key, parent);
    document.set_parent(&child, Some(parent));

    let cursor = Cursor::new(parent, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(parent));

    let state = Rc::new(RefCell::new(ClipboardState::default()));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::CutBlockSelection);
    assert!(result.success);
    assert_eq!(
        state.borrow().text.as_deref(),
        Some("- Parent\n    - Child")
    );
    assert!(executor.document.get_block(&parent).is_none());
    assert!(executor.document.get_block(&child).is_none());

    let last_transaction = executor
        .undo_stack
        .last()
        .expect("cut block selection should record transaction");
    assert!(matches!(
        last_transaction.command,
        Command::CutBlockSelection
    ));

    assert!(executor.execute(Command::Undo).success);
    assert!(executor.document.get_block(&parent).is_some());
    assert!(executor.document.get_block(&child).is_some());

    assert!(executor.execute(Command::Redo).success);
    assert!(executor.document.get_block(&parent).is_none());
    assert!(executor.document.get_block(&child).is_none());

    clear_test_backend();
}

#[test]
fn cut_block_selection_multi_block_records_identity_and_roundtrips_undo_redo() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());

    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    let child_b = document.create_block_with_text("B-child");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);
    document.set_parent(&child_b, Some(block_b));

    let cursor = Cursor::new(block_a, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(block_a),
        multi_block_selection: Some(MultiBlockSelection {
            anchor_block_id: block_a,
            selected_block_ids: vec![block_a, block_b],
        }),
        table_row_selection: None,
    };

    let state = Rc::new(RefCell::new(ClipboardState::default()));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    assert!(executor.execute(Command::CutBlockSelection).success);
    let last_transaction = executor
        .undo_stack
        .last()
        .expect("multi cut should record transaction");
    assert!(matches!(
        last_transaction.command,
        Command::CutBlockSelection
    ));
    assert!(executor.document.get_block(&block_a).is_none());
    assert!(executor.document.get_block(&block_b).is_none());
    assert!(executor.document.get_block(&child_b).is_none());

    assert!(executor.execute(Command::Undo).success);
    assert!(executor.document.get_block(&block_a).is_some());
    assert!(executor.document.get_block(&block_b).is_some());
    assert!(executor.document.get_block(&child_b).is_some());

    assert!(executor.execute(Command::Redo).success);
    assert!(executor.document.get_block(&block_a).is_none());
    assert!(executor.document.get_block(&block_b).is_none());
    assert!(executor.document.get_block(&child_b).is_none());

    clear_test_backend();
}

#[test]
fn paste_blocks_from_clipboard_can_be_undone() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());

    // Create initial structure: two root blocks
    let block_a = document.create_block_with_text("Block A");
    let block_b = document.create_block_with_text("Block B");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);

    let cursor = Cursor::new(block_a, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(block_a));

    // Set up clipboard with markdown blocks to paste
    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("- Pasted 1\n- Pasted 2\n    - Child".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    // Count blocks before paste
    let blocks_before = executor.document.blocks().count();

    // Paste blocks
    let result = executor.execute(Command::PasteBlocksFromClipboard);
    assert!(result.success);

    // Verify blocks were inserted (should have 3 new blocks: Pasted 1, Pasted 2, Child)
    let blocks_after = executor.document.blocks().count();
    assert_eq!(blocks_after, blocks_before + 3);

    // Find the pasted blocks by text content
    let pasted_1 = executor
        .document
        .blocks()
        .find(|b| b.text_content() == "Pasted 1")
        .map(|b| b.id);
    let pasted_2 = executor
        .document
        .blocks()
        .find(|b| b.text_content() == "Pasted 2")
        .map(|b| b.id);
    let child = executor
        .document
        .blocks()
        .find(|b| b.text_content() == "Child")
        .map(|b| b.id);

    assert!(pasted_1.is_some(), "Pasted 1 block should exist");
    assert!(pasted_2.is_some(), "Pasted 2 block should exist");
    assert!(child.is_some(), "Child block should exist");

    // Undo paste - should remove all pasted blocks
    let result = executor.execute(Command::Undo);
    assert!(result.success);

    // Verify blocks were removed
    let blocks_after_undo = executor.document.blocks().count();
    assert_eq!(blocks_after_undo, blocks_before);

    // Verify pasted blocks no longer exist
    assert!(
        executor.document.get_block(&pasted_1.unwrap()).is_none(),
        "Pasted 1 should be removed"
    );
    assert!(
        executor.document.get_block(&pasted_2.unwrap()).is_none(),
        "Pasted 2 should be removed"
    );
    assert!(
        executor.document.get_block(&child.unwrap()).is_none(),
        "Child should be removed"
    );

    // Verify original blocks still exist
    assert!(executor.document.get_block(&block_a).is_some());
    assert!(executor.document.get_block(&block_b).is_some());

    // Redo paste - should restore pasted blocks
    let result = executor.execute(Command::Redo);
    assert!(result.success);

    // Verify blocks were restored
    let blocks_after_redo = executor.document.blocks().count();
    assert_eq!(blocks_after_redo, blocks_before + 3);

    // Verify pasted blocks exist again (by text content)
    let has_pasted_1 = executor
        .document
        .blocks()
        .any(|b| b.text_content() == "Pasted 1");
    let has_pasted_2 = executor
        .document
        .blocks()
        .any(|b| b.text_content() == "Pasted 2");
    let has_child = executor
        .document
        .blocks()
        .any(|b| b.text_content() == "Child");

    assert!(has_pasted_1, "Pasted 1 should be restored");
    assert!(has_pasted_2, "Pasted 2 should be restored");
    assert!(has_child, "Child should be restored");

    // Test second undo/redo cycle
    let result = executor.execute(Command::Undo);
    assert!(result.success, "Second undo should succeed");
    let blocks_after_second_undo = executor.document.blocks().count();
    assert_eq!(
        blocks_after_second_undo, blocks_before,
        "Second undo should remove blocks again"
    );

    let result = executor.execute(Command::Redo);
    assert!(result.success, "Second redo should succeed");
    let blocks_after_second_redo = executor.document.blocks().count();
    assert_eq!(
        blocks_after_second_redo,
        blocks_before + 3,
        "Second redo should restore blocks again"
    );

    clear_test_backend();
}

#[test]
fn cut_block_selection_no_mutation_on_clipboard_failure() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let parent = document.create_block_with_text("Parent");
    document.add_root_block_to_page(&page_key, parent);

    let cursor = Cursor::new(parent, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(parent));

    let state = Rc::new(RefCell::new(ClipboardState {
        fail_set: true,
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::CutBlockSelection);
    assert!(result.success);
    assert!(executor.document.get_block(&parent).is_some());

    clear_test_backend();
}

#[test]
fn paste_blocks_from_clipboard_inserts_siblings_after_selection() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_a = document.create_block_with_text("A");
    let block_b = document.create_block_with_text("B");
    document.add_root_block_to_page(&page_key, block_a);
    document.add_root_block_to_page(&page_key, block_b);

    let cursor = Cursor::new(block_a, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(block_a));

    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("- X\n    - Y\n- Z".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::PasteBlocksFromClipboard);
    assert!(result.success);

    let page = executor.document.get_page(&page_key).expect("page exists");
    assert_eq!(page.root_blocks.len(), 4);
    assert_eq!(page.root_blocks[0], block_a);
    assert_eq!(page.root_blocks[3], block_b);

    let inserted_root = page.root_blocks[1];
    let inserted_sibling = page.root_blocks[2];
    assert_eq!(
        executor
            .document
            .get_block(&inserted_root)
            .unwrap()
            .text_content(),
        "X"
    );
    assert_eq!(
        executor
            .document
            .get_block(&inserted_sibling)
            .unwrap()
            .text_content(),
        "Z"
    );
    let inserted_root_block = executor.document.get_block(&inserted_root).unwrap();
    assert_eq!(inserted_root_block.children.len(), 1);
    let inserted_child = inserted_root_block.children[0];
    assert_eq!(
        executor
            .document
            .get_block(&inserted_child)
            .unwrap()
            .text_content(),
        "Y"
    );

    clear_test_backend();
}

#[test]
fn paste_blocks_from_clipboard_inserts_plain_text_as_child() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let parent = document.create_block_with_text("Parent");
    document.add_root_block_to_page(&page_key, parent);

    let cursor = Cursor::new(parent, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(parent));

    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("Plain text\nSecond line".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::PasteBlocksFromClipboard);
    assert!(result.success);

    let parent_block = executor.document.get_block(&parent).unwrap();
    assert_eq!(parent_block.children.len(), 1);
    let child_id = parent_block.children[0];
    assert_eq!(
        executor
            .document
            .get_block(&child_id)
            .unwrap()
            .text_content(),
        "Plain text\nSecond line"
    );

    clear_test_backend();
}

#[test]
fn paste_blocks_replaces_single_empty_block_in_select_mode() {
    // Pasting block-formatted text into a single empty selected block should
    // replace that block instead of inserting after it.
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let before_block = document.create_block_with_text("Before");
    let empty_block = document.create_block_with_text("");
    let after_block = document.create_block_with_text("After");
    document.add_root_block_to_page(&page_key, before_block);
    document.add_root_block_to_page(&page_key, empty_block);
    document.add_root_block_to_page(&page_key, after_block);

    let cursor = Cursor::new(empty_block, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(empty_block));

    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("- X\n    - Y\n- Z".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::PasteBlocksFromClipboard);
    assert!(result.success);

    // The empty block must be gone
    assert!(executor.document.get_block(&empty_block).is_none());

    let page = executor.document.get_page(&page_key).expect("page exists");
    // Order: Before, X, Z, After
    assert_eq!(page.root_blocks.len(), 4);
    assert_eq!(page.root_blocks[0], before_block);
    assert_eq!(page.root_blocks[3], after_block);

    let x_id = page.root_blocks[1];
    let z_id = page.root_blocks[2];
    assert_eq!(
        executor.document.get_block(&x_id).unwrap().text_content(),
        "X"
    );
    assert_eq!(
        executor.document.get_block(&z_id).unwrap().text_content(),
        "Z"
    );

    // X must have Y as child
    let x_block = executor.document.get_block(&x_id).unwrap();
    assert_eq!(x_block.children.len(), 1);
    let y_id = x_block.children[0];
    assert_eq!(
        executor.document.get_block(&y_id).unwrap().text_content(),
        "Y"
    );

    // Selection should move to first inserted root (X)
    assert_eq!(executor.editor_mode.selected_block(), Some(x_id));

    clear_test_backend();
}

#[test]
fn paste_plain_text_replaces_single_empty_block_in_select_mode() {
    // Pasting plain text into a single empty selected block should replace
    // that block (become a sibling at the same position) not become a child.
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let before_block = document.create_block_with_text("Before");
    let empty_block = document.create_block_with_text("");
    let after_block = document.create_block_with_text("After");
    document.add_root_block_to_page(&page_key, before_block);
    document.add_root_block_to_page(&page_key, empty_block);
    document.add_root_block_to_page(&page_key, after_block);

    let cursor = Cursor::new(empty_block, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(empty_block));

    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("Hello world".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::PasteBlocksFromClipboard);
    assert!(result.success);

    assert!(executor.document.get_block(&empty_block).is_none());

    let page = executor.document.get_page(&page_key).expect("page exists");
    // Order: Before, Hello world, After
    assert_eq!(page.root_blocks.len(), 3);
    assert_eq!(page.root_blocks[0], before_block);
    assert_eq!(page.root_blocks[2], after_block);

    let new_id = page.root_blocks[1];
    assert_eq!(
        executor.document.get_block(&new_id).unwrap().text_content(),
        "Hello world"
    );
    assert_eq!(
        executor.document.get_block(&new_id).unwrap().children.len(),
        0
    );
    assert_eq!(executor.editor_mode.selected_block(), Some(new_id));

    clear_test_backend();
}

#[test]
fn paste_blocks_does_not_replace_non_empty_selected_block() {
    // A selected block with text must NOT be replaced — pasted blocks go after it.
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let non_empty = document.create_block_with_text("Existing");
    document.add_root_block_to_page(&page_key, non_empty);

    let cursor = Cursor::new(non_empty, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(non_empty));

    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("- Pasted".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::PasteBlocksFromClipboard);
    assert!(result.success);

    // Original block must still exist
    assert!(executor.document.get_block(&non_empty).is_some());

    let page = executor.document.get_page(&page_key).expect("page exists");
    assert_eq!(page.root_blocks.len(), 2);
    assert_eq!(page.root_blocks[0], non_empty);

    clear_test_backend();
}

#[test]
fn paste_blocks_does_not_replace_empty_block_with_children() {
    // An empty block that has children must NOT be replaced.
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let empty_parent = document.create_block_with_text("");
    let child = document.create_block_with_text("Child");
    document.add_root_block_to_page(&page_key, empty_parent);
    document.set_parent(&child, Some(empty_parent));

    let cursor = Cursor::new(empty_parent, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(empty_parent));

    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("- Pasted".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    let result = executor.execute(Command::PasteBlocksFromClipboard);
    assert!(result.success);

    // Empty parent and its child must still exist
    assert!(executor.document.get_block(&empty_parent).is_some());
    assert!(executor.document.get_block(&child).is_some());

    clear_test_backend();
}

#[test]
fn cut_block_selection_last_root_undo_redo_restores_text_and_placeholder_side_effects() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());

    let original_block = document.create_block_with_text("Original text");
    document.add_root_block_to_page(&page_key, original_block);

    let cursor = Cursor::new(original_block, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(original_block));

    let state = Rc::new(RefCell::new(ClipboardState::default()));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    assert!(executor.execute(Command::CutBlockSelection).success);
    let page_after_cut = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page_after_cut.root_blocks.len(), 1);
    let placeholder_after_cut = page_after_cut.root_blocks[0];
    assert_ne!(placeholder_after_cut, original_block);
    assert!(executor.document.get_block(&original_block).is_none());

    assert!(executor.execute(Command::Undo).success);
    let page_after_undo = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page_after_undo.root_blocks, vec![original_block]);
    let restored = executor.document.get_block(&original_block).unwrap();
    assert_eq!(restored.text_content(), "Original text");
    assert!(
        executor
            .document
            .get_block(&placeholder_after_cut)
            .is_none()
    );

    assert!(executor.execute(Command::Redo).success);
    let page_after_redo = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page_after_redo.root_blocks.len(), 1);
    let placeholder_after_redo = page_after_redo.root_blocks[0];
    assert_ne!(placeholder_after_redo, original_block);
    assert!(executor.document.get_block(&original_block).is_none());
    let placeholder_block = executor
        .document
        .get_block(&placeholder_after_redo)
        .unwrap();
    assert_eq!(placeholder_block.parent, None);
    assert_eq!(placeholder_block.text_content(), "");

    clear_test_backend();
}

#[test]
fn paste_blocks_over_multi_selection_with_nested_children_undo_redo_restores_exact_subtrees() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());

    let before = document.create_block_with_text("Before");
    let selected_a = document.create_block_with_text("Selected A");
    let selected_a_child = document.create_block_with_text("Selected A Child");
    let selected_b = document.create_block_with_text("Selected B");
    let selected_b_child = document.create_block_with_text("Selected B Child");
    let selected_b_grandchild = document.create_block_with_text("Selected B Grandchild");
    let after = document.create_block_with_text("After");

    document.add_root_block_to_page(&page_key, before);
    document.add_root_block_to_page(&page_key, selected_a);
    document.add_root_block_to_page(&page_key, selected_b);
    document.add_root_block_to_page(&page_key, after);
    document.set_parent(&selected_a_child, Some(selected_a));
    document.set_parent(&selected_b_child, Some(selected_b));
    document.set_parent(&selected_b_grandchild, Some(selected_b_child));

    let cursor = Cursor::new(selected_a, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(selected_a),
        multi_block_selection: Some(MultiBlockSelection {
            anchor_block_id: selected_a,
            selected_block_ids: vec![selected_a, selected_b],
        }),
        table_row_selection: None,
    };

    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("- Paste 1\n    - Paste 1 Child\n- Paste 2".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));

    assert!(executor.execute(Command::PasteBlocksFromClipboard).success);

    let page_after_paste = executor.document.get_page(&page_key).expect("page exists");
    assert_eq!(page_after_paste.root_blocks.len(), 4);
    assert_eq!(page_after_paste.root_blocks[0], before);
    assert_eq!(page_after_paste.root_blocks[3], after);

    let paste_1 = page_after_paste.root_blocks[1];
    let paste_2 = page_after_paste.root_blocks[2];
    assert_eq!(
        executor
            .document
            .get_block(&paste_1)
            .unwrap()
            .text_content(),
        "Paste 1"
    );
    assert_eq!(
        executor
            .document
            .get_block(&paste_2)
            .unwrap()
            .text_content(),
        "Paste 2"
    );
    assert!(executor.document.get_block(&selected_a).is_none());
    assert!(executor.document.get_block(&selected_a_child).is_none());
    assert!(executor.document.get_block(&selected_b).is_none());
    assert!(executor.document.get_block(&selected_b_child).is_none());
    assert!(
        executor
            .document
            .get_block(&selected_b_grandchild)
            .is_none()
    );
    assert_eq!(executor.editor_mode.selected_block(), Some(paste_1));

    assert!(executor.execute(Command::Undo).success);

    let page_after_undo = executor.document.get_page(&page_key).expect("page exists");
    assert_eq!(
        page_after_undo.root_blocks,
        vec![before, selected_a, selected_b, after]
    );
    assert!(executor.document.get_block(&selected_a).is_some());
    assert!(executor.document.get_block(&selected_a_child).is_some());
    assert!(executor.document.get_block(&selected_b).is_some());
    assert!(executor.document.get_block(&selected_b_child).is_some());
    assert!(
        executor
            .document
            .get_block(&selected_b_grandchild)
            .is_some()
    );
    assert!(executor.document.get_block(&paste_1).is_none());
    assert!(executor.document.get_block(&paste_2).is_none());
    assert_eq!(executor.editor_mode.selected_block(), Some(selected_a));

    assert!(executor.execute(Command::Redo).success);

    let page_after_redo = executor.document.get_page(&page_key).expect("page exists");
    assert_eq!(page_after_redo.root_blocks[0], before);
    assert_eq!(page_after_redo.root_blocks[3], after);
    let redo_paste_1 = page_after_redo.root_blocks[1];
    let redo_paste_2 = page_after_redo.root_blocks[2];
    assert_eq!(
        executor
            .document
            .get_block(&redo_paste_1)
            .unwrap()
            .text_content(),
        "Paste 1"
    );
    assert_eq!(
        executor
            .document
            .get_block(&redo_paste_2)
            .unwrap()
            .text_content(),
        "Paste 2"
    );
    let redo_paste_1_block = executor.document.get_block(&redo_paste_1).unwrap();
    assert_eq!(redo_paste_1_block.children.len(), 1);
    let redo_paste_1_child = redo_paste_1_block.children[0];
    assert_eq!(
        executor
            .document
            .get_block(&redo_paste_1_child)
            .unwrap()
            .text_content(),
        "Paste 1 Child"
    );
    assert!(executor.document.get_block(&selected_a).is_none());
    assert!(executor.document.get_block(&selected_a_child).is_none());
    assert!(executor.document.get_block(&selected_b).is_none());
    assert!(executor.document.get_block(&selected_b_child).is_none());
    assert!(
        executor
            .document
            .get_block(&selected_b_grandchild)
            .is_none()
    );
    assert_eq!(executor.editor_mode.selected_block(), Some(paste_1));

    clear_test_backend();
}

#[test]
fn paste_blocks_into_template_subtree_stays_excluded_across_undo_redo() {
    let mut document = Document::new();
    let page = PageKey::from_name("source");
    let target = PageKey::from_name("alice");
    document.get_or_create_page("source".to_string());
    document.get_or_create_page("alice".to_string());
    let template = document.create_block_with_text("template:: Weekly");
    let anchor = document.create_block_with_text("Anchor");
    document.add_root_block_to_page(&page, template);
    document.set_parent(&anchor, Some(template));
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    link_index.borrow_mut().rebuild_from_document(&document);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(anchor, 0),
        Rc::clone(&link_index),
        1000,
    );
    set_selected_block(&mut executor, Some(anchor));
    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some("- [[Alice]] #Meeting".to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    assert!(executor.execute(Command::PasteBlocksFromClipboard).success);
    assert!(link_index.borrow().get_page_backlinks(&target).is_empty());
    assert!(link_index.borrow().blocks_by_tag("meeting").is_empty());
    let pasted = executor
        .document
        .blocks()
        .find(|block| block.text_content().contains("Alice"))
        .expect("pasted block exists")
        .id;
    assert_eq!(
        executor.document.get_block(&pasted).unwrap().parent,
        Some(template)
    );

    assert!(executor.execute(Command::Undo).success);
    assert!(executor.document.get_block(&pasted).is_none());
    assert!(link_index.borrow().get_page_backlinks(&target).is_empty());
    assert!(executor.execute(Command::Redo).success);
    assert!(link_index.borrow().get_page_backlinks(&target).is_empty());
    assert!(link_index.borrow().blocks_by_tag("meeting").is_empty());
    clear_test_backend();
}

#[test]
fn cut_from_template_then_paste_outside_updates_index_and_undo_redo() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("source");
    let target = PageKey::from_name("alice");
    document.get_or_create_page("source".to_string());
    document.get_or_create_page("alice".to_string());
    let template = document.create_block_with_text("template:: Weekly");
    let template_child = document.create_block_with_text("[[Alice]] #Meeting");
    let normal = document.create_block_with_text("Normal");
    document.add_root_block_to_page(&page_key, template);
    document.set_parent(&template_child, Some(template));
    document.add_root_block_to_page(&page_key, normal);

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    link_index.borrow_mut().rebuild_from_document(&document);
    assert!(link_index.borrow().get_page_backlinks(&target).is_empty());
    assert!(link_index.borrow().blocks_by_tag("meeting").is_empty());
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(template_child, 0),
        Rc::clone(&link_index),
        1000,
    );
    set_selected_block(&mut executor, Some(template_child));
    let state = Rc::new(RefCell::new(ClipboardState::default()));
    set_test_backend(Box::new(TestClipboard {
        state: state.clone(),
    }));

    assert!(executor.execute(Command::CutBlockSelection).success);
    assert!(link_index.borrow().get_page_backlinks(&target).is_empty());
    assert!(executor.execute(Command::Undo).success);
    assert!(link_index.borrow().get_page_backlinks(&target).is_empty());
    assert!(executor.execute(Command::Redo).success);
    assert!(executor.document.get_block(&template_child).is_none());

    set_selected_block(&mut executor, Some(normal));
    assert!(executor.execute(Command::PasteBlocksFromClipboard).success);
    assert_eq!(link_index.borrow().get_page_backlinks(&target).len(), 1);
    assert_eq!(link_index.borrow().blocks_by_tag("meeting").len(), 1);
    assert!(executor.execute(Command::Undo).success);
    assert!(link_index.borrow().get_page_backlinks(&target).is_empty());
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(link_index.borrow().get_page_backlinks(&target).len(), 1);

    clear_test_backend();
}

#[test]
fn copy_and_cut_close_open_fences_so_pasting_keeps_the_blocks() {
    const OPEN: &str = "```rust\nlet x = 1;";
    const CLOSED: &str = "```rust\nlet x = 1;\n```";
    // Outline of depth and text, and the positions of the selected blocks
    type Case = (&'static [(usize, &'static str)], &'static [usize]);
    let cases: [Case; 4] = [
        (&[(0, OPEN), (1, "Child")], &[0]),
        (&[(0, "Parent"), (1, OPEN), (1, "Sibling")], &[0]),
        (
            &[(0, OPEN), (0, "Plain"), (0, OPEN), (1, "Child")],
            &[0, 1, 2],
        ),
        (&[(0, CLOSED), (1, "Child")], &[0]),
    ];

    for command in [Command::CopyBlockSelection, Command::CutBlockSelection] {
        for (outline, selected) in cases {
            let mut document = Document::new();
            let page_key = PageKey::from_name("test");
            document.get_or_create_page("test".to_string());
            let mut path = Vec::new();
            let mut ids = Vec::new();
            for (depth, text) in outline {
                let id = document.create_block_with_text(text);
                path.truncate(*depth);
                match path.last() {
                    Some(&parent) => {
                        document.set_parent(&id, Some(parent));
                    }
                    None => {
                        document.add_root_block_to_page(&page_key, id);
                    }
                }
                path.push(id);
                ids.push(id);
            }
            let anchor = document.create_block_with_text("Anchor");
            document.add_root_block_to_page(&page_key, anchor);

            let mut executor = CommandExecutor::with_document_and_cursor(
                document,
                Cursor::new(anchor, 0),
                Rc::new(RefCell::new(LinkIndex::new())),
                1000,
            );
            let selected_block_ids: Vec<_> = selected.iter().map(|&i| ids[i]).collect();
            executor.editor_mode = EditorMode::Select {
                selected_block: Some(selected_block_ids[0]),
                multi_block_selection: (selected_block_ids.len() > 1).then(|| {
                    MultiBlockSelection {
                        anchor_block_id: selected_block_ids[0],
                        selected_block_ids: selected_block_ids.clone(),
                    }
                }),
                table_row_selection: None,
            };
            let state = Rc::new(RefCell::new(ClipboardState::default()));
            set_test_backend(Box::new(TestClipboard {
                state: state.clone(),
            }));

            assert!(executor.execute(command.clone()).success);
            set_selected_block(&mut executor, Some(anchor));
            assert!(executor.execute(Command::PasteBlocksFromClipboard).success);

            let page = executor.document.get_page(&page_key).unwrap();
            let after_anchor = page.root_blocks.iter().position(|&id| id == anchor);
            let mut pending: Vec<_> = page.root_blocks[after_anchor.unwrap() + 1..]
                .iter()
                .rev()
                .map(|&id| (id, 0))
                .collect();
            let mut pasted = Vec::new();
            while let Some((id, depth)) = pending.pop() {
                let block = executor.document.get_block(&id).unwrap();
                pasted.push((depth, block.text_content()));
                pending.extend(block.children.iter().rev().map(|&child| (child, depth + 1)));
            }
            // The closing line becomes part of the text, as after loading a page
            let expected: Vec<_> = outline
                .iter()
                .map(|&(depth, text)| {
                    let text = if text == OPEN { CLOSED } else { text };
                    (depth, text.to_string())
                })
                .collect();
            assert_eq!(pasted, expected, "{command:?} {outline:?}");

            clear_test_backend();
        }
    }
}
