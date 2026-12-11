use super::*;

#[test]
fn stream_mermaid_after_expanded_block_reference_keeps_both_diagrams() {
    use crate::core::document::{Document, PageKey};
    use crate::core::view_mode::StreamBlock;
    use chrono::NaiveDate;

    let date = NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut doc = Document::new();
    let page_key = PageKey::from_name("2025-12-21");
    doc.get_or_create_page("2025-12-21".to_string());
    let target = doc.create_block_with_text("```rust\nfn introduced() {}\n```");
    doc.promote_block_id(&target);
    doc.add_root_block_to_page(&page_key, target);
    let injected_fence =
        doc.create_block_with_text("```mermaid\nflowchart LR\nI[Injected] --> J[Reference]\n```");
    doc.promote_block_id(&injected_fence);
    doc.add_root_block_to_page(&page_key, injected_fence);
    let source = format!(
        "before (({injected_fence}))\n(({target}))\n```mermaid\nflowchart LR\nA[\"Stream (({target}))\"] --> B[End]\n```\nbetween\n```mermaid\nflowchart LR\nA[\"Stream (({target}))\"] --> B[End]\n```\nafter"
    );
    let block = doc.create_block_with_text(&source);
    doc.add_root_block_to_page(&page_key, block);
    let stream = vec![
        StreamBlock::DateHeader(date),
        StreamBlock::ContentBlock {
            block_id: block,
            page_key,
            date,
        },
    ];
    let mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = VisualConfig::test_default();
    let links = crate::core::index::LinkIndex::new();
    let mut wrap = WrapCache::new();
    let mut format = FormatCache::new();
    let mut highlight = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    let (rows, _, had_error) = {
        let mut renderer = ViewportRenderer::new(
            &doc,
            &mode,
            &mut wrap,
            &mut format,
            &mut highlight,
            &mut viewport,
            80,
            &config,
            &links,
        );
        renderer.build_stream_visual_rows(&stream)
    };
    assert!(!had_error);
    let diagrams: Vec<_> = rows
        .iter()
        .filter_map(|row| match row {
            StreamVisualRow::Content(row)
                if row.block_id == block && row.kind == VisualRowKind::MermaidDiagram =>
            {
                Some(row.text.as_ref())
            }
            _ => None,
        })
        .collect();
    assert!(diagrams.len() >= 4);
    assert!(
        diagrams
            .iter()
            .any(|line| line.contains(&target.to_string()))
    );
    for prose in ["before", "between", "after"] {
        assert!(rows.iter().any(|row| matches!(row, StreamVisualRow::Content(row) if row.block_id == block && row.text.contains(prose))));
    }
    assert!(!rows.iter().any(|row| matches!(row, StreamVisualRow::Content(row) if row.block_id == block && row.text.contains("Empty Mermaid snippet"))));
}

