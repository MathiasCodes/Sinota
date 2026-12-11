use super::*;

const ICON_GAP: &str = "\u{00A0}";

#[test]
fn test_heading_text_styling_bold_and_color() {
    use crate::core::config::{
        HeadingColor, HeadingConfig, HeadingLevelsConfig, SeparatorConfig, VisualConfig,
    };
    use ratatui::style::{Color, Modifier};

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let block_h1 = doc.create_block_with_text("# Heading 1");
    doc.add_root_block_to_page(&page_key, block_h1);

    let block_h2 = doc.create_block_with_text("## Heading 2");
    doc.add_root_block_to_page(&page_key, block_h2);

    // Create custom config with specific styling
    let mut config = VisualConfig::test_default();
    config.heading = HeadingLevelsConfig {
        h1: HeadingConfig {
            above: 0,
            below: 0,
            bold: true,
            italic: false,
            color: HeadingColor::Rgb(100, 150, 255),
            separator_above: SeparatorConfig::default(),
            separator_below: SeparatorConfig::default(),
        },
        h2: HeadingConfig {
            above: 0,
            below: 0,
            bold: false,
            italic: true,
            color: HeadingColor::Named(Color::Green),
            separator_above: SeparatorConfig::default(),
            separator_below: SeparatorConfig::default(),
        },
        h3: HeadingConfig::default(),
        h4: HeadingConfig::default(),
    };

    let cursor = Cursor::new(block_h1, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block_h1);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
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

    let (rows, _) = renderer.build_visual_rows(None);

    // Find H1 row and check styling
    let h1_row = rows
        .iter()
        .find(|r| r.block_id == block_h1 && r.kind == VisualRowKind::Content)
        .unwrap();
    assert!(!h1_row.spans.is_empty(), "H1 should have style spans");

    // Check that H1 has bold modifier and RGB color
    let h1_span = &h1_row.spans[0];
    assert!(
        h1_span.style.add_modifier.contains(Modifier::BOLD),
        "H1 should be bold"
    );
    assert_eq!(
        h1_span.style.fg,
        Some(Color::Rgb(100, 150, 255)),
        "H1 should have RGB color"
    );

    // Find H2 row and check styling
    let h2_row = rows
        .iter()
        .find(|r| r.block_id == block_h2 && r.kind == VisualRowKind::Content)
        .unwrap();
    assert!(!h2_row.spans.is_empty(), "H2 should have style spans");

    // Check that H2 has italic modifier and green color
    let h2_span = &h2_row.spans[0];
    assert!(
        h2_span.style.add_modifier.contains(Modifier::ITALIC),
        "H2 should be italic"
    );
    assert_eq!(
        h2_span.style.fg,
        Some(Color::Green),
        "H2 should have green color"
    );
}

#[test]
fn test_heading_style_applies_only_to_first_logical_line() {
    use ratatui::style::{Color, Modifier};

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let focused_block = doc.create_block_with_text("Focus");
    let heading_block = doc.create_block_with_text("# Heading line\nSecond line");
    doc.add_root_block_to_page(&page_key, focused_block);
    doc.add_root_block_to_page(&page_key, heading_block);

    let cursor = Cursor::new(focused_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focused_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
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

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);

    let first_line = rows
        .iter()
        .find(|r| {
            r.block_id == heading_block && r.kind == VisualRowKind::Content && r.line_index == 0
        })
        .expect("first heading line row missing");
    let second_line = rows
        .iter()
        .find(|r| {
            r.block_id == heading_block && r.kind == VisualRowKind::Content && r.line_index == 1
        })
        .expect("second logical line row missing");

    assert_eq!(first_line.text, "Heading line");
    assert_eq!(second_line.text, "Second line");

    assert!(first_line.spans.iter().any(|s| {
        s.style.add_modifier.contains(Modifier::BOLD)
            && s.style.fg == Some(Color::Rgb(100, 150, 255))
    }));
    assert!(
        second_line.spans.is_empty(),
        "second logical line should not inherit heading text style"
    );
}

#[test]
fn test_heading_line_page_link_is_blue_without_underline() {
    use ratatui::style::{Color, Modifier};

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let focused_block = doc.create_block_with_text("Focus");
    let heading_block = doc.create_block_with_text("# [[Target]] title");
    doc.add_root_block_to_page(&page_key, focused_block);
    doc.add_root_block_to_page(&page_key, heading_block);

    let cursor = Cursor::new(focused_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focused_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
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

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);

    let row = rows
        .iter()
        .find(|r| {
            r.block_id == heading_block && r.kind == VisualRowKind::Content && r.line_index == 0
        })
        .expect("heading row missing");

    assert_eq!(row.text, "Target title");
    let link_span = row
        .spans
        .iter()
        .find(|s| s.style.fg == Some(Color::Blue))
        .expect("page link span missing");

    assert!(
        !link_span.style.add_modifier.contains(Modifier::UNDERLINED),
        "page links should be rendered without underline by default"
    );
}

#[test]
fn test_task_status_keyword_stays_visible_in_focused_and_non_focused_modes() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let focus_block = doc.create_block_with_text("Focus");
    let task_block = doc.create_block_with_text("TODO Write release notes");
    doc.add_root_block_to_page(&page_key, focus_block);
    doc.add_root_block_to_page(&page_key, task_block);

    let config = VisualConfig::default();
    let link_index = crate::core::index::LinkIndex::new();

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focus_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor: Cursor::new(focus_block, 0),
        char_selection: None,
    };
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
    let (rows, _) = renderer.build_visual_rows(None);
    let non_focused_row = rows
        .iter()
        .find(|r| r.block_id == task_block && r.kind == VisualRowKind::Content)
        .expect("non-focused task row missing");
    assert_eq!(non_focused_row.text, "TODO Write release notes");

    let mut wrap_cache2 = WrapCache::new();
    let mut viewport2 = Viewport::default();
    viewport2.set_focus(task_block);
    let mut format_cache2 = FormatCache::new();
    let mut highlight_cache2 = SyntaxHighlightCache::new();
    let editor_mode2 = EditorMode::Edit {
        cursor: Cursor::new(task_block, 0),
        char_selection: None,
    };
    let mut renderer2 = ViewportRenderer::new(
        &doc,
        &editor_mode2,
        &mut wrap_cache2,
        &mut format_cache2,
        &mut highlight_cache2,
        &mut viewport2,
        80,
        &config,
        &link_index,
    );
    let (rows2, _) = renderer2.build_visual_rows(None);
    let focused_row = rows2
        .iter()
        .find(|r| r.block_id == task_block && r.kind == VisualRowKind::Content)
        .expect("focused task row missing");
    assert_eq!(focused_row.text, "TODO Write release notes");
}

#[test]
fn test_custom_link_styles_apply_to_rendered_spans() {
    use ratatui::style::{Color, Modifier};

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let focus_block = doc.create_block_with_text("Focus");
    let page_link_block = doc.create_block_with_text("See [[Target Page]]");
    let block_ref_block =
        doc.create_block_with_text(format!("Ref (({}))", BlockId::new()).as_str());
    let http_link_block = doc.create_block_with_text("Visit https://example.com");

    doc.add_root_block_to_page(&page_key, focus_block);
    doc.add_root_block_to_page(&page_key, page_link_block);
    doc.add_root_block_to_page(&page_key, block_ref_block);
    doc.add_root_block_to_page(&page_key, http_link_block);

    let mut config = VisualConfig::test_default();
    config.links.page.color = Color::Rgb(120, 80, 200);
    config.links.page.bold = true;
    config.links.block_ref.color = Color::Rgb(200, 120, 80);
    config.links.block_ref.italic = false;
    config.links.block_ref.underlined = true;
    config.links.external.color = Color::Rgb(80, 160, 220);
    config.links.external.bold = true;
    config.links.external.underlined = false;

    let cursor = Cursor::new(focus_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focus_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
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

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);

    let page_row = rows
        .iter()
        .find(|r| r.block_id == page_link_block && r.kind == VisualRowKind::Content)
        .expect("page link row missing");
    let page_span = page_row
        .spans
        .iter()
        .find(|s| s.style.fg == Some(Color::Rgb(120, 80, 200)))
        .expect("page link span missing");
    assert!(page_span.style.add_modifier.contains(Modifier::BOLD));

    let block_ref_row = rows
        .iter()
        .find(|r| r.block_id == block_ref_block && r.kind == VisualRowKind::Content)
        .expect("block ref row missing");
    let block_ref_span = block_ref_row
        .spans
        .iter()
        .find(|s| s.style.fg == Some(Color::Rgb(200, 120, 80)))
        .expect("block ref span missing");
    assert!(!block_ref_span.style.add_modifier.contains(Modifier::ITALIC));
    assert!(
        block_ref_span
            .style
            .add_modifier
            .contains(Modifier::UNDERLINED)
    );

    let http_row = rows
        .iter()
        .find(|r| r.block_id == http_link_block && r.kind == VisualRowKind::Content)
        .expect("http link row missing");
    let http_span = http_row
        .spans
        .iter()
        .find(|s| s.style.fg == Some(Color::Rgb(80, 160, 220)))
        .expect("http link span missing");
    assert!(http_span.style.add_modifier.contains(Modifier::BOLD));
    assert!(!http_span.style.add_modifier.contains(Modifier::UNDERLINED));
}

