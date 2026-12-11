use super::*;
use crate::core::commands::link_open::{encode_launch_uri, launched_urls};
use crate::core::document::{BlockId, Page, PageOrigin};

// ============================================================================
// Markdown Link Navigation Tests (MD-3)
// ============================================================================

#[test]
fn test_follow_markdown_http_link() {
    // MD-3: Ctrl+O on [text](https://url) opens URL in browser
    let mut document = Document::new();

    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    // Set block text with Markdown HTTP link
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "Check [Example Site](https://example.com) for info");

    // Cursor inside display text (offset 10)
    let cursor = Cursor::new(block_id, 10);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key.clone());

    // Execute FollowLink
    let result = executor.execute(Command::FollowLink);

    // Should succeed (even if browser open fails)
    assert!(result.success);

    // Should stay on same page (no navigation in Sinota)
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key.clone()));

    // Cursor should not move
    match &executor.editor_mode {
        crate::core::commands::EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, block_id);
            assert_eq!(cursor.byte_offset, 10);
        }
        _ => panic!("Should be in Edit mode"),
    }
}

#[test]
fn test_follow_markdown_http_link_cursor_in_target() {
    // MD-3: Cursor in target portion also works
    let mut document = Document::new();

    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    // Set block text with Markdown HTTP link
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "Check [Example](https://example.com) for info");

    // Cursor inside target portion (offset 20, inside "https://")
    let cursor = Cursor::new(block_id, 20);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key.clone());

    // Execute FollowLink
    let result = executor.execute(Command::FollowLink);

    // Should succeed
    assert!(result.success);

    // Should stay on same page
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key));
}

#[test]
fn test_follow_markdown_page_link() {
    // MD-3: Ctrl+O on [alias]([[Page]]) navigates to page
    let mut document = Document::new();

    // Create source page with Markdown page link
    let source_page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, block_id);

    // Set block text with Markdown page link
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "See [my notes]([[Target Page]]) for details");

    // Cursor inside display text (offset 8)
    let cursor = Cursor::new(block_id, 8);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_page_key.clone());

    // Execute FollowLink
    let result = executor.execute(Command::FollowLink);

    // Should succeed
    assert!(result.success);

    // Should switch to SinglePage view for target page
    let target_key = PageKey::from_name("Target Page");
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(target_key.clone())
    );

    // Target page should exist
    assert!(executor.document.get_page(&target_key).is_some());

    // Materialization opens the new page unselected.
    let target_page = executor.document.get_page(&target_key).unwrap();
    assert!(!target_page.root_blocks.is_empty());
    assert!(matches!(
        executor.editor_mode,
        crate::core::commands::EditorMode::Select {
            selected_block: None,
            ..
        }
    ));

    // Undo/redo stacks should be cleared
    assert!(executor.undo_stack.is_empty());
    assert!(executor.redo_stack.is_empty());
}

#[test]
fn test_follow_markdown_page_link_cursor_in_target() {
    // MD-3: Cursor in target portion also works
    let mut document = Document::new();

    let source_page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, block_id);

    // Set block text with Markdown page link
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "See [notes]([[Target]]) here");

    // Cursor inside target portion (offset 17, inside "[[Target]]")
    let cursor = Cursor::new(block_id, 17);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_page_key.clone());

    // Execute FollowLink
    let result = executor.execute(Command::FollowLink);

    // Should succeed
    assert!(result.success);

    // Should navigate to target page
    let target_key = PageKey::from_name("Target");
    assert_eq!(executor.view_mode, ViewMode::single_page(target_key));
}

#[test]
fn test_follow_markdown_page_link_alias_target() {
    let mut document = Document::new();

    let target_key = PageKey::from_name("Project Alpha");
    document.get_or_create_page("Project Alpha".to_string());
    document.add_property_block(&target_key, "alias:: Alpha");
    let target_block = document.create_block();
    document.add_root_block_to_page(&target_key, target_block);

    let source_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let source_block_id = document.create_block();
    document.add_root_block_to_page(&source_key, source_block_id);

    // Cursor inside markdown page-link target.
    document
        .get_block_mut(&source_block_id)
        .unwrap()
        .insert_text(0, "See [my alias]([[Alpha]])");

    let cursor = Cursor::new(source_block_id, 18);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_key);

    let result = executor.execute(Command::FollowLink);
    assert!(result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(target_key));
}