#[test]
fn stream_mermaid_rows_use_occurrence_mapping_width_cache_and_ignore_image_backend() {
    use crate::core::document::{Document, PageKey};
    use crate::core::view_mode::StreamBlock;
    use chrono::NaiveDate;

    let date = NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut doc = Document::new();
    doc.get_or_create_page("2025-12-21".to_string());
    let page_key = PageKey::from_name("2025-12-21");
    let source = "```mermaid\nflowchart LR\nA[Start] --> B[End]\n```";
    let block = doc.create_block_with_text(source);
    doc.add_root_block_to_page(&page_key, block);
    let stream_blocks = vec![
        StreamBlock::DateHeader(date),
        StreamBlock::ContentBlock {
            block_id: block,
            page_key: page_key.clone(),
            date,
        },
        StreamBlock::ContentBlock {
            block_id: block,
            page_key,
            date,
        },
    ];
    let editor_mode = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    let config = VisualConfig::test_default();
    let link_index = crate::core::index::LinkIndex::new();
    let mut mermaid_cache = crate::ui::renderer::mermaid::MermaidRenderCache::default();

    let (rows, _, had_error) = {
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
        renderer.set_mermaid_cache(&mut mermaid_cache);
        renderer.set_inline_images_active(false);
        renderer.build_stream_visual_rows(&stream_blocks)
    };
    assert!(!had_error);
    let diagrams: Vec<_> = rows
        .iter()
        .filter_map(|row| match row {
            StreamVisualRow::Content(row) if row.kind == VisualRowKind::MermaidDiagram => Some(row),
            _ => None,
        })
        .collect();
    assert!(diagrams.len() >= 2, "both stream occurrences should render");
    assert!(diagrams.iter().all(|row| row.block_id == block));
    assert_eq!(mermaid_cache.render_count(), 1);
    assert!(!rows.iter().any(|row| matches!(row,
        StreamVisualRow::Content(row) if row.text.contains("A[Start] --> B[End]"))));
    let mut widget = StreamViewportWidget::new(rows, None, false, &config, 0);
    widget.scroll_by(2, 2);
    assert!(
        widget.scroll_offset() > 0,
        "diagram rows participate in scrolling"
    );

    // A narrower pane gets a distinct cached rendering, not incompatible rows.
    {
        let mut renderer = ViewportRenderer::new(
            &doc,
            &editor_mode,
            &mut wrap_cache,
            &mut format_cache,
            &mut highlight_cache,
            &mut viewport,
            24,
            &config,
            &link_index,
        );
        renderer.set_mermaid_cache(&mut mermaid_cache);
        renderer.set_inline_images_active(false);
        renderer.build_stream_visual_rows(&stream_blocks);
    }
    assert_eq!(mermaid_cache.render_count(), 2);

    // Editing the source invalidates the width-specific result.
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(source.len() - 3, "C[Changed] --> D[Source]\n");
    {
        let mut renderer = ViewportRenderer::new(
            &doc,
            &editor_mode,
            &mut wrap_cache,
            &mut format_cache,
            &mut highlight_cache,
            &mut viewport,
            24,
            &config,
            &link_index,
        );
        renderer.set_mermaid_cache(&mut mermaid_cache);
        renderer.set_inline_images_active(false);
        renderer.build_stream_visual_rows(&stream_blocks);
    }
    assert_eq!(mermaid_cache.render_count(), 3);
}

#[test]
fn stream_mermaid_error_fallback_preserves_source_and_other_snippets() {
    use crate::core::document::{Document, PageKey};
    use crate::core::view_mode::StreamBlock;
    use chrono::NaiveDate;

    let date = NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let source = "Before\n```mermaid\nnot a diagram\n```\nMiddle\n```mermaid\nflowchart LR\nA[Good] --> B[Diagram]\n```\nAfter";
    let mut doc = Document::new();
    doc.get_or_create_page("2025-12-21".to_string());
    let page_key = PageKey::from_name("2025-12-21");
    let block = doc.create_block_with_text(source);
    doc.add_root_block_to_page(&page_key, block);
    let stream_blocks = vec![
        StreamBlock::DateHeader(date),
        StreamBlock::ContentBlock {
            block_id: block,
            page_key,
            date,
        },
    ];
    let editor_mode = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    let config = VisualConfig::test_default();
    let link_index = crate::core::index::LinkIndex::new();
    let (rows, _, had_error) = {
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
        renderer.set_inline_images_active(false);
        renderer.build_stream_visual_rows(&stream_blocks)
    };

    assert!(had_error, "rejected Mermaid is a nonfatal render error");
    assert!(rows.iter().any(|row| matches!(row,
        StreamVisualRow::DateHeader { text, .. } if text.contains("2025-12-21"))));
    assert!(rows.iter().any(|row| matches!(row,
        StreamVisualRow::Content(row) if row.kind == VisualRowKind::ErrorPlaceholder)));
    assert!(rows.iter().any(|row| matches!(row,
        StreamVisualRow::Content(row) if row.text.contains("not a diagram"))));
    assert!(rows.iter().any(|row| matches!(row,
        StreamVisualRow::Content(row) if row.kind == VisualRowKind::MermaidDiagram && row.text.contains("Good"))));
    for surrounding_text in ["Before", "Middle", "After"] {
        assert!(rows.iter().any(|row| matches!(row,
            StreamVisualRow::Content(row) if row.text.contains(surrounding_text))));
    }
}