#[test]
fn test_video_macro_uses_configured_symbol_in_non_focused_rendering() {
    use ratatui::style::Color;

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let focus_block = doc.create_block_with_text("Focus");
    let video_block =
        doc.create_block_with_text("Demo video: {{video https://www.youtube.com/watch?v=demo}}");
    doc.add_root_block_to_page(&page_key, focus_block);
    doc.add_root_block_to_page(&page_key, video_block);

    let mut config = VisualConfig::test_default();
    config.video_embed_symbol = "🎥".to_string();
    config.links.external.color = Color::Rgb(80, 160, 220);

    let cursor = Cursor::new(focus_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focus_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        120,
        &config,
        &link_index,
    );

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);

    let row = rows
        .iter()
        .find(|r| r.block_id == video_block && r.kind == VisualRowKind::Content)
        .expect("video macro row missing");
    assert_eq!(
        row.text,
        format!("Demo video: 🎥{ICON_GAP}https://www.youtube.com/watch?v=demo")
    );
    assert!(
        row.spans
            .iter()
            .any(|s| s.style.fg == Some(Color::Rgb(80, 160, 220)))
    );
}

#[test]
fn test_markdown_block_ref_alias_uses_block_ref_style_in_non_focused_rendering() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let target = doc.create_block_with_text("Referenced block");
    doc.add_root_block_to_page(&page_key, target);

    let focus_block = doc.create_block_with_text("Focus");
    doc.add_root_block_to_page(&page_key, focus_block);

    let alias_block = doc.create_block_with_text(&format!("See [Alias]((({target})))"));
    doc.add_root_block_to_page(&page_key, alias_block);

    let mut config = VisualConfig::default();
    config.links.block_ref.color = Color::Rgb(210, 90, 120);
    config.links.block_ref.bold = true;
    config.links.block_ref.italic = false;
    config.links.block_ref.underlined = true;

    let cursor = Cursor::new(focus_block, 0);
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let mut viewport = Viewport::default();
    viewport.set_focus(focus_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut wrap_cache = WrapCache::new();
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

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);

    let row = rows
        .iter()
        .find(|r| r.block_id == alias_block && r.kind == VisualRowKind::Content)
        .expect("alias block row missing");
    assert_eq!(row.text, "See Alias");

    let span = row
        .spans
        .iter()
        .find(|s| s.style.fg == Some(Color::Rgb(210, 90, 120)))
        .expect("block-ref alias span missing");
    assert!(span.style.add_modifier.contains(Modifier::BOLD));
    assert!(span.style.add_modifier.contains(Modifier::UNDERLINED));
    assert!(!span.style.add_modifier.contains(Modifier::ITALIC));
}

#[test]
fn test_known_video_host_links_use_video_symbol_in_non_focused_rendering() {
    use ratatui::style::Color;

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let focus_block = doc.create_block_with_text("Focus");
    let bare_video_block = doc.create_block_with_text("Watch https://youtu.be/demo later");
    let markdown_video_block =
        doc.create_block_with_text("Clip [Demo](https://www.youtube.com/watch?v=demo) now");
    let plain_http_block = doc.create_block_with_text("Docs https://example.com later");
    doc.add_root_block_to_page(&page_key, focus_block);
    doc.add_root_block_to_page(&page_key, bare_video_block);
    doc.add_root_block_to_page(&page_key, markdown_video_block);
    doc.add_root_block_to_page(&page_key, plain_http_block);

    let mut config = VisualConfig::test_default();
    config.video_embed_symbol = "🎥".to_string();
    config.links.external.color = Color::Rgb(80, 160, 220);

    let cursor = Cursor::new(focus_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focus_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        120,
        &config,
        &link_index,
    );

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);

    let bare_row = rows
        .iter()
        .find(|r| r.block_id == bare_video_block && r.kind == VisualRowKind::Content)
        .expect("bare video row missing");
    assert_eq!(
        bare_row.text,
        format!("Watch 🎥{ICON_GAP}https://youtu.be/demo later")
    );

    let markdown_row = rows
        .iter()
        .find(|r| r.block_id == markdown_video_block && r.kind == VisualRowKind::Content)
        .expect("markdown video row missing");
    assert_eq!(markdown_row.text, format!("Clip 🎥{ICON_GAP}Demo now"));

    let plain_http_row = rows
        .iter()
        .find(|r| r.block_id == plain_http_block && r.kind == VisualRowKind::Content)
        .expect("plain http row missing");
    assert_eq!(
        plain_http_row.text,
        format!("Docs 🌐{ICON_GAP}https://example.com later")
    );
}

#[test]
fn test_custom_tag_styles_apply_to_rendered_spans() {
    use ratatui::style::{Color, Modifier};

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let focus_block = doc.create_block_with_text("Focus");
    let tag_block = doc.create_block_with_text("Track #ReleaseSoon closely");
    doc.add_root_block_to_page(&page_key, focus_block);
    doc.add_root_block_to_page(&page_key, tag_block);

    let mut config = VisualConfig::test_default();
    config.tags.color = Color::Rgb(130, 190, 255);
    config.tags.bold = false;
    config.tags.italic = true;
    config.tags.underlined = true;

    let cursor = Cursor::new(focus_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focus_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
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

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);

    let tag_row = rows
        .iter()
        .find(|r| r.block_id == tag_block && r.kind == VisualRowKind::Content)
        .expect("tag row missing");
    let tag_span = tag_row
        .spans
        .iter()
        .find(|s| s.style.fg == Some(Color::Rgb(130, 190, 255)))
        .expect("tag span missing");

    assert!(!tag_span.style.add_modifier.contains(Modifier::BOLD));
    assert!(tag_span.style.add_modifier.contains(Modifier::ITALIC));
    assert!(tag_span.style.add_modifier.contains(Modifier::UNDERLINED));
}

#[test]
fn test_task_status_styles_apply_keyword_and_task_text() {
    use crate::core::config::TaskStatusColor;

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let focus_block = doc.create_block_with_text("Focus");
    let task_block = doc.create_block_with_text("TODO Ship feature");
    doc.add_root_block_to_page(&page_key, focus_block);
    doc.add_root_block_to_page(&page_key, task_block);

    let mut config = VisualConfig::default();
    config.task_status.todo.keyword_bold = true;
    config.task_status.todo.keyword_italic = true;
    config.task_status.todo.keyword_dim = true;
    config.task_status.todo.keyword_color = TaskStatusColor::Named(Color::Red);
    config.task_status.todo.text_color = TaskStatusColor::Named(Color::Green);

    let cursor = Cursor::new(focus_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focus_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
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

    let (rows, _) = renderer.build_visual_rows(None);
    let task_row = rows
        .iter()
        .find(|r| r.block_id == task_block && r.kind == VisualRowKind::Content)
        .expect("task row missing");

    let keyword_span = task_row
        .spans
        .iter()
        .find(|s| s.start == 0 && s.end == 4)
        .expect("keyword span missing");
    assert_eq!(keyword_span.style.fg, Some(Color::Red));
    assert!(keyword_span.style.add_modifier.contains(Modifier::BOLD));
    assert!(keyword_span.style.add_modifier.contains(Modifier::ITALIC));
    assert!(keyword_span.style.add_modifier.contains(Modifier::DIM));

    let text_span = task_row
        .spans
        .iter()
        .find(|s| s.start == 5 && s.end == "TODO Ship feature".len())
        .expect("task text span missing");
    assert_eq!(text_span.style.fg, Some(Color::Green));
}

#[test]
fn test_task_status_style_changes_do_not_affect_wrap_geometry() {
    use crate::core::config::TaskStatusColor;

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let focus_block = doc.create_block_with_text("Focus");
    let task_block =
        doc.create_block_with_text("TODO Very long task text that should wrap over multiple lines");
    doc.add_root_block_to_page(&page_key, focus_block);
    doc.add_root_block_to_page(&page_key, task_block);

    let mut config_a = VisualConfig::default();
    config_a.task_status.todo.keyword_color = TaskStatusColor::Named(Color::Yellow);
    config_a.task_status.todo.text_color = TaskStatusColor::Default;

    let mut config_b = VisualConfig::default();
    config_b.task_status.todo.keyword_bold = true;
    config_b.task_status.todo.keyword_italic = true;
    config_b.task_status.todo.keyword_dim = true;
    config_b.task_status.todo.keyword_color = TaskStatusColor::Named(Color::LightMagenta);
    config_b.task_status.todo.text_color = TaskStatusColor::Named(Color::Gray);

    let link_index = crate::core::index::LinkIndex::new();

    let mut wrap_cache_a = WrapCache::new();
    let mut viewport_a = Viewport::default();
    viewport_a.set_focus(focus_block);
    let mut format_cache_a = FormatCache::new();
    let mut highlight_cache_a = SyntaxHighlightCache::new();
    let editor_mode_a = EditorMode::Edit {
        cursor: Cursor::new(focus_block, 0),
        char_selection: None,
    };
    let mut renderer_a = ViewportRenderer::new(
        &doc,
        &editor_mode_a,
        &mut wrap_cache_a,
        &mut format_cache_a,
        &mut highlight_cache_a,
        &mut viewport_a,
        18,
        &config_a,
        &link_index,
    );
    let (rows_a, _) = renderer_a.build_visual_rows(None);
    let task_rows_a: Vec<_> = rows_a
        .iter()
        .filter(|r| r.block_id == task_block && r.kind == VisualRowKind::Content)
        .map(|r| (r.line_index, r.text.to_string()))
        .collect();

    let mut wrap_cache_b = WrapCache::new();
    let mut viewport_b = Viewport::default();
    viewport_b.set_focus(focus_block);
    let mut format_cache_b = FormatCache::new();
    let mut highlight_cache_b = SyntaxHighlightCache::new();
    let editor_mode_b = EditorMode::Edit {
        cursor: Cursor::new(focus_block, 0),
        char_selection: None,
    };
    let mut renderer_b = ViewportRenderer::new(
        &doc,
        &editor_mode_b,
        &mut wrap_cache_b,
        &mut format_cache_b,
        &mut highlight_cache_b,
        &mut viewport_b,
        18,
        &config_b,
        &link_index,
    );
    let (rows_b, _) = renderer_b.build_visual_rows(None);
    let task_rows_b: Vec<_> = rows_b
        .iter()
        .filter(|r| r.block_id == task_block && r.kind == VisualRowKind::Content)
        .map(|r| (r.line_index, r.text.to_string()))
        .collect();

    assert_eq!(task_rows_a, task_rows_b);
}

#[test]
fn test_heading_separator_rendering_with_color() {
    use crate::core::config::{
        HeadingColor, HeadingConfig, HeadingLevelsConfig, SeparatorConfig, SeparatorWidth,
        VisualConfig,
    };
    use ratatui::style::Color;

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let block = doc.create_block_with_text("# Test Heading");
    doc.add_root_block_to_page(&page_key, block);

    // Create config with separators enabled
    let mut config = VisualConfig::test_default();
    config.heading = HeadingLevelsConfig {
        h1: HeadingConfig {
            above: 0,
            below: 0,
            bold: true,
            italic: false,
            color: HeadingColor::Rgb(100, 150, 255),
            separator_above: SeparatorConfig {
                enabled: true,
                char: '=',
                color: Some(HeadingColor::Named(Color::Gray)),
                width: SeparatorWidth::Full,
            },
            separator_below: SeparatorConfig {
                enabled: true,
                char: '-',
                color: Some(HeadingColor::Rgb(100, 150, 255)),
                width: SeparatorWidth::Text,
            },
        },
        h2: HeadingConfig::default(),
        h3: HeadingConfig::default(),
        h4: HeadingConfig::default(),
    };

    let cursor = Cursor::new(block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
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

    let (rows, _) = renderer.build_visual_rows(None);

    // Find separator rows
    let separator_rows: Vec<_> = rows
        .iter()
        .filter(|r| r.kind == VisualRowKind::HeadingSeparator)
        .collect();

    // Should have 2 separators (above and below)
    // Note: separator_above is suppressed for first block, so we only get separator_below
    assert_eq!(
        separator_rows.len(),
        1,
        "Should have 1 separator (below only, above suppressed for first block)"
    );

    // Check separator_below
    let sep_below = separator_rows[0];
    assert!(
        sep_below.text.contains('-'),
        "Separator below should use '-' char"
    );
    assert!(
        !sep_below.spans.is_empty(),
        "Separator should have color span"
    );
    assert_eq!(
        sep_below.spans[0].style.fg,
        Some(Color::Rgb(100, 150, 255)),
        "Separator below should have RGB color"
    );
}

#[test]
fn test_horizontal_rule_renders_as_separator_in_non_focused_display_mode() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let rule_block = doc.create_block_with_text("---");
    let focus_block = doc.create_block_with_text("Focused");
    doc.add_root_block_to_page(&page_key, rule_block);
    doc.add_root_block_to_page(&page_key, focus_block);

    let mut config = VisualConfig::test_default();
    config.horizontal_rule.color = crate::core::config::HorizontalRuleColor::Named(Color::Red);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focus_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor: Cursor::new(focus_block, 0),
        char_selection: None,
    };
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (rows, _) = renderer.build_visual_rows(None);
    let rule_row = rows
        .iter()
        .find(|row| row.block_id == rule_block)
        .expect("horizontal rule row expected");

    assert_eq!(rule_row.kind, VisualRowKind::HeadingSeparator);
    assert_eq!(rule_row.text, "─".repeat(40));
    assert_eq!(rule_row.spans.len(), 1);
    assert_eq!(rule_row.spans[0].style.fg, Some(Color::Red));
}

