use super::*;

// ===== Virtual Section Navigation Tests (BL-13) =====

#[test]
fn pck11a_single_page_self_backlink_navigation_preserves_occurrence_order() {
    use crate::core::config::VisualConfig;
    use crate::core::document::Document;
    use crate::core::format::FormatCache;
    use crate::core::view_mode::{SinglePageCursorContext, ViewMode};
    use crate::render::viewport::Viewport;
    use crate::render::wrap::WrapCache;
    use crate::ui::renderer::{PageVisualRow, SyntaxHighlightCache, ViewportRenderer};

    fn assert_cursor_projection(
        executor: &CommandExecutor,
        page_key: &PageKey,
        selected_block: crate::core::document::BlockId,
        occurrence_count: usize,
    ) {
        let mut wrap_cache = WrapCache::new();
        let mut format_cache = FormatCache::new();
        let mut highlight_cache = SyntaxHighlightCache::new();
        let mut viewport = Viewport::default();
        let mut config = VisualConfig::test_default();
        config.page_header.enabled = false;
        let link_index = executor.link_index.borrow();
        let editor_mode = executor.editor_mode();
        let mut renderer = ViewportRenderer::new(
            &executor.document,
            &editor_mode,
            &mut wrap_cache,
            &mut format_cache,
            &mut highlight_cache,
            &mut viewport,
            80,
            &config,
            &link_index,
        );
        renderer.set_single_page_cursor_context(executor.single_page_cursor_context());
        let (rows, cursor, had_error) = renderer.build_page_visual_rows(Some(page_key));
        assert!(!had_error);
        let occurrences: Vec<_> = rows
            .iter()
            .enumerate()
            .filter_map(|(row_index, row)| match row {
                PageVisualRow::Content(row) if row.block_id == selected_block => {
                    Some((row_index, row.selected))
                }
                _ => None,
            })
            .collect();
        assert_eq!(occurrences.len(), occurrence_count);
        assert_eq!(cursor, Some((occurrences.last().unwrap().0, 0)));
        assert!(occurrences.last().unwrap().1);
        assert!(
            occurrences[..occurrences.len() - 1]
                .iter()
                .all(|(_, selected)| !selected)
        );
    }

    let mut cross_page_document = Document::new();
    let cross_page_host = PageKey::from_name("Host");
    let cross_page_source = PageKey::from_name("Source");
    cross_page_document.get_or_create_page("Host".to_string());
    cross_page_document.get_or_create_page("Source".to_string());
    let host_block = cross_page_document.create_block_with_text("host");
    cross_page_document.add_root_block_to_page(&cross_page_host, host_block);
    let source_block = cross_page_document.create_block_with_text("See [[Host]]");
    cross_page_document.add_root_block_to_page(&cross_page_source, source_block);
    let cross_page_index = Rc::new(RefCell::new(LinkIndex::new()));
    cross_page_index
        .borrow_mut()
        .rebuild_from_document(&cross_page_document);
    let mut cross_page_executor = CommandExecutor::with_document_and_cursor(
        cross_page_document,
        crate::core::cursor::Cursor::new(host_block, 0),
        cross_page_index,
        1000,
    );
    cross_page_executor.view_mode = ViewMode::single_page(cross_page_host.clone());
    cross_page_executor.editor_mode = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };
    assert!(
        cross_page_executor
            .execute(Command::SelectPrevBlock)
            .success
    );
    assert_eq!(cross_page_executor.selected_block(), Some(source_block));
    assert_eq!(
        cross_page_executor.single_page_cursor_context(),
        SinglePageCursorContext::Backlinks
    );
    assert_cursor_projection(&cross_page_executor, &cross_page_host, source_block, 1);

    let mut document = Document::new();
    let page_key = PageKey::from_name("Self");
    document.get_or_create_page("Self".to_string());
    let block = document.create_block_with_text("See [[Self]]");
    document.add_root_block_to_page(&page_key, block);
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    link_index.borrow_mut().rebuild_from_document(&document);
    let cursor = crate::core::cursor::Cursor::new(block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, link_index, 1000);
    executor.view_mode = ViewMode::single_page(page_key.clone());
    executor.editor_mode = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };
    assert!(executor.execute(Command::SelectPrevBlock).success);
    assert_eq!(executor.selected_block(), Some(block));
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::Backlinks
    );
    assert_cursor_projection(&executor, &page_key, block, 2);
    executor.editor_mode = EditorMode::Edit {
        cursor: crate::core::cursor::Cursor::new(block, 0),
        char_selection: None,
    };
    executor.set_single_page_cursor_context(SinglePageCursorContext::MainContent);

    let next = executor
        .next_block_with_virtual_sections(block, SinglePageCursorContext::MainContent)
        .expect("self backlink target");
    assert_eq!(next.block_id, block);
    assert_eq!(next.context, SinglePageCursorContext::Backlinks);
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::MainContent
    );
    let previous = executor
        .previous_block_with_virtual_sections(block, SinglePageCursorContext::Backlinks)
        .expect("main-content target");
    assert_eq!(previous.block_id, block);
    assert_eq!(previous.context, SinglePageCursorContext::MainContent);
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::MainContent
    );

    assert!(executor.execute(Command::MoveDown).success);
    assert!(matches!(executor.editor_mode(), EditorMode::Select { .. }));
    assert_eq!(executor.selected_block(), Some(block));
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::Backlinks
    );
    assert!(executor.execute(Command::SelectPrevBlock).success);
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::MainContent
    );
    assert!(executor.execute(Command::SelectNextBlock).success);
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::Backlinks
    );

    executor.editor_mode = EditorMode::Edit {
        cursor: crate::core::cursor::Cursor::new(block, 0),
        char_selection: None,
    };
    assert!(executor.execute(Command::MoveUp).success);
    assert!(matches!(executor.editor_mode(), EditorMode::Edit { .. }));
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::MainContent
    );
    assert!(executor.execute(Command::MoveDown).success);
    assert!(matches!(executor.editor_mode(), EditorMode::Select { .. }));
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::Backlinks
    );

    executor.editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    assert!(executor.execute(Command::End).success);
    assert_eq!(executor.selected_block(), Some(block));
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::Backlinks
    );
    assert!(executor.execute(Command::Home).success);
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::MainContent
    );
    assert!(executor.execute(Command::SelectPageDown).success);
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::Backlinks
    );
    assert!(executor.execute(Command::SelectPageUp).success);
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::MainContent
    );
}