#[test]
fn test_follow_markdown_page_link_to_mounted_page() {
    let mut document = Document::new();

    let target_page = Page::new_mounted(
        "Knowledge Base".to_string(),
        "kb".to_string(),
        std::path::PathBuf::from("docs/Knowledge Base.md"),
    );
    let target_key = target_page.key.clone();
    document.insert_page(target_page);
    let target_block = document.create_block_with_text("mounted content");
    document.add_root_block_to_page(&target_key, target_block);

    let source_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let source_block_id = document.create_block();
    document.add_root_block_to_page(&source_key, source_block_id);
    document
        .get_block_mut(&source_block_id)
        .unwrap()
        .insert_text(0, "Open [[Knowledge Base]]");

    let cursor = Cursor::new(source_block_id, 8);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_key);

    let result = executor.execute(Command::FollowLink);
    assert!(result.success);
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(target_key.clone())
    );
    assert!(matches!(
        &executor
            .document
            .get_page(&target_key)
            .expect("mounted target page should exist")
            .origin,
        PageOrigin::Mounted { mount_alias, .. } if mount_alias == "kb"
    ));
}

#[test]
fn test_follow_markdown_block_ref() {
    // MD-3: Ctrl+O on [alias](((id))) navigates to block
    let mut document = Document::new();

    // Create source page
    let source_page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let source_block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, source_block_id);

    // Create target page with target block
    let target_page_key = PageKey::from_name("target");
    document.get_or_create_page("target".to_string());
    let target_block_id = document.create_block();
    document.add_root_block_to_page(&target_page_key, target_block_id);

    // Set target block text
    let target_block = document.get_block_mut(&target_block_id).unwrap();
    target_block.insert_text(0, "This is the target block");

    // Set source block text with Markdown block reference
    let source_block = document.get_block_mut(&source_block_id).unwrap();
    let block_ref_text = format!("[see this]((({})))", target_block_id);
    source_block.insert_text(0, &block_ref_text);

    // Cursor inside display text (offset 5)
    let cursor = Cursor::new(source_block_id, 5);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_page_key.clone());

    // Execute FollowLink
    let result = executor.execute(Command::FollowLink);

    // Should succeed
    assert!(result.success);

    // Should switch to SinglePage view for target page
    assert_eq!(executor.view_mode, ViewMode::single_page(target_page_key));

    // Cursor should be at target block (offset 0)
    match &executor.editor_mode {
        crate::core::commands::EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, target_block_id);
            assert_eq!(cursor.byte_offset, 0);
        }
        _ => panic!("Should be in Edit mode"),
    }

    // Undo/redo stacks should be cleared
    assert!(executor.undo_stack.is_empty());
    assert!(executor.redo_stack.is_empty());
}

#[test]
fn test_follow_markdown_block_ref_cursor_in_target() {
    // MD-3: Cursor in target portion also works
    let mut document = Document::new();

    let source_page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let source_block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, source_block_id);

    let target_page_key = PageKey::from_name("target");
    document.get_or_create_page("target".to_string());
    let target_block_id = document.create_block();
    document.add_root_block_to_page(&target_page_key, target_block_id);

    // Set source block text with Markdown block reference
    let source_block = document.get_block_mut(&source_block_id).unwrap();
    let block_ref_text = format!("[ref]((({})))", target_block_id);
    source_block.insert_text(0, &block_ref_text);

    // Cursor inside target portion (offset 10, inside block ID)
    let cursor = Cursor::new(source_block_id, 10);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_page_key.clone());

    // Execute FollowLink
    let result = executor.execute(Command::FollowLink);

    // Should succeed
    assert!(result.success);

    // Should navigate to target block
    match &executor.editor_mode {
        crate::core::commands::EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, target_block_id);
        }
        _ => panic!("Should be in Edit mode"),
    }
}