#[test]
fn test_horizontal_rule_keeps_raw_text_when_focused() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let rule_block = doc.create_block_with_text("---");
    doc.add_root_block_to_page(&page_key, rule_block);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(rule_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor: Cursor::new(rule_block, 3),
        char_selection: None,
    };
    let config = VisualConfig::test_default();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (rows, _) = renderer.build_visual_rows(None);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].kind, VisualRowKind::Content);
    assert_eq!(rows[0].text, "---");
}

#[test]
fn test_heading_spacing_order_with_separators() {
    use crate::core::config::{
        HeadingConfig, HeadingLevelsConfig, SeparatorConfig, SeparatorWidth, VisualConfig,
    };

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    // Create two blocks to avoid first-block suppression
    let block1 = doc.create_block_with_text("First block");
    doc.add_root_block_to_page(&page_key, block1);

    let block2 = doc.create_block_with_text("# Heading");
    doc.add_root_block_to_page(&page_key, block2);

    // Create config with spacing and separators
    let mut config = VisualConfig::test_default();
    config.heading = HeadingLevelsConfig {
        h1: HeadingConfig {
            above: 2,
            below: 1,
            bold: true,
            italic: false,
            color: crate::core::config::HeadingColor::Default,
            separator_above: SeparatorConfig {
                enabled: true,
                char: '=',
                color: None,
                width: SeparatorWidth::Full,
            },
            separator_below: SeparatorConfig {
                enabled: true,
                char: '-',
                color: None,
                width: SeparatorWidth::Full,
            },
        },
        h2: HeadingConfig::default(),
        h3: HeadingConfig::default(),
        h4: HeadingConfig::default(),
    };

    let cursor = Cursor::new(block1, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(block1);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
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

    let (rows, _) = renderer.build_visual_rows(None);

    // Find rows for block2 (heading)
    let block2_rows: Vec<_> = rows.iter().filter(|r| r.block_id == block2).collect();

    // Expected order: spacing above (2) → separator above (1) → heading text (1) → separator below (1) → spacing below (1)
    // Total: 6 rows
    assert_eq!(
        block2_rows.len(),
        6,
        "Should have 6 rows for heading with spacing and separators"
    );

    // Verify order
    assert_eq!(
        block2_rows[0].kind,
        VisualRowKind::Spacing,
        "Row 0 should be spacing above"
    );
    assert_eq!(
        block2_rows[1].kind,
        VisualRowKind::Spacing,
        "Row 1 should be spacing above"
    );
    assert_eq!(
        block2_rows[2].kind,
        VisualRowKind::HeadingSeparator,
        "Row 2 should be separator above"
    );
    assert_eq!(
        block2_rows[3].kind,
        VisualRowKind::Content,
        "Row 3 should be heading text"
    );
    assert_eq!(
        block2_rows[4].kind,
        VisualRowKind::HeadingSeparator,
        "Row 4 should be separator below"
    );
    assert_eq!(
        block2_rows[5].kind,
        VisualRowKind::Spacing,
        "Row 5 should be spacing below"
    );
}

#[test]
fn test_inline_image_rows_are_reserved_when_backend_is_active() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let focused_block = doc.create_block_with_text("Focus");
    let image_block = doc.create_block_with_text("Before\n![Alt](assets/logo.png)\nAfter");
    doc.add_root_block_to_page(&page_key, focused_block);
    doc.add_root_block_to_page(&page_key, image_block);

    let cursor = Cursor::new(focused_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focused_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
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
    renderer.set_inline_images_active(true);

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);

    let image_block_rows: Vec<_> = rows
        .iter()
        .filter(|row| row.block_id == image_block)
        .collect();
    let placeholder_count = image_block_rows
        .iter()
        .filter(|row| row.kind == VisualRowKind::ImagePlaceholder)
        .count();
    assert!(
        placeholder_count >= 1,
        "image should reserve at least one placeholder row, got {placeholder_count}"
    );

    let first_placeholder_idx = image_block_rows
        .iter()
        .position(|row| row.kind == VisualRowKind::ImagePlaceholder)
        .expect("expected image placeholder rows");
    let after_row_idx = image_block_rows
        .iter()
        .position(|row| row.kind == VisualRowKind::Content && row.text.contains("After"))
        .expect("expected content row after image");
    assert!(
        first_placeholder_idx < after_row_idx,
        "placeholder rows should reserve layout before following text"
    );
}

#[test]
fn test_inline_image_placeholder_height_matches_fitted_image_height() {
    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let assets_dir = temp_dir.path().join("assets");
    std::fs::create_dir_all(&assets_dir).expect("failed to create assets dir");
    let image_path = assets_dir.join("wide.png");
    image::DynamicImage::new_rgba8(400, 100)
        .save(&image_path)
        .expect("failed to write image");

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let focused_block = doc.create_block_with_text("Focus");
    let image_block = doc.create_block_with_text("![Alt](assets/wide.png)\nAfter");
    doc.add_root_block_to_page(&page_key, focused_block);
    doc.add_root_block_to_page(&page_key, image_block);

    let cursor = Cursor::new(focused_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focused_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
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
    renderer.set_inline_images_active(true);
    renderer.set_inline_image_workspace_dir(temp_dir.path());
    renderer.set_inline_image_cell_size((10, 20));
    // Viewport so tall that natural-size fitting wins (image is 40x5 cells).
    renderer.set_inline_image_viewport_size((80, 24));

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);

    let image_block_rows: Vec<_> = rows
        .iter()
        .filter(|row| row.block_id == image_block)
        .collect();
    let placeholder_count = image_block_rows
        .iter()
        .filter(|row| row.kind == VisualRowKind::ImagePlaceholder)
        .count();
    // 400x100 px image / (10,20) cell = (40, 5) cells natural; fits in
    // (80 wrap_width, 18 = floor(24*0.75)) viewport bounds.
    assert_eq!(
        placeholder_count, 5,
        "natural-size image should reserve exactly its cell-equivalent height"
    );

    let first_placeholder = image_block_rows
        .iter()
        .find(|row| row.kind == VisualRowKind::ImagePlaceholder)
        .expect("expected image placeholder row");
    assert_eq!(
        first_placeholder.text.len(),
        40,
        "placeholder width should match natural cell-equivalent width"
    );

    let first_placeholder_idx = image_block_rows
        .iter()
        .position(|row| row.kind == VisualRowKind::ImagePlaceholder)
        .expect("expected image placeholder rows");
    let after_row_idx = image_block_rows
        .iter()
        .position(|row| row.kind == VisualRowKind::Content && row.text.contains("After"))
        .expect("expected content row after image");
    assert_eq!(
        after_row_idx,
        first_placeholder_idx + placeholder_count,
        "following text should start directly below placeholder rows"
    );
}