#[test]
fn test_next_block_with_virtual_sections_within_page() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    // Get the default page
    let page_key = PageKey::from_name("default");
    let page = executor.document.get_page(&page_key).unwrap();
    let b1 = page.root_blocks[0]; // First block created by default

    // Create second block
    let b2 = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, b2);

    // Navigate from b1 to b2 (normal page navigation)
    let next = executor.next_block_with_virtual_sections(
        b1,
        crate::core::view_mode::SinglePageCursorContext::MainContent,
    );
    assert_eq!(next.map(|target| target.block_id), Some(b2));
}

#[test]
fn test_next_block_with_virtual_sections_to_backlinks() {
    use crate::core::document::Document;
    use crate::core::view_mode::ViewMode;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));

    // Create a fresh document
    let mut doc = Document::new();

    // Create target page
    let target_page = PageKey::from_name("Target");
    doc.get_or_create_page("Target".to_string());
    let target_block = doc.create_block();
    doc.add_root_block_to_page(&target_page, target_block);

    // Create source page with block linking to target
    let source_page = PageKey::from_name("Source");
    doc.get_or_create_page("Source".to_string());
    let source_block = doc.create_block();
    doc.add_root_block_to_page(&source_page, source_block);
    doc.get_block_mut(&source_block)
        .unwrap()
        .insert_text(0, "See [[Target]]");

    // Create executor with this document and set view mode to Target page
    let cursor = crate::core::cursor::Cursor::new(target_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(doc, cursor, Rc::clone(&link_index), 1000);
    executor.view_mode = ViewMode::SinglePage(target_page.clone());

    // Rebuild link index
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    // Verify backlinks exist
    let backlinks = link_index.borrow().get_page_backlinks(&target_page);
    assert_eq!(backlinks.len(), 1, "Expected 1 backlink to Target page");
    assert_eq!(
        backlinks[0], source_block,
        "Expected source_block as backlink"
    );

    // Navigate from target_block (end of page) should go to source_block (backlink)
    let next = executor.next_block_with_virtual_sections(
        target_block,
        crate::core::view_mode::SinglePageCursorContext::MainContent,
    );
    assert_eq!(next.map(|target| target.block_id), Some(source_block));
}

#[test]
fn test_next_block_with_virtual_sections_no_backlinks() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    // Create page with one block, no backlinks
    let block = executor.document.create_block();
    let page_key = PageKey::from_name("test");
    executor.document.add_root_block_to_page(&page_key, block);

    // Navigate from last block with no backlinks should return None
    let next = executor.next_block_with_virtual_sections(
        block,
        crate::core::view_mode::SinglePageCursorContext::MainContent,
    );
    assert_eq!(next, None);
}