#[test]
fn test_follow_markdown_block_ref_not_found() {
    // MD-3: Invalid block ID does nothing
    let mut document = Document::new();

    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    // Set block text with Markdown block reference to non-existent block
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "[broken](((550e8400-e29b-41d4-a716-446655440000)))");

    // Cursor inside link (offset 5)
    let cursor = Cursor::new(block_id, 5);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key.clone());

    // Execute FollowLink
    let result = executor.execute(Command::FollowLink);

    // Should succeed but do nothing
    assert!(result.success);

    // Should stay on same page
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key));

    // Cursor should not move
    match &executor.editor_mode {
        crate::core::commands::EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, block_id);
            assert_eq!(cursor.byte_offset, 5);
        }
        _ => panic!("Should be in Edit mode"),
    }
}

#[test]
fn pck10_indexed_page_and_block_destinations_use_canonical_link_modes() {
    let source_key = PageKey::from_name("Source");
    let target_key = PageKey::from_name("Target");
    let block_target_key = PageKey::from_name("Block Target");
    let mut document = Document::new();
    document.get_or_create_page("Source".to_string());
    document.get_or_create_page("Target".to_string());
    document.get_or_create_page("Block Target".to_string());
    let source = document.create_block_with_text("[[Target]]");
    let target = document.create_block_with_text("target");
    let block_target = document.create_block_with_text("block target");
    document.add_root_block_to_page(&source_key, source);
    document.add_root_block_to_page(&target_key, target);
    document.add_root_block_to_page(&block_target_key, block_target);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(source, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    let select_source = |executor: &mut CommandExecutor| {
        executor.view_mode = ViewMode::single_page(source_key.clone());
        executor.editor_mode = EditorMode::Select {
            selected_block: Some(source),
            multi_block_selection: None,
            table_row_selection: None,
        };
    };
    select_source(&mut executor);

    assert!(
        executor
            .execute(Command::OpenLinkAtIndex { index: 0 })
            .success
    );
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(target_key.clone())
    );
    assert!(matches!(
        executor.editor_mode(),
        EditorMode::Select {
            selected_block: None,
            ..
        }
    ));

    select_source(&mut executor);
    executor.view_state_store.insert(
        crate::core::view_state::ViewTarget::SinglePage(target_key.clone()),
        crate::core::view_state::ViewState::new(
            EditorMode::Edit {
                cursor: Cursor::new(target, 0),
                char_selection: None,
            },
            17,
            None,
        ),
    );
    let result = executor.execute(Command::OpenFirstLink);
    assert_eq!(result.restored_scroll_top, Some(17));
    assert_eq!(
        executor
            .editor_mode()
            .cursor()
            .map(|cursor| (cursor.block_id, cursor.byte_offset)),
        Some((target, 0))
    );

    let block = executor.document.get_block_mut(&source).unwrap();
    let source_len = block.text.len_bytes();
    block.text.delete(0, source_len);
    block.text.insert(0, &format!("(({block_target}))"));
    select_source(&mut executor);
    assert!(
        executor
            .execute(Command::OpenLinkAtIndex { index: 0 })
            .success
    );
    assert_eq!(executor.view_mode, ViewMode::single_page(block_target_key));
    assert_eq!(
        executor
            .editor_mode()
            .cursor()
            .map(|cursor| (cursor.block_id, cursor.byte_offset)),
        Some((block_target, 0))
    );

    let block = executor.document.get_block_mut(&source).unwrap();
    let source_len = block.text.len_bytes();
    block.text.delete(0, source_len);
    block.text.insert(0, "[[Missing]]");
    select_source(&mut executor);
    let result = executor.execute(Command::OpenFirstLink);
    assert_eq!(result.shared_document_mutation, Some(true));
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(PageKey::from_name("Missing"))
    );
    assert!(matches!(
        executor.editor_mode(),
        EditorMode::Select {
            selected_block: None,
            ..
        }
    ));
}

// ============================================================================
// Angle-bracket link targets (spec/65-link-navigation.md §2.3 step 3b, §2.4)
// ============================================================================