#[test]
fn stream_select_cursor_remains_mapped_to_source_prose_after_diagram_splice() {
    use crate::core::document::{Document, PageKey};
    use crate::core::view_mode::StreamBlock;
    use chrono::NaiveDate;

    let date = NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let source = "Before\n```mermaid\nflowchart LR\nA[Start] --> B[End]\n```\nAfter";
    let mut doc = Document::new();
    doc.get_or_create_page("2025-12-21".to_string());
    let page_key = PageKey::from_name("2025-12-21");
    let block = doc.create_block_with_text(source);
    doc.add_root_block_to_page(&page_key, block);
    let stream_blocks = vec![
        StreamBlock::DateHeader(date),
        StreamBlock::ContentBlock {
            block_id: block,
            page_key,
            date,
        },
    ];
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    let config = VisualConfig::test_default();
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
    let (rows, cursor_pos, had_error) = renderer.build_stream_visual_rows(&stream_blocks);

    assert!(!had_error);
    let (cursor_row, _) = cursor_pos.expect("selected source has a visual cursor anchor");
    assert!(
        matches!(rows.get(cursor_row), Some(StreamVisualRow::Content(row))
        if row.block_id == block && row.text.contains("Before"))
    );
    assert!(rows.iter().any(|row| matches!(row,
        StreamVisualRow::Content(row) if row.kind == VisualRowKind::MermaidDiagram)));
}

#[test]
fn selected_diagram_only_stream_block_has_cursor_anchor() {
    use crate::core::document::{Document, PageKey};
    use crate::core::view_mode::StreamBlock;
    use chrono::NaiveDate;

    let date = NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut doc = Document::new();
    doc.get_or_create_page("2025-12-21".to_string());
    let page_key = PageKey::from_name("2025-12-21");
    let block = doc.create_block_with_text("```mermaid\nflowchart LR\nA[Only] --> B[Diagram]\n```");
    doc.add_root_block_to_page(&page_key, block);
    let stream_blocks = vec![
        StreamBlock::DateHeader(date),
        StreamBlock::ContentBlock {
            block_id: block,
            page_key,
            date,
        },
    ];
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    let config = VisualConfig::test_default();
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
    let (rows, cursor_pos, had_error) = renderer.build_stream_visual_rows(&stream_blocks);

    assert!(!had_error);
    let (cursor_row, _) = cursor_pos.expect("diagram-only selected block has cursor follow anchor");
    assert!(
        matches!(rows.get(cursor_row), Some(StreamVisualRow::Content(row))
        if row.kind == VisualRowKind::MermaidDiagram)
    );
}

#[test]
fn selected_diagram_only_block_scrolls_cursor_follow_into_view() {
    use crate::core::document::{Document, PageKey};
    use crate::core::view_mode::StreamBlock;
    use chrono::NaiveDate;

    let date = NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut doc = Document::new();
    doc.get_or_create_page("2025-12-21".to_string());
    let page_key = PageKey::from_name("2025-12-21");
    let mut stream_blocks = vec![StreamBlock::DateHeader(date)];
    for i in 0..12 {
        let filler_text = format!("Filler {i}");
        let filler = doc.create_block_with_text(&filler_text);
        doc.add_root_block_to_page(&page_key, filler);
        stream_blocks.push(StreamBlock::ContentBlock {
            block_id: filler,
            page_key: page_key.clone(),
            date,
        });
    }
    let block = doc.create_block_with_text("```mermaid\nflowchart LR\nA[Only] --> B[Diagram]\n```");
    doc.add_root_block_to_page(&page_key, block);
    stream_blocks.push(StreamBlock::ContentBlock {
        block_id: block,
        page_key,
        date,
    });
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    let config = VisualConfig::test_default();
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
    let (rows, cursor_pos, had_error) = renderer.build_stream_visual_rows(&stream_blocks);
    assert!(!had_error);
    let (cursor_row, _) = cursor_pos.expect("selected diagram has cursor-follow anchor");
    assert!(
        matches!(rows.get(cursor_row), Some(StreamVisualRow::Content(row)) if row.kind == VisualRowKind::MermaidDiagram)
    );
    let mut widget = StreamViewportWidget::new(rows, cursor_pos, false, &config, 0);
    widget.scroll_to_cursor(5);
    assert!(widget.scroll_offset() > 0);
    assert!(cursor_row >= widget.scroll_offset());
    assert!(cursor_row < widget.scroll_offset() + 5);
}

