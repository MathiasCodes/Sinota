use super::*;

#[test]
fn test_stream_does_not_insert_blank_row_after_code_block() {
    use crate::core::document::{Document, PageKey};
    use crate::core::view_mode::StreamBlock;
    use chrono::NaiveDate;

    let date = NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut doc = Document::new();
    doc.get_or_create_page("2025-12-21".to_string());
    let page_key = PageKey::from_name("2025-12-21");

    let code_block = doc.create_block_with_text("```bash\ngit logs\n```");
    let after_block = doc.create_block_with_text("This row should follow immediately.");
    doc.add_root_block_to_page(&page_key, code_block);
    doc.add_root_block_to_page(&page_key, after_block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(code_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(code_block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = VisualConfig::default();
    config.code_block.border_style = crate::core::config::BorderStyle::Rounded;
    config.code_block.show_line_numbers = true;

    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &link_index,
    );

    let stream_blocks = vec![
        StreamBlock::DateHeader(date),
        StreamBlock::ContentBlock {
            block_id: code_block,
            page_key: page_key.clone(),
            date,
        },
        StreamBlock::ContentBlock {
            block_id: after_block,
            page_key,
            date,
        },
    ];

    let (rows, _, had_error) = renderer.build_stream_visual_rows(&stream_blocks);
    assert!(!had_error);

    let footer_idx = rows
        .iter()
        .position(|row| {
            matches!(
                row,
                StreamVisualRow::Content(visual_row)
                    if matches!(
                        visual_row.code_block_role,
                        Some(crate::ui::renderer::CodeBlockRole::Footer)
                    )
            )
        })
        .expect("code block footer should exist");

    let next_content = rows
        .iter()
        .skip(footer_idx + 1)
        .find_map(|row| match row {
            StreamVisualRow::Content(visual_row) => Some(visual_row),
            _ => None,
        })
        .expect("there should be a following content row");

    assert!(
        !next_content.text.trim().is_empty(),
        "no blank visual row should be inserted after code block footer"
    );
}

#[test]
fn test_stream_backlinks_do_not_insert_blank_row_after_code_block() {
    use chrono::NaiveDate;

    let date = NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let day_name = crate::core::journal::format_journal_filename(date);
    let day_key = PageKey::from_name(&day_name);
    let source_key = PageKey::from_name("Source");

    let mut doc = Document::new();
    doc.get_or_create_page(day_name.clone());
    doc.get_or_create_page("Source".to_string());
    let day_block = doc.create_block_with_text("day content");
    doc.add_root_block_to_page(&day_key, day_block);
    let backlink_block =
        doc.create_block_with_text(&format!("See [[{day_name}]]\n```bash\ngit log\n```"));
    doc.add_root_block_to_page(&source_key, backlink_block);
    let child_block = doc.create_block_with_text("Text after");
    doc.set_parent(&child_block, Some(backlink_block));

    let mut link_index = crate::core::index::LinkIndex::new();
    link_index.rebuild_from_document(&doc);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(day_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(day_block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut config = VisualConfig::default();
    config.code_block.border_style = crate::core::config::BorderStyle::Rounded;
    config.code_block.show_line_numbers = true;

    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        80,
        &config,
        &link_index,
    );

    let stream_blocks = vec![
        StreamBlock::DateHeader(date),
        StreamBlock::ContentBlock {
            block_id: day_block,
            page_key: day_key,
            date,
        },
    ];

    let (rows, _, had_error) = renderer.build_stream_visual_rows(&stream_blocks);
    assert!(!had_error);

    let backlink_rows: Vec<&VisualRow> = rows
        .iter()
        .skip_while(|row| {
            !matches!(
                row,
                StreamVisualRow::BacklinksHeader {
                    is_section_header: true,
                    ..
                }
            )
        })
        .filter_map(|row| match row {
            StreamVisualRow::Content(visual_row)
                if visual_row.block_id == backlink_block || visual_row.block_id == child_block =>
            {
                Some(visual_row)
            }
            _ => None,
        })
        .collect();
    let footer_idx = backlink_rows
        .iter()
        .position(|row| {
            matches!(
                row.code_block_role,
                Some(crate::ui::renderer::CodeBlockRole::Footer)
            )
        })
        .expect("backlink code block footer should exist");
    let following: Vec<&str> = backlink_rows[footer_idx + 1..]
        .iter()
        .map(|row| row.text.trim())
        .collect();
    assert_eq!(
        following,
        vec!["Text after"],
        "no blank row may follow the code block footer in the stream backlinks section"
    );
}
