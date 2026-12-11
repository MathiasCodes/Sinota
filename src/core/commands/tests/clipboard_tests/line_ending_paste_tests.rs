//! Line-ending normalisation of pasted text
//! (spec/70-clipboard-integration.md §5.3, spec/95-persistence.md §9.1.1).

use super::*;
use crate::core::document::{Document, LineEnding, PageKey};

fn install_clipboard(text: Option<&str>, html: Option<&str>, fail_get: bool) {
    let state = Rc::new(RefCell::new(ClipboardState {
        text: text.map(str::to_string),
        html: html.map(str::to_string),
        fail_get,
        ..Default::default()
    }));
    set_test_backend(Box::new(TestClipboard { state }));
}

fn edit_executor(
    initial: &str,
    cursor: usize,
) -> (CommandExecutor, crate::core::document::BlockId) {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str(initial);
    set_cursor(&mut executor, block_id, cursor);
    (executor, block_id)
}

fn select_executor() -> (CommandExecutor, crate::core::document::BlockId) {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let anchor = document.create_block_with_text("Anchor");
    document.add_root_block_to_page(&page_key, anchor);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(anchor, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    set_selected_block(&mut executor, Some(anchor));
    (executor, anchor)
}

fn block_text(executor: &CommandExecutor, block_id: crate::core::document::BlockId) -> String {
    executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content()
}

fn assert_no_carriage_return(executor: &CommandExecutor) {
    for block in executor.document.blocks() {
        assert!(
            !block.text_content().contains('\r'),
            "block text contains \\r: {:?}",
            block.text_content()
        );
    }
}

#[test]
fn edit_mode_paste_normalises_crlf_and_lone_cr() {
    for clipboard in ["one\r\ntwo\rthree", "one\ntwo\nthree"] {
        let (mut executor, block_id) = edit_executor("ab", 1);
        install_clipboard(Some(clipboard), None, false);

        assert!(executor.execute(Command::PasteFromClipboard).success);

        assert_eq!(block_text(&executor, block_id), "aone\ntwo\nthreeb");
        assert_eq!(cursor_byte_offset(&executor), 1 + "one\ntwo\nthree".len());
        assert_eq!(executor.undo_stack_len(), 1);
        clear_test_backend();
    }
}

#[test]
fn edit_mode_paste_over_selection_normalises_line_endings() {
    let (mut executor, block_id) = edit_executor("hello world", 11);
    if let EditorMode::Edit { char_selection, .. } = &mut executor.editor_mode {
        *char_selection = Some(CharSelection { anchor_offset: 6 });
    }
    install_clipboard(Some("x\r\ny\rz"), None, false);

    assert!(executor.execute(Command::PasteFromClipboard).success);

    assert_eq!(block_text(&executor, block_id), "hello x\ny\nz");
    assert_eq!(executor.undo_stack_len(), 1);
    clear_test_backend();
}

#[test]
fn edit_mode_paste_normalises_markdown_converted_from_html_links() {
    let (mut executor, block_id) = edit_executor("", 0);
    install_clipboard(
        Some("Item\r\nnext"),
        Some("<a href=\"http://x/1\">Item</a>\r\nnext\rline"),
        false,
    );

    assert!(executor.execute(Command::PasteFromClipboard).success);

    assert_eq!(
        block_text(&executor, block_id),
        "[Item](http://x/1)\nnext\nline"
    );
    clear_test_backend();
}

#[test]
fn edit_mode_paste_normalises_markdown_converted_from_html_table() {
    let (mut executor, block_id) = edit_executor("", 0);
    install_clipboard(
        Some("A\tB\r\n1\t2"),
        Some(
            "<table>\r\n<tr><td>A</td><td>B</td></tr>\r\n<tr><td>1\r\n</td><td>2\r</td></tr>\r\n</table>",
        ),
        false,
    );

    assert!(executor.execute(Command::PasteFromClipboard).success);

    assert_eq!(
        block_text(&executor, block_id),
        "| A | B |\n| --- | --- |\n| 1 | 2 |"
    );
    assert_no_carriage_return(&executor);
    clear_test_backend();
}

#[test]
fn edit_mode_paste_converts_crlf_tsv_like_lf_tsv() {
    let mut results = Vec::new();
    for clipboard in ["Name\tStatus\r\nAda\tDone", "Name\tStatus\nAda\tDone"] {
        let (mut executor, block_id) = edit_executor("", 0);
        install_clipboard(Some(clipboard), None, false);
        assert!(executor.execute(Command::PasteFromClipboard).success);
        results.push(block_text(&executor, block_id));
        clear_test_backend();
    }
    assert_eq!(results[0], results[1]);
    assert!(!results[0].contains('\r'));
}

#[test]
fn edit_mode_paste_event_payload_fallback_normalises_line_endings() {
    let (mut executor, block_id) = edit_executor("", 0);
    executor.set_pending_terminal_paste_payload(Some("p1\r\np2\rp3".to_string()));
    install_clipboard(None, None, true);

    assert!(executor.execute(Command::PasteFromClipboard).success);

    assert_eq!(block_text(&executor, block_id), "p1\np2\np3");
    assert_eq!(executor.undo_stack_len(), 1);
    clear_test_backend();
}

#[test]
fn select_mode_plain_text_paste_normalises_line_endings_in_child_block() {
    let (mut executor, anchor) = select_executor();
    install_clipboard(Some("first\r\nsecond\rthird"), None, false);

    assert!(executor.execute(Command::PasteBlocksFromClipboard).success);

    let children = executor
        .document
        .get_block(&anchor)
        .unwrap()
        .children
        .clone();
    assert_eq!(children.len(), 1);
    assert_eq!(block_text(&executor, children[0]), "first\nsecond\nthird");
    assert_eq!(executor.undo_stack_len(), 1);
    clear_test_backend();
}

#[test]
fn select_mode_block_paste_detects_crlf_and_lone_cr_like_lf() {
    let mut shapes = Vec::new();
    for clipboard in [
        "\r\n- Pasted 1\r\n  more\r\n- Pasted 2\r\n    - Child\r\n",
        "\r- Pasted 1\r  more\r- Pasted 2\r    - Child\r",
        "\n- Pasted 1\n  more\n- Pasted 2\n    - Child\n",
    ] {
        let (mut executor, anchor) = select_executor();
        install_clipboard(Some(clipboard), None, false);

        assert!(executor.execute(Command::PasteBlocksFromClipboard).success);

        assert_no_carriage_return(&executor);
        assert!(
            executor
                .document
                .get_block(&anchor)
                .unwrap()
                .children
                .is_empty(),
            "blocks must be inserted as siblings, not as a child"
        );
        let mut texts: Vec<String> = executor
            .document
            .blocks()
            .map(|block| block.text_content())
            .collect();
        texts.sort();
        shapes.push(texts);
        assert_eq!(executor.undo_stack_len(), 1);
        clear_test_backend();
    }
    assert_eq!(shapes[0], shapes[2]);
    assert_eq!(shapes[1], shapes[2]);
    assert!(shapes[2].contains(&"Pasted 1\nmore".to_string()));
    assert!(shapes[2].contains(&"Child".to_string()));
}

#[test]
fn select_mode_paste_event_payload_fallback_normalises_line_endings() {
    let (mut executor, anchor) = select_executor();
    executor.set_pending_terminal_paste_payload(Some("- a\r\n- b\r".to_string()));
    install_clipboard(None, None, true);

    assert!(executor.execute(Command::PasteBlocksFromClipboard).success);

    assert_no_carriage_return(&executor);
    assert!(
        executor
            .document
            .get_block(&anchor)
            .unwrap()
            .children
            .is_empty()
    );
    let texts: Vec<String> = executor
        .document
        .blocks()
        .map(|block| block.text_content())
        .collect();
    assert!(texts.contains(&"a".to_string()));
    assert!(texts.contains(&"b".to_string()));
    clear_test_backend();
}

#[test]
fn crlf_paste_into_crlf_page_saves_crlf_only_bytes() {
    use crate::core::persistence::{load_document, save_page};

    let workspace = tempfile::tempdir().unwrap();
    let pages = workspace.path().join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    let path = pages.join("Win.md");
    std::fs::write(&path, "- first\r\n- second\r\n").unwrap();

    let config = crate::core::config::AppConfig::default();
    let document = load_document(workspace.path(), &config).unwrap();
    let key = PageKey::from_name("Win");
    assert_eq!(
        document.get_page(&key).unwrap().line_ending,
        LineEnding::Crlf
    );
    let first = document
        .blocks_for_page(&key)
        .into_iter()
        .find(|block| block.text_content() == "first")
        .map(|block| block.id)
        .unwrap();

    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(first, 5),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    install_clipboard(Some("\r\nline a\r\nline b"), None, false);
    assert!(executor.execute(Command::PasteFromClipboard).success);
    clear_test_backend();

    executor.document.mark_page_dirty(&key);
    save_page(&mut executor.document, &key, workspace.path(), &config).unwrap();

    let bytes = std::fs::read(&path).unwrap();
    assert!(!bytes.windows(3).any(|window| window == b"\r\r\n"));
    let lone_lf = bytes
        .iter()
        .enumerate()
        .any(|(index, byte)| *byte == b'\n' && (index == 0 || bytes[index - 1] != b'\r'));
    assert!(!lone_lf, "saved bytes contain LF without CR: {bytes:?}");
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("first\r\n"));
    assert!(text.contains("line a\r\n"));
    assert!(text.contains("line b"));
}