#[test]
fn selected_table_row_after_mermaid_splice_keeps_post_splice_cursor_anchor() {
    use crate::core::commands::types::TableRowSelection;
    use crate::core::document::{Document, PageKey};
    use crate::core::view_mode::StreamBlock;
    use chrono::NaiveDate;

    let date = NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut doc = Document::new();
    doc.get_or_create_page("2025-12-21".to_string());
    let page_key = PageKey::from_name("2025-12-21");
    let long_diagram = format!(
        "```mermaid\nflowchart LR\n{}\n```\n",
        (0..40)
            .map(|i| format!("N{i}[Node {i}] --> N{}", i + 1))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let source = format!("{long_diagram}| A | B |\n| --- | --- |\n| selected | row |");
    let table_start = source.find("| A |").expect("table follows Mermaid snippet");
    let block = doc.create_block_with_text(&source);
    doc.add_root_block_to_page(&page_key, block);
    let stream_blocks = vec![
        StreamBlock::DateHeader(date),
        StreamBlock::ContentBlock {
            block_id: block,
            page_key,
            date,
        },
    ];
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: Some(TableRowSelection {
            table_start_offset: table_start,
            anchor_row_index: 0,
            head_row_index: 0,
            source_page_key: None,
            source_block_id: None,
        }),
    };
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    let config = VisualConfig::test_default();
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
    let (rows, cursor_pos, had_error) = renderer.build_stream_visual_rows(&stream_blocks);
    assert!(!had_error);
    let (cursor_row, _) = cursor_pos.expect("selected table row keeps cursor anchor after splice");
    let selected_table_row = rows.iter().position(|row| matches!(row, StreamVisualRow::Content(row) if row.selected && row.table_row_role == Some(crate::ui::renderer::TableRowRole::Body))).expect("selected body row is rendered");
    assert_eq!(cursor_row, selected_table_row);
    assert!(
        matches!(rows.get(cursor_row), Some(StreamVisualRow::Content(row)) if row.text.contains("selected") && row.table_row_role == Some(crate::ui::renderer::TableRowRole::Body))
    );
    assert!(rows.iter().any(|row| matches!(row, StreamVisualRow::Content(row) if row.kind == VisualRowKind::MermaidDiagram)));
    assert!(
        source.lines().count() > rows.len(),
        "Mermaid replacement shrinks the occurrence rows"
    );
}

#[test]
fn ordinary_block_selection_keeps_prose_cursor_before_table() {
    use crate::core::document::{Document, PageKey};
    use crate::core::view_mode::StreamBlock;
    use chrono::NaiveDate;

    let date = NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let mut doc = Document::new();
    doc.get_or_create_page("2025-12-21".to_string());
    let page_key = PageKey::from_name("2025-12-21");
    let block = doc.create_block_with_text("Leading prose\n\n| A | B |\n| --- | --- |\n| 1 | 2 |");
    doc.add_root_block_to_page(&page_key, block);
    let stream_blocks = vec![
        StreamBlock::DateHeader(date),
        StreamBlock::ContentBlock {
            block_id: block,
            page_key,
            date,
        },
    ];
    let editor_mode = EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    let config = VisualConfig::test_default();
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
    let (rows, cursor_pos, had_error) = renderer.build_stream_visual_rows(&stream_blocks);

    assert!(!had_error);
    let (cursor_row, _) = cursor_pos.expect("ordinary selected block has a cursor anchor");
    assert!(
        matches!(rows.get(cursor_row), Some(StreamVisualRow::Content(row))
        if row.text.contains("Leading prose") && row.table_row_role.is_none())
    );
}