#[test]
fn test_previous_block_with_virtual_sections_within_page() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    // Create page and two blocks
    let page_key = PageKey::from_name("test");
    executor.document.get_or_create_page("test".to_string());
    let b1 = executor.document.create_block();
    let b2 = executor.document.create_block();
    executor.document.add_root_block_to_page(&page_key, b1);
    executor.document.add_root_block_to_page(&page_key, b2);
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(page_key);

    // Navigate from b2 to b1 (normal page navigation)
    let prev = executor.previous_block_with_virtual_sections(
        b2,
        crate::core::view_mode::SinglePageCursorContext::MainContent,
    );
    assert_eq!(prev.map(|target| target.block_id), Some(b1));
}

#[test]
fn test_previous_block_with_virtual_sections_from_backlink() {
    use crate::core::view_mode::ViewMode;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    // Create target page with one block
    let target_page = PageKey::from_name("Target");
    executor.document.get_or_create_page("Target".to_string());
    let target_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&target_page, target_block);

    // Create source page with block linking to target
    let source_page = PageKey::from_name("Source");
    executor.document.get_or_create_page("Source".to_string());
    let source_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&source_page, source_block);
    executor
        .document
        .get_block_mut(&source_block)
        .unwrap()
        .insert_text(0, "See [[Target]]");

    // Rebuild link index
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    // Set view mode to Target page (so source_block is recognized as backlink)
    executor.view_mode = ViewMode::SinglePage(target_page.clone());

    // Navigate from source_block (backlink) should go to target_block (last real block)
    let prev = executor.previous_block_with_virtual_sections(
        source_block,
        crate::core::view_mode::SinglePageCursorContext::Backlinks,
    );
    assert_eq!(prev.map(|target| target.block_id), Some(target_block));
}

#[test]
fn test_previous_block_with_virtual_sections_between_backlinks() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    // Create target page with one block
    let target_page = PageKey::from_name("Target");
    executor.document.get_or_create_page("Target".to_string());
    let target_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&target_page, target_block);

    // Create source page with two blocks linking to target
    let source_page = PageKey::from_name("Source");
    executor.document.get_or_create_page("Source".to_string());
    let source1 = executor.document.create_block();
    let source2 = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&source_page, source1);
    executor
        .document
        .add_root_block_to_page(&source_page, source2);
    executor
        .document
        .get_block_mut(&source1)
        .unwrap()
        .insert_text(0, "See [[Target]]");
    executor
        .document
        .get_block_mut(&source2)
        .unwrap()
        .insert_text(0, "Also [[Target]]");

    // Rebuild link index
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(target_page);

    // Navigate from source2 (second backlink) should go to source1 (first backlink)
    let prev = executor.previous_block_with_virtual_sections(
        source2,
        crate::core::view_mode::SinglePageCursorContext::Backlinks,
    );
    assert_eq!(prev.map(|target| target.block_id), Some(source1));
}

#[test]
fn test_backlink_navigation_skips_source_page_siblings() {
    use crate::core::view_mode::ViewMode;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    // Create target page with one block
    let target_page = PageKey::from_name("Target");
    executor.document.get_or_create_page("Target".to_string());
    let target_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&target_page, target_block);

    // Create source page with backlink root, child, and a non-backlink sibling
    let source_page = PageKey::from_name("Source");
    executor.document.get_or_create_page("Source".to_string());
    let backlink_root = executor.document.create_block();
    let sibling = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&source_page, backlink_root);
    executor
        .document
        .add_root_block_to_page(&source_page, sibling);

    executor
        .document
        .get_block_mut(&backlink_root)
        .unwrap()
        .insert_text(0, "See [[Target]]");
    executor
        .document
        .get_block_mut(&sibling)
        .unwrap()
        .insert_text(0, "Not a backlink");

    let child = executor.document.create_block();
    executor.document.set_parent(&child, Some(backlink_root));

    // Rebuild link index
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    // Set view mode to Target page
    executor.view_mode = ViewMode::SinglePage(target_page.clone());

    // Navigate from target_block -> backlink_root
    let next = executor.next_block_with_virtual_sections(
        target_block,
        crate::core::view_mode::SinglePageCursorContext::MainContent,
    );
    assert_eq!(next.map(|target| target.block_id), Some(backlink_root));

    // Navigate within backlinks: root -> child
    let next_from_root = executor.next_block_with_virtual_sections(
        backlink_root,
        crate::core::view_mode::SinglePageCursorContext::Backlinks,
    );
    assert_eq!(next_from_root.map(|target| target.block_id), Some(child));

    // Navigate from child should not jump to sibling
    let next_from_child = executor.next_block_with_virtual_sections(
        child,
        crate::core::view_mode::SinglePageCursorContext::Backlinks,
    );
    assert_eq!(next_from_child, None);
}

