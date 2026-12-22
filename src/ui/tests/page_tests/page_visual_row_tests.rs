use super::*;

#[test]
fn test_page_visual_row_page_header() {
    use crate::core::config::{PageHeaderAlignment, PageHeaderConfig};

    let config = PageHeaderConfig::test_default();
    let rows = PageVisualRow::page_header("My Page".to_string(), &config, 80);

    // test_default config: spacing above=0, no separators, no ASCII art, spacing below=0
    assert_eq!(rows.len(), 1); // Only page text

    // First row should be page text
    assert!(rows[0].is_page_header());
    assert_eq!(rows[0].page_name(), Some("My Page"));
    assert_eq!(rows[0].row_type(), Some(&PageHeaderRow::PageText));
    assert_eq!(rows[0].text(), "My Page");
    assert_eq!(rows[0].alignment(), Some(&PageHeaderAlignment::Left));
}

#[test]
fn test_page_visual_row_with_separators() {
    use crate::core::config::PageHeaderConfig;

    let mut config = PageHeaderConfig::test_default();
    config.separator_above = true;
    config.separator_below = true;
    config.spacing.above = 0;
    config.spacing.below = 0;

    let rows = PageVisualRow::page_header("Test".to_string(), &config, 80);

    // Should have: separator above + page text + separator below
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].row_type(), Some(&PageHeaderRow::Separator));
    assert_eq!(rows[0].text(), "─".repeat(80));
    assert_eq!(rows[1].row_type(), Some(&PageHeaderRow::PageText));
    assert_eq!(rows[1].text(), "Test");
    assert_eq!(rows[2].row_type(), Some(&PageHeaderRow::Separator));
}

#[test]
fn test_page_visual_row_content() {
    let block_id = crate::core::document::BlockId::new();
    let visual_row = VisualRow {
        block_id,
        line_index: 0,
        text: "Content".into(),
        depth: 0,
        spans: Vec::new(),
        code_block_role: None,
        code_block_language: None,
        code_line_number: None,
        code_total_lines: None,
        table_row_role: None,
        inline_images: Vec::new(),
        kind: VisualRowKind::Content,
        selected: false,
        prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
        parent_focus_connector: Default::default(),
        quote_kind: Default::default(),
        task_table: None,
    };

    let row = PageVisualRow::content(visual_row);

    assert!(!row.is_page_header());
    assert_eq!(row.block_id(), Some(block_id));
    assert_eq!(row.text(), "Content");
    assert_eq!(row.page_name(), None);
}

#[test]
fn test_page_visual_row_selected() {
    let block_id = crate::core::document::BlockId::new();
    let visual_row = VisualRow {
        block_id,
        line_index: 0,
        text: "Selected".into(),
        depth: 0,
        spans: Vec::new(),
        code_block_role: None,
        code_block_language: None,
        code_line_number: None,
        code_total_lines: None,
        table_row_role: None,
        inline_images: Vec::new(),
        kind: VisualRowKind::Content,
        selected: true,
        prefix: crate::ui::renderer::BlockPrefix::for_block(false, &Default::default()),
        parent_focus_connector: Default::default(),
        quote_kind: Default::default(),
        task_table: None,
    };

    let row = PageVisualRow::content(visual_row);
    assert!(row.is_selected());
}
