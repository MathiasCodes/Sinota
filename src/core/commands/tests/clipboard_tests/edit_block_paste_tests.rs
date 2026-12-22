use super::*;

fn setup(
    text: &str,
    offset: usize,
    clip: &str,
) -> (CommandExecutor, crate::core::document::BlockId) {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str(text);
    set_cursor(&mut executor, block_id, offset);
    let state = Rc::new(RefCell::new(ClipboardState {
        text: Some(clip.to_string()),
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));
    (executor, block_id)
}

fn root_texts(executor: &CommandExecutor) -> Vec<String> {
    let page = executor
        .document
        .get_page(&crate::core::document::PageKey::from_name("default"))
        .unwrap();
    page.root_blocks
        .iter()
        .map(|id| {
            executor
                .document
                .get_block(id)
                .unwrap()
                .text_content()
                .to_string()
        })
        .collect()
}

#[test]
fn edit_paste_blocks_inserts_after_edited_block_from_middle() {
    let (mut executor, block_id) = setup("hello world", 5, "- a\n- b\r\n");
    assert!(executor.execute(Command::PasteFromClipboard).success);
    assert_eq!(root_texts(&executor), ["hello world", "a", "b"]);
    assert!(matches!(executor.editor_mode(), EditorMode::Edit { .. }));
    let mode = executor.editor_mode();
    let cursor = mode.cursor().unwrap();
    assert_ne!(cursor.block_id, block_id);
    assert_eq!(cursor.byte_offset, 1);
    assert_eq!(executor.undo_stack_len(), 1);

    assert!(executor.execute(Command::Undo).success);
    assert_eq!(root_texts(&executor), ["hello world"]);
    let mode = executor.editor_mode();
    let cursor = mode.cursor().unwrap();
    assert_eq!((cursor.block_id, cursor.byte_offset), (block_id, 5));

    assert!(executor.execute(Command::Redo).success);
    assert_eq!(root_texts(&executor), ["hello world", "a", "b"]);
    clear_test_backend();
}

#[test]
fn edit_paste_of_a_numbered_owner_places_the_cursor_before_its_line() {
    let (mut executor, _) = setup("davor", 5, "- Einkauf\n  list:: numbered");
    assert!(executor.execute(Command::PasteFromClipboard).success);
    assert!(
        executor
            .execute(Command::InsertText { text: "!".into() })
            .success
    );
    assert_eq!(
        root_texts(&executor),
        ["davor", "Einkauf!\nlist:: numbered"]
    );
    clear_test_backend();
}

#[test]
fn edit_paste_blocks_replaces_empty_childless_block() {
    let (mut executor, original) = setup("", 0, "- a\n- b");
    assert!(executor.execute(Command::PasteFromClipboard).success);
    assert_eq!(root_texts(&executor), ["a", "b"]);
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(root_texts(&executor), [""]);
    let mode = executor.editor_mode();
    let cursor = mode.cursor().unwrap();
    assert!(matches!(mode, EditorMode::Edit { .. }));
    assert_eq!((cursor.block_id, cursor.byte_offset), (original, 0));
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(root_texts(&executor), ["a", "b"]);
    let mode = executor.editor_mode();
    assert!(matches!(mode, EditorMode::Edit { .. }));
    let last = executor
        .document
        .get_block(&mode.cursor().unwrap().block_id)
        .unwrap();
    assert_eq!(last.text_content(), "b");
    clear_test_backend();
}

#[test]
fn edit_paste_blocks_keeps_nested_children_and_cursor_in_last_descendant() {
    let (mut executor, _) = setup("x", 1, "- a\n- b\n  - child");
    assert!(executor.execute(Command::PasteFromClipboard).success);
    assert_eq!(root_texts(&executor), ["x", "a", "b"]);
    let page = executor
        .document
        .get_page(&crate::core::document::PageKey::from_name("default"))
        .unwrap();
    let b_id = page.root_blocks[2];
    let b = executor.document.get_block(&b_id).unwrap();
    assert_eq!(b.children.len(), 1);
    let child_id = b.children[0];
    assert_eq!(
        executor
            .document
            .get_block(&child_id)
            .unwrap()
            .text_content(),
        "child"
    );
    assert_eq!(
        executor.document.get_block(&child_id).unwrap().parent,
        Some(b_id)
    );
    let cursor = executor.editor_mode().cursor().unwrap().clone();
    assert_eq!((cursor.block_id, cursor.byte_offset), (child_id, 5));

    assert!(executor.execute(Command::Undo).success);
    assert_eq!(root_texts(&executor), ["x"]);
    assert!(executor.document.get_block(&child_id).is_none());
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(root_texts(&executor), ["x", "a", "b"]);
    let b = executor.document.get_block(&b_id).unwrap();
    assert_eq!(b.children, vec![child_id]);
    assert_eq!(
        executor.document.get_block(&child_id).unwrap().parent,
        Some(b_id)
    );
    clear_test_backend();
}

#[test]
fn edit_paste_blocks_as_siblings_of_a_child_block() {
    let (mut executor, parent) = setup("parent", 0, "- a\n- b");
    let child = executor.document.create_block_with_text("child");
    executor.document.set_parent(&child, Some(parent));
    set_cursor(&mut executor, child, 2);
    assert!(executor.execute(Command::PasteFromClipboard).success);
    let children = executor
        .document
        .get_block(&parent)
        .unwrap()
        .children
        .clone();
    let texts: Vec<String> = children
        .iter()
        .map(|id| {
            executor
                .document
                .get_block(id)
                .unwrap()
                .text_content()
                .to_string()
        })
        .collect();
    assert_eq!(texts, ["child", "a", "b"]);
    for id in &children {
        assert_eq!(
            executor.document.get_block(id).unwrap().parent,
            Some(parent)
        );
    }
    assert_eq!(root_texts(&executor), ["parent"]);
    clear_test_backend();
}

#[test]
fn edit_paste_inside_fenced_snippet_stays_raw() {
    let text = "```\ncode\n```";
    for offset in [1, 5, text.len()] {
        let (mut executor, block_id) = setup(text, offset, "- a\n- b");
        assert!(executor.execute(Command::PasteFromClipboard).success);
        assert_eq!(root_texts(&executor).len(), 1);
        let pasted = executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content();
        assert!(pasted.contains("- a\n- b"), "offset {offset}: {pasted}");
        clear_test_backend();
    }
}

#[test]
fn edit_paste_with_character_selection_stays_raw() {
    let (mut executor, block_id) = setup("hello world", 5, "- a\n- b");
    if let EditorMode::Edit { char_selection, .. } = &mut executor.editor_mode {
        *char_selection = Some(CharSelection { anchor_offset: 0 });
    }
    assert!(executor.execute(Command::PasteFromClipboard).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "- a\n- b world"
    );
    clear_test_backend();
}

#[test]
fn edit_paste_non_column_zero_dash_and_plain_text_stay_raw() {
    for clip in ["  - a\n- b", "plain\ntext", "x - a"] {
        let (mut executor, block_id) = setup("", 0, clip);
        assert!(executor.execute(Command::PasteFromClipboard).success);
        assert_eq!(root_texts(&executor).len(), 1);
        assert_eq!(
            executor
                .document
                .get_block(&block_id)
                .unwrap()
                .text_content(),
            clip
        );
        clear_test_backend();
    }
}