#[test]
fn test_parent_focus_connector_continues_through_inline_image_placeholder_rows() {
    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let assets_dir = temp_dir.path().join("assets");
    std::fs::create_dir_all(&assets_dir).expect("failed to create assets dir");
    let image_path = assets_dir.join("connector.png");
    image::DynamicImage::new_rgba8(40, 40)
        .save(&image_path)
        .expect("failed to write image");

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let parent = doc.create_block_with_text("Parent");
    let image_block = doc.create_block_with_text("![Alt](assets/connector.png)");
    let focused = doc.create_block_with_text("Focused child");
    doc.add_root_block_to_page(&page_key, parent);
    doc.set_parent(&image_block, Some(parent));
    doc.set_parent(&focused, Some(parent));

    let cursor = Cursor::new(focused, "Focused child".len());
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focused);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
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
    renderer.set_inline_images_active(true);
    renderer.set_inline_image_workspace_dir(temp_dir.path());
    renderer.set_inline_image_cell_size((10, 20));
    renderer.set_inline_image_viewport_size((80, 24));

    let (page_rows, cursor_pos, had_error) = renderer.build_page_visual_rows(None);
    assert!(!had_error);

    let area = Rect::new(0, 0, 80, 24);
    let mut buffer = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    Widget::render(widget, area, &mut buffer);

    let all_lines: Vec<String> = (0..buffer.area().height)
        .map(|y| crate::ui::test_utils::get_buffer_line(&buffer, y))
        .collect();

    assert!(
        all_lines.iter().any(|line| line == "│"),
        "expected connector-only image placeholder row, got {all_lines:?}"
    );
    assert!(
        all_lines
            .iter()
            .any(|line| line.starts_with("╰─• Focused child")),
        "expected focused child corner row after image placeholder, got {all_lines:?}"
    );
}

#[test]
fn test_parent_focus_connector_continues_through_direct_parent_inline_image_placeholder_rows() {
    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let assets_dir = temp_dir.path().join("assets");
    std::fs::create_dir_all(&assets_dir).expect("failed to create assets dir");
    let image_path = assets_dir.join("parent-connector.png");
    image::DynamicImage::new_rgba8(40, 40)
        .save(&image_path)
        .expect("failed to write image");

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let parent = doc.create_block_with_text("Parent\n![Alt](assets/parent-connector.png)");
    let focused = doc.create_block_with_text("Focused child");
    doc.add_root_block_to_page(&page_key, parent);
    doc.set_parent(&focused, Some(parent));

    let cursor = Cursor::new(focused, "Focused child".len());
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focused);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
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
    renderer.set_inline_images_active(true);
    renderer.set_inline_image_workspace_dir(temp_dir.path());
    renderer.set_inline_image_cell_size((10, 20));
    renderer.set_inline_image_viewport_size((80, 24));

    let (page_rows, cursor_pos, had_error) = renderer.build_page_visual_rows(None);
    assert!(!had_error);

    let area = Rect::new(0, 0, 80, 24);
    let mut buffer = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    Widget::render(widget, area, &mut buffer);

    let all_lines: Vec<String> = (0..buffer.area().height)
        .map(|y| crate::ui::test_utils::get_buffer_line(&buffer, y))
        .collect();

    assert!(
        all_lines.iter().any(|line| line == "│"),
        "expected connector-only direct-parent image placeholder row, got {all_lines:?}"
    );
    assert!(
        all_lines
            .iter()
            .any(|line| line.starts_with("╰─• Focused child")),
        "expected focused child corner row after direct-parent image placeholder, got {all_lines:?}"
    );
}

#[test]
fn test_quote_rows_render_with_accent_blank_lines_and_italic_linked_attribution() {
    use ratatui::style::{Color, Modifier};
    use ratatui::{layout::Rect, prelude::Widget};

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let quote = doc.create_block_with_text("> First line\n\nSecond line");
    let attribution = doc.create_block_with_text("-- [[Seneca]]");
    let focus = doc.create_block_with_text("Focus");
    doc.add_root_block_to_page(&page_key, quote);
    doc.set_parent(&attribution, Some(quote));
    doc.add_root_block_to_page(&page_key, focus);

    let cursor = Cursor::new(focus, 0);
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focus);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut config = VisualConfig::test_default();
    config.page_header.enabled = false;
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, had_error) = renderer.build_page_visual_rows(Some(&page_key));
    assert!(!had_error);

    let attribution_row = page_rows
        .iter()
        .find_map(|row| match row {
            PageVisualRow::Content(row) if row.block_id == attribution => Some(row),
            _ => None,
        })
        .expect("missing attribution row");
    assert_eq!(attribution_row.quote_kind, QuoteRowKind::Attribution);
    assert!(
        attribution_row
            .spans
            .iter()
            .any(|span| span.style.fg == Some(Color::Blue)),
        "linked attribution should preserve link styling"
    );

    let area = Rect::new(0, 0, 40, 8);
    let mut buffer = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    Widget::render(widget, area, &mut buffer);

    let line0 = crate::ui::test_utils::get_buffer_line(&buffer, 0);
    let line1 = crate::ui::test_utils::get_buffer_line(&buffer, 1);
    let line2 = crate::ui::test_utils::get_buffer_line(&buffer, 2);
    let line3 = crate::ui::test_utils::get_buffer_line(&buffer, 3);

    assert!(
        line0.starts_with("• │First"),
        "quote line should render as bullet-space-line-text: {line0}"
    );
    assert!(
        !line0.contains("> "),
        "quote marker should be hidden in non-focused rendering: {line0}"
    );
    assert_eq!(line1, "  │", "blank quote line should retain quote accent");
    assert!(
        line2.starts_with("  │Second"),
        "continued quote line should keep accent flush with text: {line2}"
    );
    let dash_x = line3
        .find("— ")
        .expect("expected em dash in rendered attribution");
    assert_eq!(
        dash_x, 9,
        "attribution should render with five extra columns of indent: {line3}"
    );

    let seneca_x = line3
        .chars()
        .position(|ch| ch == 'S')
        .expect("expected author name in rendered attribution") as u16;
    let seneca_cell = &buffer[(seneca_x, 3)];
    assert_eq!(seneca_cell.fg, Color::Blue);
    assert!(
        seneca_cell.modifier.contains(Modifier::ITALIC),
        "linked attribution text should still be italic"
    );
}

#[test]
fn test_quote_http_link_globe_underline_starts_at_link_not_quote_marker() {
    use ratatui::style::Modifier;
    use ratatui::{layout::Rect, prelude::Widget};

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let quote = doc.create_block_with_text("> https://example.com");
    let focus = doc.create_block_with_text("Focus");
    doc.add_root_block_to_page(&page_key, quote);
    doc.add_root_block_to_page(&page_key, focus);

    let editor_mode = EditorMode::Edit {
        cursor: Cursor::new(focus, 0),
        char_selection: None,
    };
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focus);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut config = VisualConfig::test_default();
    config.page_header.enabled = false;
    config.links.external.underlined = true;
    let link_index = crate::core::index::LinkIndex::new();

    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        50,
        &config,
        &link_index,
    );

    let (page_rows, cursor_pos, had_error) = renderer.build_page_visual_rows(Some(&page_key));
    assert!(!had_error);

    let area = Rect::new(0, 0, 50, 4);
    let mut buffer = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
    Widget::render(widget, area, &mut buffer);

    let line0 = crate::ui::test_utils::get_buffer_line(&buffer, 0);
    assert!(
        line0.starts_with(&format!("• │🌐 {ICON_GAP}https://example.com")),
        "quoted http line should render quote accent and globe-prefixed link: {line0}"
    );

    let quote_marker_x = line0.find('│').expect("missing quote marker") as u16;
    let globe_x = line0.find('🌐').expect("missing globe prefix") as u16;
    let http_x = line0.find("https://").expect("missing http text") as u16;

    let quote_marker_cell = &buffer[(quote_marker_x, 0)];
    let globe_cell = &buffer[(globe_x, 0)];
    let http_cell = &buffer[(http_x, 0)];

    assert!(
        !quote_marker_cell.modifier.contains(Modifier::UNDERLINED),
        "quote marker must not be underlined"
    );
    assert!(
        globe_cell.modifier.contains(Modifier::UNDERLINED),
        "globe prefix should be underlined as part of the link span"
    );
    assert!(
        http_cell.modifier.contains(Modifier::UNDERLINED),
        "http text should remain underlined"
    );
}