const ANGLE_LINK_TEXT: &str = "Guide [Docs](<http://host/A Guide (v2).html>) here";
const ANGLE_LINK_LAUNCHED: &str = "http://host/A%20Guide%20(v2).html";

fn executor_for_angle_link(text: &str) -> (CommandExecutor, PageKey, BlockId) {
    let mut document = Document::new();
    let page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let block_id = document.create_block_with_text(text);
    assert!(document.add_root_block_to_page(&page_key, block_id));
    let executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(block_id, 0),
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    (executor, page_key, block_id)
}

#[test]
fn follow_angle_bracket_link_launches_encoded_target_without_brackets() {
    let (mut executor, page_key, block_id) = executor_for_angle_link(ANGLE_LINK_TEXT);
    executor.view_mode = ViewMode::single_page(page_key.clone());
    launched_urls::take();

    for offset in [
        ANGLE_LINK_TEXT.find("Docs").unwrap() + 1,
        ANGLE_LINK_TEXT.find("A Guide").unwrap() + 3,
    ] {
        executor.editor_mode = EditorMode::Edit {
            cursor: Cursor::new(block_id, offset),
            char_selection: None,
        };
        assert!(executor.execute(Command::FollowLink).success);
    }

    assert_eq!(
        launched_urls::take(),
        vec![
            ANGLE_LINK_LAUNCHED.to_string(),
            ANGLE_LINK_LAUNCHED.to_string()
        ]
    );
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key));
}

#[test]
fn open_first_link_and_link_at_index_launch_encoded_angle_bracket_target() {
    let text = format!("[[Page A]] and {ANGLE_LINK_TEXT}");
    let (mut executor, page_key, _) = executor_for_angle_link(&text);
    executor.view_mode = ViewMode::single_page(page_key);
    executor.execute(Command::EnterSelectionMode);
    launched_urls::take();

    assert!(
        executor
            .execute(Command::OpenLinkAtIndex { index: 1 })
            .success
    );
    assert_eq!(launched_urls::take(), vec![ANGLE_LINK_LAUNCHED.to_string()]);

    let (mut executor, page_key, _) = executor_for_angle_link(ANGLE_LINK_TEXT);
    executor.view_mode = ViewMode::single_page(page_key);
    executor.execute(Command::EnterSelectionMode);
    assert!(executor.execute(Command::OpenFirstLink).success);
    assert_eq!(launched_urls::take(), vec![ANGLE_LINK_LAUNCHED.to_string()]);
}

#[test]
fn follow_angle_bracket_link_keeps_backslash_in_launched_target() {
    let text = r"[Doc](<http://h/a\b c.html>)";
    let (mut executor, page_key, block_id) = executor_for_angle_link(text);
    executor.view_mode = ViewMode::single_page(page_key);
    executor.editor_mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, 2),
        char_selection: None,
    };
    launched_urls::take();

    assert!(executor.execute(Command::FollowLink).success);

    assert_eq!(
        launched_urls::take(),
        vec![r"http://h/a\b%20c.html".to_string()]
    );
}

#[test]
fn encode_launch_uri_encodes_only_spaces_and_tabs() {
    assert_eq!(
        encode_launch_uri("http://host/A Guide.html"),
        "http://host/A%20Guide.html"
    );
    assert_eq!(encode_launch_uri("http://host/a\tb"), "http://host/a%09b");
    assert_eq!(
        encode_launch_uri("http://host/A%20Guide%2Fx.html"),
        "http://host/A%20Guide%2Fx.html"
    );
    assert_eq!(
        encode_launch_uri(r"file://server/share\dir name\a.txt"),
        r"file://server/share\dir%20name\a.txt"
    );
    assert_eq!(
        encode_launch_uri("onenote:https://x/Notes.one#A B&section-id={1}"),
        "onenote:https://x/Notes.one#A%20B&section-id={1}"
    );
    assert_eq!(
        encode_launch_uri("https://ü.example/ä?q=1&r=<x>"),
        "https://ü.example/ä?q=1&r=<x>"
    );
}