#[test]
fn test_backlink_navigation_skips_children_of_collapsed_backlink_block() {
    use crate::core::view_mode::ViewMode;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    let target_page = PageKey::from_name("Target");
    executor.document.get_or_create_page("Target".to_string());
    let target_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&target_page, target_block);

    let source_page = PageKey::from_name("Source");
    executor.document.get_or_create_page("Source".to_string());
    let backlink_root = executor.document.create_block();
    let second_backlink = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&source_page, backlink_root);
    executor
        .document
        .add_root_block_to_page(&source_page, second_backlink);

    executor
        .document
        .get_block_mut(&backlink_root)
        .unwrap()
        .insert_text(0, "See [[Target]]");
    executor
        .document
        .get_block_mut(&second_backlink)
        .unwrap()
        .insert_text(0, "Another [[Target]]");

    let hidden_child = executor.document.create_block();
    executor
        .document
        .set_parent(&hidden_child, Some(backlink_root));
    executor
        .document
        .get_block_mut(&backlink_root)
        .unwrap()
        .collapsed = true;

    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    executor.view_mode = ViewMode::SinglePage(target_page.clone());

    let first_backlink = executor.next_block_with_virtual_sections(
        target_block,
        crate::core::view_mode::SinglePageCursorContext::MainContent,
    );
    assert_eq!(
        first_backlink.map(|target| target.block_id),
        Some(backlink_root)
    );

    let next_from_collapsed_root = executor.next_block_with_virtual_sections(
        backlink_root,
        crate::core::view_mode::SinglePageCursorContext::Backlinks,
    );
    assert_eq!(
        next_from_collapsed_root.map(|target| target.block_id),
        Some(second_backlink)
    );

    let prev_from_second = executor.previous_block_with_virtual_sections(
        second_backlink,
        crate::core::view_mode::SinglePageCursorContext::Backlinks,
    );
    assert_eq!(
        prev_from_second.map(|target| target.block_id),
        Some(backlink_root)
    );
}

#[test]
fn test_enter_on_backlink_keeps_select_and_select_next_skips_collapsed_child() {
    use crate::core::commands::Command;
    use crate::core::cursor::Cursor;
    use crate::core::view_mode::ViewMode;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut document = Document::new();

    let target_page = PageKey::from_name("Target");
    document.get_or_create_page("Target".to_string());
    let target_block = document.create_block_with_text("Main");
    document.add_root_block_to_page(&target_page, target_block);

    let source_page = PageKey::from_name("Source");
    document.get_or_create_page("Source".to_string());
    let backlink_root = document.create_block_with_text("See [[Target]]");
    let hidden_child = document.create_block_with_text("Hidden child");
    let second_backlink = document.create_block_with_text("Another [[Target]]");
    document.add_root_block_to_page(&source_page, backlink_root);
    document.add_root_block_to_page(&source_page, second_backlink);
    document.set_parent(&hidden_child, Some(backlink_root));
    document.get_block_mut(&backlink_root).unwrap().collapsed = true;

    let cursor = Cursor::new(target_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, Rc::clone(&link_index), 1000);
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);
    executor.view_mode = ViewMode::SinglePage(target_page);

    assert!(executor.execute(Command::MoveDown).success);
    assert!(matches!(
        executor.editor_mode,
        EditorMode::Select {
            selected_block: Some(block_id),
            ..
        } if block_id == backlink_root
    ));

    assert!(executor.execute(Command::EnterEditFromSelection).success);
    assert_eq!(executor.view_mode, ViewMode::SinglePage(source_page));
    assert!(matches!(
        executor.editor_mode,
        EditorMode::Select {
            selected_block: Some(block_id),
            ..
        } if block_id == backlink_root
    ));

    assert!(executor.execute(Command::SelectNextBlock).success);
    assert!(matches!(
        executor.editor_mode,
        EditorMode::Select {
            selected_block: Some(block_id),
            ..
        } if block_id == second_backlink
    ));

    assert!(
        !executor
            .execute(Command::InsertText {
                text: "X".to_string(),
            })
            .success
    );
    assert!(
        !executor
            .document
            .get_block(&second_backlink)
            .unwrap()
            .text_content()
            .contains('X')
    );
}