#[test]
fn test_focused_quote_and_attribution_keep_raw_markers() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let quote = doc.create_block_with_text("> Raw quote");
    let attribution = doc.create_block_with_text("-- [[Seneca]]");
    doc.add_root_block_to_page(&page_key, quote);
    doc.set_parent(&attribution, Some(quote));

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(quote);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut config = VisualConfig::test_default();
    config.page_header.enabled = false;
    let link_index = crate::core::index::LinkIndex::new();

    let editor_mode = EditorMode::Edit {
        cursor: Cursor::new(quote, 0),
        char_selection: None,
    };
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );
    let (rows, _, had_error) = renderer.build_page_visual_rows(Some(&page_key));
    assert!(!had_error);
    let quote_row = rows
        .iter()
        .find_map(|row| match row {
            PageVisualRow::Content(row) if row.block_id == quote => Some(row),
            _ => None,
        })
        .expect("missing focused quote row");
    assert_eq!(quote_row.text, "> Raw quote");

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(attribution);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor: Cursor::new(attribution, 0),
        char_selection: None,
    };
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );
    let (rows, _, had_error) = renderer.build_page_visual_rows(Some(&page_key));
    assert!(!had_error);
    let attribution_row = rows
        .iter()
        .find_map(|row| match row {
            PageVisualRow::Content(row) if row.block_id == attribution => Some(row),
            _ => None,
        })
        .expect("missing focused attribution row");
    assert_eq!(attribution_row.text, "-- [[Seneca]]");
}

#[test]
fn test_select_mode_quote_and_attribution_render_transformed_markers() {
    use ratatui::{layout::Rect, prelude::Widget};

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let quote = doc.create_block_with_text("> Select quote");
    let attribution = doc.create_block_with_text("-- [[Seneca]]");
    doc.add_root_block_to_page(&page_key, quote);
    doc.set_parent(&attribution, Some(quote));

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(attribution);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut config = VisualConfig::test_default();
    config.page_header.enabled = false;
    let link_index = crate::core::index::LinkIndex::new();

    let editor_mode = EditorMode::Select {
        selected_block: Some(attribution),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );
    let (page_rows, cursor_pos, had_error) = renderer.build_page_visual_rows(Some(&page_key));
    assert!(!had_error);

    let area = Rect::new(0, 0, 40, 6);
    let mut buffer = Buffer::empty(area);
    let widget = PageViewportWidget::new(page_rows, cursor_pos, false, &config, 0);
    Widget::render(widget, area, &mut buffer);

    let quote_line = crate::ui::test_utils::get_buffer_line(&buffer, 0);
    let attribution_line = crate::ui::test_utils::get_buffer_line(&buffer, 1);

    assert!(
        quote_line.starts_with("• │Select quote"),
        "select mode should keep quote marker transformed: {quote_line}"
    );
    let dash_x = attribution_line
        .find("— ")
        .expect("expected em dash in select-mode attribution");
    assert_eq!(
        dash_x, 9,
        "select mode should render attribution with extra indent: {attribution_line}"
    );
    assert!(
        !attribution_line.contains("-- "),
        "select mode should not show raw attribution marker: {attribution_line}"
    );
}

#[test]
fn test_journal_select_mode_quote_attribution_renders_em_dash() {
    use crate::core::view_mode::StreamBlock;
    use chrono::NaiveDate;
    use ratatui::{layout::Rect, prelude::Widget};

    let mut doc = Document::new();
    let journal_key = PageKey::from_name("2026-03-22");
    doc.get_or_create_page("2026-03-22".to_string());

    let quote = doc.create_block_with_text("> Journal quote");
    let attribution = doc.create_block_with_text("-- [[Alice]]");
    doc.add_root_block_to_page(&journal_key, quote);
    doc.set_parent(&attribution, Some(quote));

    let stream_blocks = vec![
        StreamBlock::date_header(NaiveDate::from_ymd_opt(2026, 3, 22).unwrap()),
        StreamBlock::content_block(
            quote,
            journal_key.clone(),
            NaiveDate::from_ymd_opt(2026, 3, 22).unwrap(),
        ),
        StreamBlock::content_block(
            attribution,
            journal_key.clone(),
            NaiveDate::from_ymd_opt(2026, 3, 22).unwrap(),
        ),
    ];

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(attribution);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut config = VisualConfig::test_default();
    config.page_header.enabled = false;
    let link_index = crate::core::index::LinkIndex::new();

    let editor_mode = EditorMode::Select {
        selected_block: Some(attribution),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        40,
        &config,
        &link_index,
    );
    let (stream_rows, cursor_pos, had_error) = renderer.build_stream_visual_rows(&stream_blocks);
    assert!(!had_error);

    let area = Rect::new(0, 0, 40, 6);
    let mut buffer = Buffer::empty(area);
    let widget = StreamViewportWidget::new(stream_rows, cursor_pos, false, &config, 0);
    Widget::render(widget, area, &mut buffer);

    let lines: Vec<String> = (0..6)
        .map(|row| crate::ui::test_utils::get_buffer_line(&buffer, row))
        .collect();
    assert!(
        lines.iter().any(|line| line.contains("— Alice")),
        "journal select-mode attribution should render em dash: {lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains("-- ")),
        "journal select-mode attribution should not show raw marker: {lines:?}"
    );
}

#[test]
fn test_inline_image_rows_are_reserved_when_alt_text_is_empty() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let focused_block = doc.create_block_with_text("Focus");
    let image_block = doc.create_block_with_text("![](assets/logo.png)");
    doc.add_root_block_to_page(&page_key, focused_block);
    doc.add_root_block_to_page(&page_key, image_block);

    let cursor = Cursor::new(focused_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focused_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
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
    renderer.set_inline_images_active(true);

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);

    let image_block_rows: Vec<_> = rows
        .iter()
        .filter(|row| row.block_id == image_block)
        .collect();
    let placeholder_count = image_block_rows
        .iter()
        .filter(|row| row.kind == VisualRowKind::ImagePlaceholder)
        .count();
    assert!(
        placeholder_count >= 1,
        "empty-alt images should reserve at least one placeholder row, got {placeholder_count}"
    );
}

#[test]
fn test_empty_alt_image_does_not_emit_blank_content_row_above_placeholder() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let focused_block = doc.create_block_with_text("Focus");
    let image_block = doc.create_block_with_text("![](assets/logo.png)");
    doc.add_root_block_to_page(&page_key, focused_block);
    doc.add_root_block_to_page(&page_key, image_block);

    let cursor = Cursor::new(focused_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focused_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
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
    renderer.set_inline_images_active(true);

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);

    let image_block_rows: Vec<_> = rows
        .iter()
        .filter(|row| row.block_id == image_block)
        .collect();
    assert!(
        !image_block_rows
            .iter()
            .any(|row| row.kind == VisualRowKind::Content && row.text.is_empty()),
        "empty-alt image should not emit an extra empty content row"
    );
    assert_eq!(
        image_block_rows.first().map(|row| row.kind),
        Some(VisualRowKind::ImagePlaceholder),
        "image placeholder should be the first visual row for empty-alt image blocks"
    );
    assert_eq!(
        image_block_rows.first().map(|row| row.line_index),
        Some(0),
        "first empty-alt placeholder row should keep first-line bullet semantics"
    );
}

#[test]
fn test_inline_image_rows_not_reserved_when_backend_is_inactive() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let focused_block = doc.create_block_with_text("Focus");
    let image_block = doc.create_block_with_text("![Alt](assets/logo.png)");
    doc.add_root_block_to_page(&page_key, focused_block);
    doc.add_root_block_to_page(&page_key, image_block);

    let cursor = Cursor::new(focused_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focused_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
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
    renderer.set_inline_images_active(false);

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);
    assert!(
        !rows
            .iter()
            .any(|row| row.kind == VisualRowKind::ImagePlaceholder),
        "no image placeholder rows expected when backend is inactive"
    );
}

#[test]
fn test_focused_image_block_does_not_emit_placeholder_rows() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let image_block = doc.create_block_with_text("![Alt](assets/logo.png)");
    doc.add_root_block_to_page(&page_key, image_block);

    let cursor = Cursor::new(image_block, 2);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(image_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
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
    renderer.set_inline_images_active(true);

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);
    assert!(
        !rows
            .iter()
            .any(|row| row.kind == VisualRowKind::ImagePlaceholder),
        "focused block should keep raw syntax without placeholder rows"
    );
}

#[test]
fn test_wrapped_inline_image_alias_has_one_placeholder_group_after_final_row() {
    use crate::core::view_mode::StreamBlock;
    use crate::ui::inline_images::build_page_render_commands;
    use chrono::NaiveDate;
    use ratatui::layout::Rect;

    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let image_path = temp_dir.path().join("wrapped.png");
    image::DynamicImage::new_rgba8(20, 20)
        .save(&image_path)
        .expect("failed to write image");

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");
    let focused_block = doc.create_block_with_text("Focus");
    let image_block = doc.create_block_with_text(&format!(
        "![wrapped alias text]({})\n![same target]({})",
        image_path.display(),
        image_path.display()
    ));
    doc.add_root_block_to_page(&page_key, focused_block);
    doc.add_root_block_to_page(&page_key, image_block);

    let cursor = Cursor::new(focused_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focused_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let config = VisualConfig::test_default();
    let link_index = crate::core::index::LinkIndex::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        8,
        &config,
        &link_index,
    );
    renderer.set_inline_images_active(true);
    renderer.set_inline_image_workspace_dir(temp_dir.path());
    renderer.set_inline_image_cell_size((10, 10));
    renderer.set_inline_image_viewport_size((8, 8));

    let (page_rows, _, had_error) = renderer.build_page_visual_rows(Some(&page_key));
    assert!(!had_error);
    let (ordinary_rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);
    let ordinary_block_rows: Vec<_> = ordinary_rows
        .iter()
        .filter(|row| row.block_id == image_block)
        .collect();
    let ordinary_placeholder_start = ordinary_block_rows
        .iter()
        .position(|row| row.kind == VisualRowKind::ImagePlaceholder)
        .expect("ordinary rendering should emit the placeholder group");
    assert_eq!(
        ordinary_block_rows
            .iter()
            .filter(|row| row.kind == VisualRowKind::ImagePlaceholder)
            .count(),
        4
    );
    let ordinary_wrapped_alias = ordinary_block_rows[..ordinary_placeholder_start]
        .iter()
        .filter(|row| row.kind == VisualRowKind::Content && !row.text.trim().is_empty())
        .map(|row| row.text.trim())
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(ordinary_wrapped_alias, "wrapped alias text");

    let date = NaiveDate::from_ymd_opt(2026, 10, 7).expect("valid test date");
    let stream_blocks = vec![
        StreamBlock::date_header(date),
        StreamBlock::content_block(image_block, page_key.clone(), date),
    ];
    let (stream_rows, _, had_error) = renderer.build_stream_visual_rows(&stream_blocks);
    assert!(!had_error);
    let stream_block_rows: Vec<_> = stream_rows
        .iter()
        .filter_map(|row| match row {
            crate::ui::tests::renderer_tests::StreamVisualRow::Content(row)
                if row.block_id == image_block =>
            {
                Some(row)
            }
            _ => None,
        })
        .collect();
    let stream_placeholder_start = stream_block_rows
        .iter()
        .position(|row| row.kind == VisualRowKind::ImagePlaceholder)
        .expect("stream rendering should emit the placeholder group");
    assert_eq!(
        stream_block_rows
            .iter()
            .filter(|row| row.kind == VisualRowKind::ImagePlaceholder)
            .count(),
        4
    );
    let stream_wrapped_alias = stream_block_rows[..stream_placeholder_start]
        .iter()
        .filter(|row| row.kind == VisualRowKind::Content && !row.text.trim().is_empty())
        .map(|row| row.text.trim())
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(stream_wrapped_alias, "wrapped alias text");

    let block_rows: Vec<_> = page_rows
        .iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(row) if row.block_id == image_block => Some(row),
            _ => None,
        })
        .collect();
    let first_placeholder = block_rows
        .iter()
        .position(|row| row.kind == VisualRowKind::ImagePlaceholder)
        .expect("first image should emit placeholder rows");
    let wrapped_alias = block_rows[..first_placeholder]
        .iter()
        .filter(|row| row.kind == VisualRowKind::Content && !row.text.trim().is_empty())
        .map(|row| row.text.trim())
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(wrapped_alias, "wrapped alias text");
    let mut resolved_paths = crate::ui::inline_images::ResolvedPathCache::new();
    let commands = build_page_render_commands(
        &page_rows,
        0,
        Rect::new(0, 0, 20, 20),
        &config,
        &doc,
        temp_dir.path(),
        &mut resolved_paths,
    );
    assert_eq!(
        commands.len(),
        2,
        "distinct embeds with the same target should yield separate draw commands"
    );

    let placeholder_indices: Vec<_> = block_rows
        .iter()
        .enumerate()
        .filter(|(_, row)| row.kind == VisualRowKind::ImagePlaceholder)
        .map(|(index, _)| index)
        .collect();
    assert_eq!(placeholder_indices.len(), 4);
    assert_eq!(
        block_rows[placeholder_indices[0]].inline_images[0].group_row_offset,
        0
    );
    assert_eq!(
        block_rows[placeholder_indices[1]].inline_images[0].group_row_offset,
        1
    );
    assert_eq!(
        block_rows[placeholder_indices[2]].inline_images[0].group_row_offset,
        0
    );
    assert_eq!(
        block_rows[placeholder_indices[3]].inline_images[0].group_row_offset,
        1
    );
}

#[test]
fn test_adjacent_same_target_images_in_one_block_keep_separate_draw_commands() {
    use crate::ui::inline_images::build_page_render_commands;
    use ratatui::layout::Rect;

    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let image_path = temp_dir.path().join("adjacent.png");
    image::DynamicImage::new_rgba8(20, 20)
        .save(&image_path)
        .expect("failed to write image");

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");
    let focused_block = doc.create_block_with_text("Focus");
    let image_block =
        doc.create_block_with_text(&format!("![one]({0})![two]({0})", image_path.display()));
    doc.add_root_block_to_page(&page_key, focused_block);
    doc.add_root_block_to_page(&page_key, image_block);

    let cursor = Cursor::new(focused_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focused_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let config = VisualConfig::test_default();
    let link_index = crate::core::index::LinkIndex::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        8,
        &config,
        &link_index,
    );
    renderer.set_inline_images_active(true);
    renderer.set_inline_image_workspace_dir(temp_dir.path());
    renderer.set_inline_image_cell_size((10, 10));
    renderer.set_inline_image_viewport_size((8, 8));

    let (page_rows, _, had_error) = renderer.build_page_visual_rows(Some(&page_key));
    assert!(!had_error);
    let block_rows: Vec<_> = page_rows
        .iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(row) if row.block_id == image_block => Some(row),
            _ => None,
        })
        .collect();
    let placeholder_rows: Vec<_> = block_rows
        .iter()
        .filter(|row| row.kind == VisualRowKind::ImagePlaceholder)
        .collect();
    assert_eq!(
        placeholder_rows.len(),
        4,
        "each 2-row image needs its own group"
    );
    assert_eq!(
        placeholder_rows
            .iter()
            .map(|row| row.inline_images[0].group_row_offset)
            .collect::<Vec<_>>(),
        [0, 1, 0, 1],
        "second embed must start a distinct placeholder group"
    );

    let mut resolved_paths = crate::ui::inline_images::ResolvedPathCache::new();
    let commands = build_page_render_commands(
        &page_rows,
        0,
        Rect::new(0, 0, 20, 20),
        &config,
        &doc,
        temp_dir.path(),
        &mut resolved_paths,
    );
    assert_eq!(
        commands.len(),
        2,
        "each same-target embed needs a draw command"
    );
}

#[test]
fn test_wrapped_alias_with_trimmed_trailing_space_keeps_image_after_alias() {
    use crate::ui::inline_images::build_page_render_commands;
    use ratatui::layout::Rect;

    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let image_path = temp_dir.path().join("trailing-space.png");
    image::DynamicImage::new_rgba8(20, 20)
        .save(&image_path)
        .expect("failed to write image");

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");
    let focused_block = doc.create_block_with_text("Focus");
    let image_block =
        doc.create_block_with_text(&format!("![wrapped alias ]({})next", image_path.display()));
    doc.add_root_block_to_page(&page_key, focused_block);
    doc.add_root_block_to_page(&page_key, image_block);

    let cursor = Cursor::new(focused_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focused_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let config = VisualConfig::test_default();
    let link_index = crate::core::index::LinkIndex::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let mut renderer = ViewportRenderer::new(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        8,
        &config,
        &link_index,
    );
    renderer.set_inline_images_active(true);
    renderer.set_inline_image_workspace_dir(temp_dir.path());
    renderer.set_inline_image_cell_size((10, 10));
    renderer.set_inline_image_viewport_size((8, 8));

    let (page_rows, _, had_error) = renderer.build_page_visual_rows(Some(&page_key));
    assert!(!had_error);
    let mut resolved_paths = crate::ui::inline_images::ResolvedPathCache::new();
    let commands = build_page_render_commands(
        &page_rows,
        0,
        Rect::new(0, 0, 20, 20),
        &config,
        &doc,
        temp_dir.path(),
        &mut resolved_paths,
    );
    assert_eq!(
        commands.len(),
        1,
        "trimmed whitespace must not lose the image"
    );

    let block_rows: Vec<_> = page_rows
        .iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(row) if row.block_id == image_block => Some(row),
            _ => None,
        })
        .collect();
    let alias_end = block_rows
        .iter()
        .rposition(|row| row.kind == VisualRowKind::Content && row.text.contains("alias"))
        .expect("visible alias row should remain present");
    let next_row = block_rows
        .iter()
        .position(|row| row.kind == VisualRowKind::Content && row.text.contains("next"))
        .expect("following text should remain present");
    let placeholder_start = block_rows
        .iter()
        .position(|row| row.kind == VisualRowKind::ImagePlaceholder)
        .expect("image should reserve its placeholder group");
    assert_eq!(
        block_rows
            .iter()
            .filter(|row| row.kind == VisualRowKind::ImagePlaceholder)
            .count(),
        2
    );
    assert!(placeholder_start > alias_end);
    assert!(placeholder_start < next_row);
}