#[test]
fn test_move_down_skips_collapsed_backlink_child_after_interactive_setup_commands() {
    use crate::core::commands::Command;
    use crate::core::cursor::Cursor;
    use crate::core::view_mode::ViewMode;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut document = Document::new();

    let target_page = PageKey::from_name("Target");
    document.get_or_create_page("Target".to_string());
    let target_block = document.create_block_with_text("Main");
    document.add_root_block_to_page(&target_page, target_block);

    let source_one = PageKey::from_name("SourceOne");
    document.get_or_create_page("SourceOne".to_string());
    let first_backlink = document.create_block_with_text("First [[Target]]");
    document.add_root_block_to_page(&source_one, first_backlink);

    let source_two = PageKey::from_name("SourceTwo");
    document.get_or_create_page("SourceTwo".to_string());
    let second_backlink = document.create_block_with_text("Second [[Target]]");
    document.add_root_block_to_page(&source_two, second_backlink);

    let cursor = Cursor::new(first_backlink, "First [[Target]]".len());
    let mut executor =
        CommandExecutor::with_document_and_cursor(document, cursor, Rc::clone(&link_index), 1000);

    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);
    executor.view_mode = ViewMode::SinglePage(source_one.clone());

    assert!(executor.execute(Command::SplitBlock).success);
    assert!(
        executor
            .execute(Command::InsertText {
                text: "Hidden child".into()
            })
            .success
    );
    assert!(executor.execute(Command::EnterSelectionMode).success);
    assert!(executor.execute(Command::SelectNextBlock).success);
    assert!(executor.execute(Command::Indent).success);
    assert!(executor.execute(Command::SelectPrevBlock).success);
    assert!(executor.execute(Command::CollapseBlock).success);

    let source_page = executor.document.get_page(&source_one).unwrap();
    assert_eq!(source_page.root_blocks.len(), 1);
    let source_root = source_page.root_blocks[0];
    let hidden_child = executor.document.get_block(&source_root).unwrap().children[0];
    assert_eq!(source_root, first_backlink);
    assert!(executor.document.get_block(&source_root).unwrap().collapsed);
    assert_eq!(
        executor
            .document
            .get_block(&hidden_child)
            .unwrap()
            .text_content(),
        "Hidden child"
    );

    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "Target".to_string(),
            })
            .success
    );

    // Per spec/20-editor-interaction.md §2.3.1 (c), opening an existing page
    // carries over the source mode. The setup above ends in Select mode.
    assert!(executor.execute(Command::EnterEditFromSelection).success);

    assert!(executor.execute(Command::MoveDown).success);
    assert!(matches!(
        executor.editor_mode,
        EditorMode::Select {
            selected_block: Some(block_id),
            ..
        } if block_id == first_backlink
    ));
    assert!(executor.execute(Command::EnterEditFromSelection).success);
    assert!(matches!(
        executor.editor_mode,
        EditorMode::Select {
            selected_block: Some(block_id),
            ..
        } if block_id == first_backlink
    ));

    let move_result = executor.execute(Command::SelectNextBlock);
    assert!(move_result.success);
    let final_block = executor.selected_block().unwrap_or(first_backlink);
    assert_ne!(final_block, hidden_child);
    assert!(final_block == first_backlink || final_block == second_backlink);
}

#[test]
fn test_stream_navigation_with_virtual_sections() {
    use crate::core::view_mode::ViewMode;
    use chrono::NaiveDate;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    // Create journal page for today
    let today = NaiveDate::from_ymd_opt(2024, 1, 15).unwrap();
    let today_name = crate::core::journal::format_journal_filename(today);
    let today_key = PageKey::from_name(&today_name);
    executor.document.get_or_create_page(today_name.clone());
    let today_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&today_key, today_block);

    // Create source page with backlink to today
    let source_page = PageKey::from_name("Source");
    executor.document.get_or_create_page("Source".to_string());
    let source_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&source_page, source_block);
    executor
        .document
        .get_block_mut(&source_block)
        .unwrap()
        .insert_text(0, &format!("See [[{}]]", today_name));

    // Rebuild link index
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    // Set view mode to journal stream
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: today,
        loaded_range: crate::core::view_mode::DateRange::new(today, today),
    };

    // Navigate from today_block should go to source_block (backlink)
    let next = executor.next_block_in_stream_with_virtual_sections(today_block);
    assert_eq!(next, Some(source_block));

    // Navigate back from source_block should go to today_block
    let prev = executor.previous_block_in_stream_with_virtual_sections(source_block);
    assert_eq!(prev, Some(today_block));
}