#[test]
fn test_inline_image_placeholder_builds_single_draw_command() {
    use crate::ui::inline_images::build_page_render_commands;
    use ratatui::layout::Rect;
    use std::path::Path;

    let temp_path = std::env::temp_dir().join(format!(
        "sinota-imr3-{}.png",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock before unix epoch")
            .as_nanos()
    ));
    std::fs::write(&temp_path, b"stub").expect("failed to create temp image file");

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let focused_block = doc.create_block_with_text("Focus");
    let image_block =
        doc.create_block_with_text(&format!("![image]({})\nAfter", temp_path.to_string_lossy()));
    doc.add_root_block_to_page(&page_key, focused_block);
    doc.add_root_block_to_page(&page_key, image_block);

    let cursor = Cursor::new(focused_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focused_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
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
    renderer.set_inline_images_active(true);

    let (page_rows, _cursor_pos, had_error) = renderer.build_page_visual_rows(Some(&page_key));
    assert!(!had_error);

    let mut rpc = crate::ui::inline_images::ResolvedPathCache::new();
    let commands = build_page_render_commands(
        &page_rows,
        0,
        Rect::new(0, 0, 100, 30),
        &config,
        &doc,
        Path::new("/"),
        &mut rpc,
    );
    assert_eq!(
        commands.len(),
        1,
        "placeholder group should produce a single draw command"
    );
    assert!(
        commands[0].width > 20,
        "image draw width should use reserved row width instead of alt-text width"
    );

    let _ = std::fs::remove_file(&temp_path);
}

#[test]
fn test_inline_image_placeholder_command_updates_with_scroll_offset() {
    use crate::ui::inline_images::build_page_render_commands;
    use ratatui::layout::Rect;

    // Create a real PNG so inline_image_reserved_size computes a
    // deterministic natural size instead of falling back to wrap_width.
    // 50 px wide, 100 px tall with cell size (10, 20) ⇒ natural (5, 5).
    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let assets_dir = temp_dir.path().join("assets");
    std::fs::create_dir_all(&assets_dir).expect("failed to create assets dir");
    let image_path = assets_dir.join("scroll.png");
    image::DynamicImage::new_rgba8(50, 100)
        .save(&image_path)
        .expect("failed to write image");

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");

    let focused_block = doc.create_block_with_text("Focus");
    let image_block = doc.create_block_with_text("![image](assets/scroll.png)");
    doc.add_root_block_to_page(&page_key, focused_block);
    doc.add_root_block_to_page(&page_key, image_block);

    let cursor = Cursor::new(focused_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focused_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = build_renderer_with_image(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        &config,
        &link_index,
        temp_dir.path(),
        (10, 20),
        (80, 30),
        80,
    );

    let (page_rows, _cursor_pos, had_error) = renderer.build_page_visual_rows(Some(&page_key));
    assert!(!had_error);

    let area = Rect::new(0, 0, 100, 30);
    let mut rpc = crate::ui::inline_images::ResolvedPathCache::new();
    let full_commands = build_page_render_commands(
        &page_rows,
        0,
        area,
        &config,
        &doc,
        temp_dir.path(),
        &mut rpc,
    );
    assert_eq!(full_commands.len(), 1);
    let full_height = full_commands[0].height;

    let first_placeholder_index = page_rows
        .iter()
        .position(|row| {
            matches!(
                row,
                crate::ui::renderer::PageVisualRow::Content(content)
                if content.kind == VisualRowKind::ImagePlaceholder
            )
        })
        .expect("expected placeholder row in page rows");
    let partial_commands = build_page_render_commands(
        &page_rows,
        first_placeholder_index + 2,
        area,
        &config,
        &doc,
        temp_dir.path(),
        &mut rpc,
    );
    assert_eq!(partial_commands.len(), 1);
    assert!(
        partial_commands[0].height < full_height,
        "command height should shrink when top placeholder rows are scrolled out \
         (full_height={full_height}, partial_height={})",
        partial_commands[0].height,
    );
    assert_eq!(
        partial_commands[0].y, 0,
        "partially visible command should align with top of viewport"
    );
}

#[test]
fn test_tasks_overview_rows_group_by_source_page_and_filter_done() {
    let mut doc = Document::new();
    let alpha_key = PageKey::from_name("Alpha");
    let beta_key = PageKey::from_name("Beta");
    doc.get_or_create_page("Alpha".to_string());
    doc.get_or_create_page("Beta".to_string());

    let alpha_task =
        doc.create_block_with_text("TODO alpha task\ndue:: 2026-02-30\npriority:: urgent");
    let beta_task = doc.create_block_with_text("DOING beta\ndue:: 2026-10-29\npriority:: high");
    let done_task = doc.create_block_with_text("DONE hidden");
    doc.add_root_block_to_page(&alpha_key, alpha_task);
    doc.add_root_block_to_page(&beta_key, beta_task);
    doc.add_root_block_to_page(&beta_key, done_task);
    doc.get_block_mut(&alpha_task).unwrap().collapsed = true;

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(alpha_task);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: Some(beta_task),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = VisualConfig {
        collapsed_bullet: ">>>>>".to_string(),
        ..VisualConfig::default()
    };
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

    let projection = crate::core::view_mode::collect_tasks_overview_projection(
        &doc,
        crate::core::view_mode::TasksOverviewOptions {
            grouping: crate::core::view_mode::TasksOverviewGrouping::SourcePage,
            show_completed: false,
            reference_date: Some(chrono::Local::now().date_naive()),
        },
    );
    let (rows, cursor_pos, had_error) =
        renderer.build_tasks_overview_visual_rows("Tasks", &projection);
    assert!(!had_error);

    let header_count = rows
        .iter()
        .filter(|row| {
            matches!(
                row,
                PageVisualRow::BacklinksHeader { text, .. } if text == "Alpha" || text == "Beta"
            )
        })
        .count();
    assert_eq!(header_count, 2);

    let task_roots: Vec<BlockId> = rows
        .iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) if content.line_index == 0 => Some(content.block_id),
            _ => None,
        })
        .collect();
    assert_eq!(task_roots, vec![alpha_task, beta_task]);
    assert!(!task_roots.contains(&done_task));

    let task_depths: Vec<usize> = rows
        .iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) if content.line_index == 0 => Some(content.depth),
            _ => None,
        })
        .collect();
    assert_eq!(task_depths, vec![1, 1]);

    let selected_row = rows
        .iter()
        .position(|row| {
            matches!(
                row,
                PageVisualRow::Content(content)
                    if content.block_id == beta_task && content.line_index == 0
            )
        })
        .expect("selected task row should exist");
    assert_eq!(cursor_pos, Some((selected_row, 0)));

    let alpha_display = rows
        .iter()
        .find_map(|row| match row {
            PageVisualRow::Content(content)
                if content.block_id == alpha_task && content.line_index == 0 =>
            {
                Some(content.text.as_ref())
            }
            _ => None,
        })
        .expect("alpha task row should be rendered");
    assert!(alpha_display.starts_with("alpha task"));
    let beta_display = rows
        .iter()
        .find_map(|row| match row {
            PageVisualRow::Content(content)
                if content.block_id == beta_task && content.line_index == 0 =>
            {
                Some(content.text.as_ref())
            }
            _ => None,
        })
        .expect("beta task row should be rendered");
    assert_eq!(beta_display, "beta");
    // Columns replace the secondary detail line (spec 180 §3.4).
    assert!(!rows.iter().any(|row| matches!(
        row,
        PageVisualRow::BacklinksHeader { text, .. } if text.contains("Source:")
    )));

    let date_projection = crate::core::view_mode::collect_tasks_overview_projection(
        &doc,
        crate::core::view_mode::TasksOverviewOptions {
            grouping: crate::core::view_mode::TasksOverviewGrouping::Date,
            show_completed: true,
            reference_date: Some(chrono::NaiveDate::from_ymd_opt(2026, 10, 26).unwrap()),
        },
    );
    let (date_rows, _, date_had_error) =
        renderer.build_tasks_overview_visual_rows("Tasks", &date_projection);
    assert!(!date_had_error);
    let group_labels: Vec<_> = date_rows
        .iter()
        .filter_map(|row| match row {
            PageVisualRow::BacklinksHeader {
                text,
                is_section_header: true,
                ..
            } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(group_labels.contains(&"No date"));
    assert!(group_labels.contains(&"Upcoming"));
    assert_eq!(group_labels.last(), Some(&"Completed"));
    assert!(date_rows.iter().any(
        |row| matches!(row, PageVisualRow::Content(content) if content.block_id == done_task)
    ));
}

#[test]
fn test_property_key_overview_marks_selected_value_row() {
    let mut doc = Document::new();
    let alpha = PageKey::from_name("Alpha");
    let beta = PageKey::from_name("Beta");
    doc.get_or_create_page("Alpha".to_string());
    doc.get_or_create_page("Beta".to_string());
    doc.add_property_block(&alpha, "status:: Open");
    doc.add_property_block(&beta, "status:: Closed");

    let mut link_index = crate::core::index::LinkIndex::new();
    link_index.rebuild_from_document(&doc);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = VisualConfig::default();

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

    let (rows, cursor_pos, had_error) =
        renderer.build_property_key_overview_visual_rows("status", Some(1));
    assert!(!had_error);

    let selected_row = rows
        .iter()
        .position(|row| {
            matches!(row, PageVisualRow::BacklinksHeader { text, .. } if text == "Open (1 page)")
        })
        .expect("selected property row");
    assert_eq!(cursor_pos, Some((selected_row, 0)));
}

#[test]
fn test_property_value_overview_marks_selected_page_row() {
    let mut doc = Document::new();
    let alpha = PageKey::from_name("Alpha");
    let beta = PageKey::from_name("Beta");
    doc.get_or_create_page("Beta".to_string());
    doc.get_or_create_page("Alpha".to_string());
    doc.add_property_block(&beta, "status:: Open");
    doc.add_property_block(&alpha, "status:: Open");

    let mut link_index = crate::core::index::LinkIndex::new();
    link_index.rebuild_from_document(&doc);

    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };
    let config = VisualConfig::default();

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

    let (rows, cursor_pos, had_error) =
        renderer.build_property_value_overview_visual_rows("status", "open", Some(1));
    assert!(!had_error);

    let selected_row = rows
        .iter()
        .position(
            |row| matches!(row, PageVisualRow::BacklinksHeader { text, .. } if text == "[[Beta]]"),
        )
        .expect("selected property page row");
    assert_eq!(cursor_pos, Some((selected_row, 0)));
}

// ---------------------------------------------------------------------
// Initiative 146 — natural-size inline images (spec §4.9)
// ---------------------------------------------------------------------

use std::path::Path;

#[allow(clippy::too_many_arguments)]
fn build_renderer_with_image<'a>(
    doc: &'a Document,
    editor_mode: &'a EditorMode,
    wrap_cache: &'a mut WrapCache,
    format_cache: &'a mut FormatCache,
    highlight_cache: &'a mut SyntaxHighlightCache,
    viewport: &'a mut Viewport,
    config: &'a VisualConfig,
    link_index: &'a crate::core::index::LinkIndex,
    workspace_dir: &Path,
    cell_size: (u16, u16),
    viewport_size: (u16, u16),
    wrap_width: usize,
) -> ViewportRenderer<'a> {
    let mut renderer = ViewportRenderer::new(
        doc,
        editor_mode,
        wrap_cache,
        format_cache,
        highlight_cache,
        viewport,
        wrap_width,
        config,
        link_index,
    );
    renderer.set_inline_images_active(true);
    renderer.set_inline_image_workspace_dir(workspace_dir);
    renderer.set_inline_image_cell_size(cell_size);
    renderer.set_inline_image_viewport_size(viewport_size);
    renderer
}

fn count_image_placeholder_rows<I: IntoIterator<Item = VisualRow>>(
    rows: I,
    block: BlockId,
) -> usize {
    rows.into_iter()
        .filter(|row| row.block_id == block && row.kind == VisualRowKind::ImagePlaceholder)
        .count()
}

#[test]
fn inline_image_uses_natural_size_when_it_fits() {
    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let assets_dir = temp_dir.path().join("assets");
    std::fs::create_dir_all(&assets_dir).expect("failed to create assets dir");
    let image_path = assets_dir.join("small.png");
    // 30 px wide, 40 px tall, cell size (10, 20) ⇒ natural (3, 2) cells.
    image::DynamicImage::new_rgba8(30, 40)
        .save(&image_path)
        .expect("failed to write image");

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");
    let focused_block = doc.create_block_with_text("Focus");
    let image_block = doc.create_block_with_text("![Alt](assets/small.png)");
    doc.add_root_block_to_page(&page_key, focused_block);
    doc.add_root_block_to_page(&page_key, image_block);

    let cursor = Cursor::new(focused_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focused_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = build_renderer_with_image(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        &config,
        &link_index,
        temp_dir.path(),
        (10, 20),
        (80, 24),
        80,
    );

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);
    let placeholder_count = count_image_placeholder_rows(rows.iter().cloned(), image_block);
    assert_eq!(
        placeholder_count, 2,
        "natural cell-equivalent height = ceil(40/20) = 2 rows"
    );
    let placeholder_text_len = rows
        .iter()
        .find(|r| r.block_id == image_block && r.kind == VisualRowKind::ImagePlaceholder)
        .map(|r| r.text.len())
        .expect("placeholder row");
    assert_eq!(
        placeholder_text_len, 3,
        "natural cell-equivalent width = ceil(30/10) = 3 cols"
    );
}

#[test]
fn inline_image_caps_at_viewport_height_fraction() {
    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let assets_dir = temp_dir.path().join("assets");
    std::fs::create_dir_all(&assets_dir).expect("failed to create assets dir");
    let image_path = assets_dir.join("tall.png");
    // 100 px wide, 1000 px tall, cell size (10, 20) ⇒ natural (10, 50)
    // cells. Viewport height 40 ⇒ available_h = floor(40 * 0.75) = 30
    // rows. fit_area_proportionally(100, 1000, 100, 600) preserves AR
    // (height-constrained): height_fit_w = (600 * 100 / 1000) = 60 px =
    // 6 cells; reserved (6, 30).
    image::DynamicImage::new_rgba8(100, 1000)
        .save(&image_path)
        .expect("failed to write image");

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");
    let focused_block = doc.create_block_with_text("Focus");
    let image_block = doc.create_block_with_text("![Tall](assets/tall.png)");
    doc.add_root_block_to_page(&page_key, focused_block);
    doc.add_root_block_to_page(&page_key, image_block);

    let cursor = Cursor::new(focused_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focused_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = build_renderer_with_image(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        &config,
        &link_index,
        temp_dir.path(),
        (10, 20),
        (80, 40),
        80,
    );

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);
    let placeholder_count = count_image_placeholder_rows(rows.iter().cloned(), image_block);
    assert_eq!(
        placeholder_count, 30,
        "tall image clamped to floor(viewport_h × 0.75) = 30 rows"
    );
    let placeholder_text_len = rows
        .iter()
        .find(|r| r.block_id == image_block && r.kind == VisualRowKind::ImagePlaceholder)
        .map(|r| r.text.len())
        .expect("placeholder row");
    assert_eq!(
        placeholder_text_len, 6,
        "width scales proportionally with the height cap"
    );
}

#[test]
fn inline_image_caps_at_wrap_width() {
    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let assets_dir = temp_dir.path().join("assets");
    std::fs::create_dir_all(&assets_dir).expect("failed to create assets dir");
    let image_path = assets_dir.join("wide.png");
    // 1000 px wide, 100 px tall, cell size (10, 20) ⇒ natural (100, 5)
    // cells. wrap_width 40 ⇒ available_w = 40. Available_h = floor(24 * 0.75) = 18.
    // fit_area_proportionally(1000, 100, 400, 360): width_fit_h = 400 * 100 / 1000 = 40 px = 2 cells; reserved (40, 2).
    image::DynamicImage::new_rgba8(1000, 100)
        .save(&image_path)
        .expect("failed to write image");

    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");
    let focused_block = doc.create_block_with_text("Focus");
    let image_block = doc.create_block_with_text("![Wide](assets/wide.png)");
    doc.add_root_block_to_page(&page_key, focused_block);
    doc.add_root_block_to_page(&page_key, image_block);

    let cursor = Cursor::new(focused_block, 0);
    let mut wrap_cache = WrapCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focused_block);
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let editor_mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let config = VisualConfig::default();
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = build_renderer_with_image(
        &doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        &config,
        &link_index,
        temp_dir.path(),
        (10, 20),
        (80, 24),
        40,
    );

    let (rows, had_error) = renderer.build_visual_rows(None);
    assert!(!had_error);
    let placeholder_count = count_image_placeholder_rows(rows.iter().cloned(), image_block);
    assert_eq!(
        placeholder_count, 2,
        "wide image clamped to wrap_width=40 ⇒ height scales to 2 rows"
    );
    let placeholder_text_len = rows
        .iter()
        .find(|r| r.block_id == image_block && r.kind == VisualRowKind::ImagePlaceholder)
        .map(|r| r.text.len())
        .expect("placeholder row");
    assert_eq!(placeholder_text_len, 40, "width clipped at wrap_width");
}

#[test]
fn inline_image_reserved_size_is_independent_of_y_position() {
    let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
    let assets_dir = temp_dir.path().join("assets");
    std::fs::create_dir_all(&assets_dir).expect("failed to create assets dir");
    let image_path = assets_dir.join("any.png");
    image::DynamicImage::new_rgba8(50, 60)
        .save(&image_path)
        .expect("failed to write image");

    // Two documents differ only in the number of leading filler blocks.
    // Reserved geometry of the image block must be identical.
    let make_doc = |leading: usize| {
        let mut doc = Document::new();
        doc.get_or_create_page("Test".to_string());
        let page_key = PageKey::from_name("Test");
        let mut prior = doc.create_block_with_text("Focus");
        doc.add_root_block_to_page(&page_key, prior);
        for i in 0..leading {
            let b = doc.create_block_with_text(&format!("filler {i}"));
            doc.add_root_block_to_page(&page_key, b);
            prior = b;
        }
        let image_block = doc.create_block_with_text("![A](assets/any.png)");
        doc.add_root_block_to_page(&page_key, image_block);
        let _ = prior;
        (doc, image_block)
    };

    let collect = |leading: usize| -> Vec<usize> {
        let (doc, image_block) = make_doc(leading);
        let focus = doc
            .get_page(&PageKey::from_name("Test"))
            .expect("page exists")
            .root_blocks
            .first()
            .copied()
            .expect("focus block");
        let cursor = Cursor::new(focus, 0);
        let mut wrap_cache = WrapCache::new();
        let mut viewport = Viewport::default();
        viewport.set_focus(focus);
        let mut format_cache = FormatCache::new();
        let mut highlight_cache = SyntaxHighlightCache::new();
        let editor_mode = EditorMode::Edit {
            cursor,
            char_selection: None,
        };
        let config = VisualConfig::default();
        let link_index = crate::core::index::LinkIndex::new();
        let mut renderer = build_renderer_with_image(
            &doc,
            &editor_mode,
            &mut wrap_cache,
            &mut format_cache,
            &mut highlight_cache,
            &mut viewport,
            &config,
            &link_index,
            temp_dir.path(),
            (10, 20),
            (80, 24),
            80,
        );
        let (rows, _had_error) = renderer.build_visual_rows(None);
        let widths: Vec<usize> = rows
            .iter()
            .filter(|r| r.block_id == image_block && r.kind == VisualRowKind::ImagePlaceholder)
            .map(|r| r.text.len())
            .collect();
        widths
    };

    let a = collect(0);
    let b = collect(8);
    assert!(!a.is_empty(), "expected placeholder rows in baseline doc");
    assert_eq!(
        a, b,
        "placeholder geometry must not depend on the image's y-position in the page"
    );
}

#[test]
fn inline_image_fraction_clamped_within_valid_range() {
    use crate::core::config::InlineImageConfig;
    let lo = InlineImageConfig {
        enabled: true,
        max_viewport_height_fraction: -0.5,
    };
    let hi = InlineImageConfig {
        enabled: true,
        max_viewport_height_fraction: 5.0,
    };
    assert!((lo.effective_max_viewport_height_fraction() - 0.1).abs() < f32::EPSILON);
    assert!((hi.effective_max_viewport_height_fraction() - 1.0).abs() < f32::EPSILON);
}