#[test]
fn test_stream_move_down_tracks_backlink_context_transitions() {
    use chrono::NaiveDate;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    let newer_date = NaiveDate::from_ymd_opt(2024, 1, 15).unwrap();
    let older_date = NaiveDate::from_ymd_opt(2024, 1, 14).unwrap();
    let newer_name = crate::core::journal::format_journal_filename(newer_date);
    let older_name = crate::core::journal::format_journal_filename(older_date);
    let newer_key = PageKey::from_name(&newer_name);
    let older_key = PageKey::from_name(&older_name);

    executor.document.get_or_create_page(newer_name);
    executor.document.get_or_create_page(older_name.clone());

    let newer_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&newer_key, newer_block);
    executor
        .document
        .get_block_mut(&newer_block)
        .unwrap()
        .insert_text(0, "newer");

    let older_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&older_key, older_block);
    executor
        .document
        .get_block_mut(&older_block)
        .unwrap()
        .insert_text(0, &format!("See [[{}]]", newer_key.as_str()));

    let older_tail = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&older_key, older_tail);
    executor
        .document
        .get_block_mut(&older_tail)
        .unwrap()
        .insert_text(0, "older tail");

    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    executor.view_mode = ViewMode::JournalStream {
        anchor_date: newer_date,
        loaded_range: DateRange::new(older_date, newer_date),
    };
    set_cursor(&mut executor, newer_block, 0);
    executor.set_stream_cursor_context(StreamCursorContext::MainContent);

    // End of newer day content -> first backlink for newer day and switch to Select mode.
    let result = executor.execute(Command::MoveDown);
    assert!(result.success);
    assert!(matches!(
        executor.editor_mode,
        EditorMode::Select {
            selected_block: Some(block_id),
            ..
        } if block_id == older_block
    ));
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::Backlinks {
            host_page_key: newer_key.clone()
        }
    );

    // Continue in Select mode and verify backlinks -> main-content transition.
    let result = executor.execute(Command::SelectNextBlock);
    assert!(result.success);
    assert_eq!(executor.selected_block(), Some(older_tail));
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );

    // Move back up from main content and verify context stays main.
    let result = executor.execute(Command::SelectPrevBlock);
    assert!(result.success);
    assert_eq!(executor.selected_block(), Some(older_block));
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );
}

#[test]
fn test_single_page_move_down_into_backlinks_switches_to_select_mode() {
    use crate::core::document::Document;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));

    let mut doc = Document::new();
    let target_page = PageKey::from_name("Target");
    doc.get_or_create_page("Target".to_string());
    let target_block = doc.create_block();
    doc.add_root_block_to_page(&target_page, target_block);

    let source_page = PageKey::from_name("Source");
    doc.get_or_create_page("Source".to_string());
    let source_block = doc.create_block();
    doc.add_root_block_to_page(&source_page, source_block);
    doc.get_block_mut(&source_block)
        .unwrap()
        .insert_text(0, "See [[Target]]");

    let cursor = crate::core::cursor::Cursor::new(target_block, 0);
    let mut executor =
        CommandExecutor::with_document_and_cursor(doc, cursor, Rc::clone(&link_index), 1000);
    executor.view_mode = ViewMode::SinglePage(target_page.clone());
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    let result = executor.execute(Command::MoveDown);
    assert!(result.success);
    assert!(matches!(
        executor.editor_mode,
        EditorMode::Select {
            selected_block: Some(block_id),
            ..
        } if block_id == source_block
    ));
}

#[test]
fn test_stream_move_down_from_backlink_hidden_in_source_keeps_backlink_context_visible() {
    use crate::core::commands::Command;
    use chrono::NaiveDate;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    let newer_date = NaiveDate::from_ymd_opt(2024, 1, 15).unwrap();
    let older_date = NaiveDate::from_ymd_opt(2024, 1, 14).unwrap();
    let newer_name = crate::core::journal::format_journal_filename(newer_date);
    let older_name = crate::core::journal::format_journal_filename(older_date);
    let newer_key = PageKey::from_name(&newer_name);
    let older_key = PageKey::from_name(&older_name);

    executor.document.get_or_create_page(newer_name);
    executor.document.get_or_create_page(older_name.clone());

    let newer_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&newer_key, newer_block);

    let collapsed_parent = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&older_key, collapsed_parent);
    let hidden_backlink = executor.document.create_block();
    executor
        .document
        .set_parent(&hidden_backlink, Some(collapsed_parent));
    executor
        .document
        .get_block_mut(&hidden_backlink)
        .unwrap()
        .insert_text(0, &format!("See [[{}]]", newer_key.as_str()));
    executor
        .document
        .get_block_mut(&collapsed_parent)
        .unwrap()
        .collapsed = true;

    let older_tail = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&older_key, older_tail);

    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    executor.view_mode = ViewMode::JournalStream {
        anchor_date: newer_date,
        loaded_range: DateRange::new(older_date, newer_date),
    };
    set_cursor(&mut executor, hidden_backlink, 0);
    executor.set_stream_cursor_context(StreamCursorContext::Backlinks {
        host_page_key: newer_key,
    });

    let result = executor.execute(Command::MoveDown);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), collapsed_parent);
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );
}

#[test]
fn test_stream_select_mode_tracks_backlink_context_transitions() {
    use chrono::NaiveDate;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    let newer_date = NaiveDate::from_ymd_opt(2024, 1, 15).unwrap();
    let older_date = NaiveDate::from_ymd_opt(2024, 1, 14).unwrap();
    let newer_name = crate::core::journal::format_journal_filename(newer_date);
    let older_name = crate::core::journal::format_journal_filename(older_date);
    let newer_key = PageKey::from_name(&newer_name);
    let older_key = PageKey::from_name(&older_name);

    executor.document.get_or_create_page(newer_name);
    executor.document.get_or_create_page(older_name.clone());

    let newer_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&newer_key, newer_block);
    executor
        .document
        .get_block_mut(&newer_block)
        .unwrap()
        .insert_text(0, "newer");

    let older_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&older_key, older_block);
    executor
        .document
        .get_block_mut(&older_block)
        .unwrap()
        .insert_text(0, &format!("See [[{}]]", newer_key.as_str()));

    let older_tail = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&older_key, older_tail);
    executor
        .document
        .get_block_mut(&older_tail)
        .unwrap()
        .insert_text(0, "older tail");

    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    executor.view_mode = ViewMode::JournalStream {
        anchor_date: newer_date,
        loaded_range: DateRange::new(older_date, newer_date),
    };
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(newer_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    executor.set_stream_cursor_context(StreamCursorContext::MainContent);

    // End of newer day content -> first backlink for newer day
    let result = executor.execute(Command::SelectNextBlock);
    assert!(result.success);
    assert_eq!(executor.selected_block(), Some(older_block));
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::Backlinks {
            host_page_key: newer_key.clone()
        }
    );

    // End of backlinks skips the source-day duplicate and advances to the next distinct block.
    let result = executor.execute(Command::SelectNextBlock);
    assert!(result.success);
    assert_eq!(executor.selected_block(), Some(older_tail));
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );

    // Moving back up first returns to the previous real block in the same day.
    let result = executor.execute(Command::SelectPrevBlock);
    assert!(result.success);
    assert_eq!(executor.selected_block(), Some(older_block));
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );

    // Another step up skips the duplicate backlink instance of the same source block.
    let result = executor.execute(Command::SelectPrevBlock);
    assert!(result.success);
    assert_eq!(executor.selected_block(), Some(newer_block));
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );
}

#[test]
fn test_stream_select_next_from_backlink_hidden_in_source_keeps_backlink_context_visible() {
    use chrono::NaiveDate;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    let newer_date = NaiveDate::from_ymd_opt(2024, 1, 15).unwrap();
    let older_date = NaiveDate::from_ymd_opt(2024, 1, 14).unwrap();
    let newer_name = crate::core::journal::format_journal_filename(newer_date);
    let older_name = crate::core::journal::format_journal_filename(older_date);
    let newer_key = PageKey::from_name(&newer_name);
    let older_key = PageKey::from_name(&older_name);

    executor.document.get_or_create_page(newer_name);
    executor.document.get_or_create_page(older_name.clone());

    let newer_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&newer_key, newer_block);

    let collapsed_parent = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&older_key, collapsed_parent);
    let hidden_backlink = executor.document.create_block();
    executor
        .document
        .set_parent(&hidden_backlink, Some(collapsed_parent));
    executor
        .document
        .get_block_mut(&hidden_backlink)
        .unwrap()
        .insert_text(0, &format!("See [[{}]]", newer_key.as_str()));
    executor
        .document
        .get_block_mut(&collapsed_parent)
        .unwrap()
        .collapsed = true;

    let older_tail = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&older_key, older_tail);

    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    executor.view_mode = ViewMode::JournalStream {
        anchor_date: newer_date,
        loaded_range: DateRange::new(older_date, newer_date),
    };
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(hidden_backlink),
        multi_block_selection: None,
        table_row_selection: None,
    });
    executor.set_stream_cursor_context(StreamCursorContext::Backlinks {
        host_page_key: newer_key,
    });

    let result = executor.execute(Command::SelectNextBlock);
    assert!(result.success);
    assert_eq!(executor.selected_block(), Some(collapsed_parent));
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );
}

#[test]
fn test_stream_move_down_from_backlink_instance_skips_same_block_main_instance() {
    use chrono::NaiveDate;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    let newer_date = NaiveDate::from_ymd_opt(2024, 1, 15).unwrap();
    let older_date = NaiveDate::from_ymd_opt(2024, 1, 14).unwrap();
    let newer_name = crate::core::journal::format_journal_filename(newer_date);
    let older_name = crate::core::journal::format_journal_filename(older_date);
    let newer_key = PageKey::from_name(&newer_name);
    let older_key = PageKey::from_name(&older_name);

    executor.document.get_or_create_page(newer_name);
    executor.document.get_or_create_page(older_name.clone());

    let newer_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&newer_key, newer_block);

    let older_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&older_key, older_block);
    executor
        .document
        .get_block_mut(&older_block)
        .unwrap()
        .insert_text(0, &format!("See [[{}]]", newer_key.as_str()));

    let older_tail = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&older_key, older_tail);

    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    executor.view_mode = ViewMode::JournalStream {
        anchor_date: newer_date,
        loaded_range: DateRange::new(older_date, newer_date),
    };
    set_cursor(&mut executor, older_block, 0);
    executor.set_stream_cursor_context(StreamCursorContext::Backlinks {
        host_page_key: newer_key,
    });

    let result = executor.execute(Command::MoveDown);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), older_tail);
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );
}

#[test]
fn test_stream_select_prev_from_main_instance_skips_same_block_backlink_instance() {
    use chrono::NaiveDate;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    let newer_date = NaiveDate::from_ymd_opt(2024, 1, 15).unwrap();
    let older_date = NaiveDate::from_ymd_opt(2024, 1, 14).unwrap();
    let newer_name = crate::core::journal::format_journal_filename(newer_date);
    let older_name = crate::core::journal::format_journal_filename(older_date);
    let newer_key = PageKey::from_name(&newer_name);
    let older_key = PageKey::from_name(&older_name);

    executor.document.get_or_create_page(newer_name);
    executor.document.get_or_create_page(older_name.clone());

    let newer_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&newer_key, newer_block);

    let older_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&older_key, older_block);
    executor
        .document
        .get_block_mut(&older_block)
        .unwrap()
        .insert_text(0, &format!("See [[{}]]", newer_key.as_str()));

    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    executor.view_mode = ViewMode::JournalStream {
        anchor_date: newer_date,
        loaded_range: DateRange::new(older_date, newer_date),
    };
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(older_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    executor.set_stream_cursor_context(StreamCursorContext::MainContent);

    let result = executor.execute(Command::SelectPrevBlock);
    assert!(result.success);
    assert_eq!(executor.selected_block(), Some(newer_block));
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );
}

#[test]
fn test_stream_same_block_id_navigation_depends_on_stream_context() {
    use chrono::NaiveDate;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    let host_date = NaiveDate::from_ymd_opt(2024, 1, 15).unwrap();
    let source_date = NaiveDate::from_ymd_opt(2024, 1, 14).unwrap();

    let host_name = crate::core::journal::format_journal_filename(host_date);
    let source_name = crate::core::journal::format_journal_filename(source_date);

    let host_key = PageKey::from_name(&host_name);
    let source_key = PageKey::from_name(&source_name);

    executor.document.get_or_create_page(host_name);
    executor.document.get_or_create_page(source_name.clone());

    let host_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&host_key, host_block);

    let collapsed_parent = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&source_key, collapsed_parent);

    let hidden_backlink = executor.document.create_block();
    executor
        .document
        .set_parent(&hidden_backlink, Some(collapsed_parent));
    executor
        .document
        .get_block_mut(&hidden_backlink)
        .unwrap()
        .insert_text(0, &format!("hidden [[{}]]", host_key.as_str()));

    let source_tail = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&source_key, source_tail);

    executor
        .document
        .get_block_mut(&collapsed_parent)
        .unwrap()
        .collapsed = true;

    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    executor.view_mode = ViewMode::JournalStream {
        anchor_date: host_date,
        loaded_range: DateRange::new(source_date, host_date),
    };

    // Same block_id, backlinks context: hidden backlink stays addressable and exits to collapsed parent.
    set_cursor(&mut executor, hidden_backlink, 0);
    executor.set_stream_cursor_context(StreamCursorContext::Backlinks {
        host_page_key: host_key.clone(),
    });
    let result = executor.execute(Command::MoveDown);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), collapsed_parent);
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );

    // Same block_id, main-content context: hidden backlink is not a visible stream row,
    // so navigation resolves to the next visible block in main content.
    set_cursor(&mut executor, hidden_backlink, 0);
    executor.set_stream_cursor_context(StreamCursorContext::MainContent);
    let result = executor.execute(Command::MoveDown);
    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), source_tail);
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );
}
