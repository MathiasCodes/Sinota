//! Tests for format module.

mod angle_bracket_link_tests;
mod callout_tests;
mod external_link_tests;
mod list_numbering_tests;
mod time_tracking_tests;

use super::inline::extract_video_embed_url;
use super::*;
use crate::core::commands::EditorMode;
use crate::core::document::{Document, PageKey};
use crate::core::query_block::{QueryBlockErrorKind, QueryFieldPath, QueryOperator};

const ICON_GAP: &str = "\u{00A0}";

/// Built-in schemes with `http`/`https` symbols replaced; other built-in
/// symbols are cleared so only the HTTP symbol can appear.
fn schemes_with_http_symbol(symbol: &str) -> LinkSchemeTable {
    let config = crate::core::config::LinksConfig {
        schemes: [
            ("http", symbol),
            ("https", symbol),
            ("mailto", ""),
            ("tel", ""),
        ]
        .into_iter()
        .map(|(scheme, symbol)| (scheme.to_string(), symbol.to_string()))
        .collect(),
    };
    config.resolve_schemes().table
}

#[test]
fn test_parse_bold() {
    let text = "This is **bold** text";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 8);
    assert_eq!(spans[0].end_byte, 16);
    assert_eq!(spans[0].style, SpanStyle::Bold);
}

#[test]
fn test_parse_italic() {
    let text = "This is *italic* text";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 8);
    assert_eq!(spans[0].end_byte, 16);
    assert_eq!(spans[0].style, SpanStyle::Italic);
}

#[test]
fn test_parse_code() {
    let text = "This is `code` text";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 8);
    assert_eq!(spans[0].end_byte, 14);
    assert_eq!(spans[0].style, SpanStyle::Code);
}

#[test]
fn test_parse_page_link() {
    let text = "Link to [[Page Name]] here";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 8);
    assert_eq!(spans[0].end_byte, 21);
    assert_eq!(spans[0].style, SpanStyle::PageLink);
}

#[test]
fn test_parse_block_ref() {
    let text = "Reference ((block-id)) here";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 10);
    assert_eq!(spans[0].end_byte, 22);
    assert_eq!(spans[0].style, SpanStyle::BlockRef);
}

#[test]
fn test_unclosed_bold_renders_verbatim() {
    // F3 acceptance test: broken markup renders verbatim
    let text = "This is **bold text";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    // No spans should be created for unclosed markup
    assert_eq!(spans.len(), 0);
}

#[test]
fn test_unclosed_italic_renders_verbatim() {
    let text = "This is *italic text";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 0);
}

#[test]
fn test_unclosed_code_renders_verbatim() {
    let text = "This is `code text";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 0);
}

#[test]
fn test_unclosed_page_link_renders_verbatim() {
    let text = "Link to [[Page Name here";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 0);
}

#[test]
fn test_unclosed_block_ref_renders_verbatim() {
    let text = "Reference ((block-id here";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 0);
}

#[test]
fn test_multiple_spans() {
    let text = "**bold** and *italic* and `code`";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 3);

    assert_eq!(spans[0].start_byte, 0);
    assert_eq!(spans[0].end_byte, 8);
    assert_eq!(spans[0].style, SpanStyle::Bold);

    assert_eq!(spans[1].start_byte, 13);
    assert_eq!(spans[1].end_byte, 21);
    assert_eq!(spans[1].style, SpanStyle::Italic);

    assert_eq!(spans[2].start_byte, 26);
    assert_eq!(spans[2].end_byte, 32);
    assert_eq!(spans[2].style, SpanStyle::Code);
}

#[test]
fn test_empty_text() {
    let text = "";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 0);
}

#[test]
fn test_plain_text() {
    let text = "Just plain text with no markup";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 0);
}

#[test]
fn test_bold_takes_precedence_over_italic() {
    // When we see **, we should match bold, not italic
    let text = "**bold**";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::Bold);
}

#[test]
fn test_adjacent_markup() {
    let text = "**bold***italic*";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    // Should parse bold first, then italic
    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].style, SpanStyle::Bold);
    assert_eq!(spans[1].style, SpanStyle::Italic);
}

#[test]
fn test_empty_markup() {
    let text = "**** and **** and ``";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    // Empty bold and code should still be recognized
    assert_eq!(spans.len(), 3);
    assert_eq!(spans[0].start_byte, 0);
    assert_eq!(spans[0].end_byte, 4);
    assert_eq!(spans[0].style, SpanStyle::Bold);

    assert_eq!(spans[1].start_byte, 9);
    assert_eq!(spans[1].end_byte, 13);
    assert_eq!(spans[1].style, SpanStyle::Bold);

    assert_eq!(spans[2].start_byte, 18);
    assert_eq!(spans[2].end_byte, 20);
    assert_eq!(spans[2].style, SpanStyle::Code);
}

#[test]
fn test_unicode_text() {
    let text = "This is **粗体** text";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::Bold);
    // Note: byte offsets, not character offsets
    // "This is " = 8 bytes, "**粗体**" = 2 + 6 + 2 = 10 bytes
    assert_eq!(spans[0].start_byte, 8);
    assert_eq!(spans[0].end_byte, 18); // "**粗体**" in UTF-8
}

// Acceptance-style tests v0.3

#[test]
fn test_format_cache_invalidates_on_revision_change() {
    let mut cache = FormatCache::new();
    let block_id = BlockId::new();

    cache.get_or_parse(block_id, 1, "**bold**", &LinkSchemeTable::default());
    cache.get_or_parse(block_id, 2, "*italic*", &LinkSchemeTable::default());

    // New revision should replace prior cache entry for the block
    let cached_new = cache.get(block_id, 2).unwrap();
    assert_eq!(cached_new.revision, 2);
    assert_eq!(cached_new.spans.len(), 1);
    assert!(cache.get(block_id, 1).is_none());
}

#[test]
fn test_format_cache_keeps_text_variants_apart() {
    use crate::core::cache::RenderTextVariant;

    let mut cache = FormatCache::new();
    let block_id = BlockId::new();
    let schemes = LinkSchemeTable::default();
    let cockpit = RenderTextVariant::TaskCockpit;

    let source_spans = cache
        .get_or_parse(block_id, 1, "TODO *x*", &schemes)
        .spans
        .clone();
    let cockpit_spans = cache
        .get_or_parse_variant(block_id, 1, cockpit, "TODO **bold**", &schemes)
        .spans
        .clone();
    assert_ne!(source_spans, cockpit_spans);
    // Parsing one variant neither replaces nor serves the other.
    assert_eq!(cache.get(block_id, 1).unwrap().spans, source_spans);
    assert_eq!(
        cache
            .get_or_parse_variant(block_id, 1, cockpit, "ignored", &schemes)
            .spans,
        cockpit_spans
    );

    cache.get_or_parse_variant(block_id, 2, cockpit, "TODO *x*", &schemes);
    assert!(cache.get(block_id, 1).is_none(), "stale revision dropped");

    cache.invalidate_block(block_id);
    let reparsed = cache
        .get_or_parse_variant(block_id, 2, cockpit, "TODO **bold**", &schemes)
        .spans
        .clone();
    assert_eq!(reparsed, cockpit_spans, "invalidation drops every variant");
}

#[test]
fn test_format_cache_invalidate_block() {
    let mut cache = FormatCache::new();
    let block_a = BlockId::new();
    let block_b = BlockId::new();

    cache.get_or_parse(block_a, 1, "**bold**", &LinkSchemeTable::default());
    cache.get_or_parse(block_b, 1, "*italic*", &LinkSchemeTable::default());

    cache.invalidate_block(block_a);

    assert!(cache.get(block_a, 1).is_none());
    assert!(cache.get(block_b, 1).is_some());
}

#[test]
fn test_format_cache_invalidation_set_removes_block_entries() {
    use crate::core::commands::{Invalidation, InvalidationSet};

    let mut cache = FormatCache::new();
    let block_id = BlockId::new();

    cache.get_or_parse(block_id, 1, "**bold**", &LinkSchemeTable::default());
    assert!(cache.get(block_id, 1).is_some());

    let mut inv = InvalidationSet::new();
    inv.add(Invalidation::Block(block_id));

    cache.apply_invalidations(&inv);
    assert!(cache.get(block_id, 1).is_none());
}

#[test]
fn test_format_cache_cleared_on_text_mutation_via_command_invalidation() {
    use crate::core::commands::{Command, CommandExecutor};
    use crate::core::index::LinkIndex;
    use std::cell::RefCell;
    use std::rc::Rc;

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = match executor.editor_mode() {
        EditorMode::Edit { cursor, .. } => cursor.block_id,
        _ => panic!("Expected Edit mode"),
    };

    // Initial parse at revision 0
    let initial_text = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text
        .to_string();

    let mut cache = FormatCache::new();
    cache.get_or_parse(block_id, 0, &initial_text, &LinkSchemeTable::default());
    assert!(cache.get(block_id, 0).is_some());

    // Mutate text (increments revision) and collect invalidations
    let result = executor.execute(Command::InsertText {
        text: "**bold**".to_string(),
    });
    assert!(result.success);

    // Apply invalidations to cache
    cache.apply_invalidations(&result.invalidations);
    assert!(cache.get(block_id, 0).is_none());

    // Re-parse with new revision and updated text
    let block = executor.document.get_block(&block_id).unwrap();
    let revision = block.revision;
    let text = block.text.to_string();

    let parsed = cache.get_or_parse(block_id, revision, &text, &LinkSchemeTable::default());
    assert_eq!(parsed.revision, revision);
    assert_eq!(parsed.spans.len(), 1); // bold parsed
}

// v0.3 acceptance-style checks

#[test]
fn heading_detects_level_and_span() {
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, "## Title", &LinkSchemeTable::default());
    assert!(parsed.heading.is_some());
    let heading = parsed.heading.unwrap();
    assert_eq!(heading.level, 2);
    assert_eq!(heading.content_start, 3);
    assert!(parsed.spans.is_empty());
}

#[test]
fn heading_requires_space() {
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, "##NoSpace", &LinkSchemeTable::default());
    assert!(parsed.heading.is_none());
    assert!(parsed.spans.is_empty());
}

#[test]
fn task_status_detects_todo_prefix() {
    let block_id = BlockId::new();
    let parsed = parse_block_format(
        block_id,
        1,
        "TODO Write release notes",
        &LinkSchemeTable::default(),
    );
    let task_status = parsed.task_status.expect("task status metadata expected");
    assert_eq!(task_status.status, TaskStatus::Todo);
    assert_eq!(task_status.content_start, 5);
}

#[test]
fn task_status_detects_doing_prefix() {
    let block_id = BlockId::new();
    let parsed = parse_block_format(
        block_id,
        1,
        "DOING Refactor parser",
        &LinkSchemeTable::default(),
    );
    let task_status = parsed.task_status.expect("task status metadata expected");
    assert_eq!(task_status.status, TaskStatus::Doing);
    assert_eq!(task_status.content_start, 6);
}

#[test]
fn task_status_detects_done_prefix() {
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, "DONE Ship v1.0", &LinkSchemeTable::default());
    let task_status = parsed.task_status.expect("task status metadata expected");
    assert_eq!(task_status.status, TaskStatus::Done);
    assert_eq!(task_status.content_start, 5);
}

#[test]
fn task_status_requires_uppercase_keyword() {
    let block_id = BlockId::new();
    let parsed = parse_block_format(
        block_id,
        1,
        "todo Write release notes",
        &LinkSchemeTable::default(),
    );
    assert!(parsed.task_status.is_none());
}

#[test]
fn task_status_requires_start_of_block_prefix() {
    let block_id = BlockId::new();
    let parsed = parse_block_format(
        block_id,
        1,
        "x TODO Write release notes",
        &LinkSchemeTable::default(),
    );
    assert!(parsed.task_status.is_none());
}

#[test]
fn horizontal_rule_detects_exact_three_hyphens() {
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, "---", &LinkSchemeTable::default());
    assert!(parsed.horizontal_rule);
}

#[test]
fn horizontal_rule_requires_exact_match() {
    let block_id = BlockId::new();
    assert!(!parse_block_format(block_id, 1, " ---", &LinkSchemeTable::default()).horizontal_rule);
    assert!(!parse_block_format(block_id, 1, "--- ", &LinkSchemeTable::default()).horizontal_rule);
    assert!(!parse_block_format(block_id, 1, "----", &LinkSchemeTable::default()).horizontal_rule);
    assert!(!parse_block_format(block_id, 1, "--", &LinkSchemeTable::default()).horizontal_rule);
    assert!(!parse_block_format(block_id, 1, "---\n", &LinkSchemeTable::default()).horizontal_rule);
}

#[test]
fn query_block_detection_requires_canonical_container_lines() {
    let block_id = BlockId::new();

    let parsed = parse_block_format(
        block_id,
        1,
        "{{query\nFROM pages\nSELECT page.link\nVIEW TABLE\n}}",
        &LinkSchemeTable::default(),
    );
    assert!(parsed.query_block.is_some());

    let non_query = parse_block_format(
        block_id,
        1,
        "{{query FROM pages SELECT page.link VIEW TABLE}}",
        &LinkSchemeTable::default(),
    );
    assert!(non_query.query_block.is_none());
}

#[test]
fn query_block_analysis_is_retained_on_parsed_block() {
    let block_id = BlockId::new();
    let parsed = parse_block_format(
        block_id,
        1,
        "{{query\nFROM pages\nWHERE page.properties.tags HAS \"linux\"\nSELECT page.link, page.properties.tags \"Tags\"\nVIEW TABLE\n}}",
        &LinkSchemeTable::default(),
    );

    let query = parsed.query_block.expect("query block metadata expected");
    let ast = query.analysis.expect("valid query analysis expected");

    let filter = ast.filter.expect("filter expected");
    assert!(matches!(
        filter,
        crate::core::query_block::QueryExpression::Comparison(
            crate::core::query_block::QueryComparison {
                field: QueryFieldPath::Property(ref key),
                operator: QueryOperator::Has,
                ..
            }
        ) if key == "tags"
    ));
    assert_eq!(ast.select[1].alias.as_deref(), Some("Tags"));
}

#[test]
fn query_block_invalid_operator_remains_recoverable_metadata() {
    let block_id = BlockId::new();
    let parsed = parse_block_format(
        block_id,
        1,
        "{{query\nFROM pages\nWHERE page.properties.tags IS \"linux\"\nSELECT page.link\nVIEW TABLE\n}}",
        &LinkSchemeTable::default(),
    );

    let query = parsed.query_block.expect("query block metadata expected");
    let err = query.analysis.expect_err("analysis should fail");
    assert_eq!(err.kind, QueryBlockErrorKind::Analysis);
    assert!(
        err.message
            .contains("page.properties.tags does not support IS")
    );
}

#[test]
fn highlight_parses() {
    let spans = parse_inline_markup("This is #bright# text", &LinkSchemeTable::default());
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::Highlight);
    assert_eq!(spans[0].start_byte, 8);
    assert_eq!(spans[0].end_byte, 16);
}

#[test]
fn highlight_does_not_parse_with_space_after_opening_hash() {
    let spans = parse_inline_markup("# Heading", &LinkSchemeTable::default());
    assert!(spans.is_empty());
}

#[test]
fn highlight_does_not_parse_with_space_before_closing_hash() {
    let spans = parse_inline_markup("This is #bright # text", &LinkSchemeTable::default());
    assert!(spans.iter().all(|span| span.style != SpanStyle::Highlight));
}

#[test]
fn highlight_does_not_parse_with_space_after_opening_hash_before_closing() {
    let spans = parse_inline_markup("This is # bright# text", &LinkSchemeTable::default());
    assert!(spans.is_empty());
}

#[test]
fn highlight_does_not_cross_logical_lines() {
    let spans = parse_inline_markup("# Überschrift\n#", &LinkSchemeTable::default());
    assert!(spans.is_empty());
}

#[test]
fn tag_parses_simple_token() {
    let spans = parse_inline_markup("Plan #Meeting today", &LinkSchemeTable::default());
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::Tag);
    assert_eq!(spans[0].start_byte, 5);
    assert_eq!(spans[0].end_byte, 13);
}

#[test]
fn tag_parses_with_allowed_body_chars() {
    let spans = parse_inline_markup("Ship #Release_2026-03 today", &LinkSchemeTable::default());
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::Tag);
    assert_eq!(spans[0].start_byte, 5);
    assert_eq!(spans[0].end_byte, 21);
}

#[test]
fn tag_ignores_empty_hash_token() {
    let spans = parse_inline_markup("Use # and continue", &LinkSchemeTable::default());
    assert!(spans.is_empty());
}

#[test]
fn tag_and_page_link_coexist_without_ambiguity() {
    let spans = parse_inline_markup("#Meeting [[Meeting]]", &LinkSchemeTable::default());
    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].style, SpanStyle::Tag);
    assert_eq!(spans[1].style, SpanStyle::PageLink);
}

#[test]
fn highlight_takes_precedence_over_tag() {
    let spans = parse_inline_markup("#important#", &LinkSchemeTable::default());
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::Highlight);
}

#[test]
fn highlight_obeys_external_boundaries_and_preserves_separate_tags() {
    let example = "Keine X#-Unterstützung, XAML nur teilweise mit C# verknüpft.";
    assert!(parse_inline_markup(example, &LinkSchemeTable::default()).is_empty());

    let text = "(#important#), #very important#";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());
    assert_eq!(spans.len(), 2);
    assert!(spans.iter().all(|span| span.style == SpanStyle::Highlight));
    assert_eq!(&text[spans[0].start_byte..spans[0].end_byte], "#important#");
    assert_eq!(
        &text[spans[1].start_byte..spans[1].end_byte],
        "#very important#"
    );
}

#[test]
fn separate_tags_on_one_line_are_not_a_highlight() {
    let text = "#one #two";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());
    assert_eq!(spans.len(), 2);
    assert!(spans.iter().all(|span| span.style == SpanStyle::Tag));
    assert_eq!(extract_tag_key(text, &spans[0]), Some("one".to_string()));
    assert_eq!(extract_tag_key(text, &spans[1]), Some("two".to_string()));
}

#[test]
fn separate_tags_do_not_pair_across_an_invalid_closing_hash() {
    let text = "#one #two#";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());
    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].style, SpanStyle::Tag);
    assert_eq!(&text[spans[0].start_byte..spans[0].end_byte], "#one");
    assert_eq!(spans[1].style, SpanStyle::Highlight);
    assert_eq!(&text[spans[1].start_byte..spans[1].end_byte], "#two#");
}

#[test]
fn highlight_rejects_invalid_external_boundaries_and_whitespace() {
    for text in ["X#word#.", "#word#suffix", "# word#", "#word #"] {
        let spans = parse_inline_markup(text, &LinkSchemeTable::default());
        assert!(
            spans.iter().all(|span| span.style != SpanStyle::Highlight),
            "{text}"
        );
    }
}

#[test]
fn highlight_closes_before_typographic_closing_quotes() {
    for (text, expected) in [
        ("„#wichtig#“", "#wichtig#"),
        ("“#important#”", "#important#"),
        ("#a#’", "#a#"),
        ("\"#a#\"", "#a#"),
    ] {
        let spans = parse_inline_markup(text, &LinkSchemeTable::default());
        assert_eq!(spans.len(), 1, "{text}");
        assert_eq!(spans[0].style, SpanStyle::Highlight, "{text}");
        assert_eq!(
            &text[spans[0].start_byte..spans[0].end_byte],
            expected,
            "{text}"
        );
    }
}

#[test]
fn highlight_works_inside_single_quotes() {
    for text in ["'#a#'", "‚#a#‘", "‘#a#’"] {
        let spans = parse_inline_markup(text, &LinkSchemeTable::default());
        assert_eq!(spans.len(), 1, "{text}");
        assert_eq!(spans[0].style, SpanStyle::Highlight, "{text}");
        assert_eq!(
            &text[spans[0].start_byte..spans[0].end_byte],
            "#a#",
            "{text}"
        );
    }
}

#[test]
fn highlight_rejects_single_quote_after_letter_opening() {
    let spans = parse_inline_markup("a#b#'", &LinkSchemeTable::default());
    assert!(spans.iter().all(|span| span.style != SpanStyle::Highlight));
}

#[test]
fn tag_not_parsed_inside_inline_code() {
    let spans = parse_inline_markup("`#Meeting`", &LinkSchemeTable::default());
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::Code);
}

#[test]
fn tag_not_parsed_inside_markdown_link_target() {
    let spans = parse_inline_markup(
        "[notes](https://example.com/#anchor)",
        &LinkSchemeTable::default(),
    );
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn tag_not_parsed_inside_page_link_content() {
    let spans = parse_inline_markup("[[Project #1]]", &LinkSchemeTable::default());
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::PageLink);
}

#[test]
fn extract_tag_key_canonicalizes_to_lowercase() {
    let text = "#Meeting";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::Tag);
    assert_eq!(
        extract_tag_key(text, &spans[0]),
        Some("meeting".to_string())
    );
}

#[test]
fn tag_supports_unicode_body_characters() {
    let spans = parse_inline_markup("#für #日本語", &LinkSchemeTable::default());
    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].style, SpanStyle::Tag);
    assert_eq!(spans[1].style, SpanStyle::Tag);
}

#[test]
fn tag_requires_whitespace_or_block_start() {
    let spans = parse_inline_markup("abc#tag #good", &LinkSchemeTable::default());
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::Tag);
    assert_eq!(
        extract_tag_key("abc#tag #good", &spans[0]),
        Some("good".to_string())
    );
}

#[test]
fn extract_tag_key_lowercases_unicode() {
    let text = "#Über";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::Tag);
    assert_eq!(extract_tag_key(text, &spans[0]), Some("über".to_string()));
}

#[test]
fn display_mapping_hides_markers_for_non_focused() {
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, "**bold**", &LinkSchemeTable::default());
    let mapping = build_display_mapping("**bold**", &parsed, None, false);
    assert_eq!(mapping.display_text, "bold");
    assert_eq!(mapping.raw_to_display[0], 0);
    assert_eq!(mapping.raw_to_display[2], 0);
    assert_eq!(mapping.display_to_raw[0], 2);
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].start, 0);
    assert_eq!(mapping.display_spans[0].end, 4);
}

#[test]
fn display_mapping_hides_only_valid_highlight_markers() {
    for (text, expected_display, expected_highlights) in [
        ("#very important#", "very important", 1),
        (
            "Keine X#-Unterstützung, XAML nur teilweise mit C# verknüpft.",
            "Keine X#-Unterstützung, XAML nur teilweise mit C# verknüpft.",
            0,
        ),
    ] {
        let parsed = parse_block_format(BlockId::new(), 1, text, &LinkSchemeTable::default());
        let mapping = build_display_mapping(text, &parsed, None, false);
        assert_eq!(mapping.display_text, expected_display);
        assert_eq!(
            mapping
                .display_spans
                .iter()
                .filter(|span| span.style == SpanStyle::Highlight)
                .count(),
            expected_highlights
        );
    }
}

#[test]
fn display_mapping_hides_heading_prefix() {
    let block_id = BlockId::new();
    let text = "# Title";
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);
    assert_eq!(mapping.display_text, "Title");
    assert_eq!(mapping.raw_to_display[0], 0);
    assert_eq!(mapping.raw_to_display[2], 0);
    assert!(mapping.display_spans.is_empty());
}

#[test]
fn heading_preserves_inline_spans_in_same_block() {
    let block_id = BlockId::new();
    let text = "# See [[Target]]";
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());

    let heading = parsed.heading.expect("heading metadata expected");
    assert_eq!(heading.level, 1);
    assert_eq!(heading.content_start, 2);
    assert_eq!(parsed.spans.len(), 1);
    assert_eq!(parsed.spans[0].style, SpanStyle::PageLink);
}

#[test]
fn display_mapping_hides_heading_prefix_only_on_first_logical_line() {
    let block_id = BlockId::new();
    let text = "# Title\nPlain second line";
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);

    assert_eq!(mapping.display_text, "Title\nPlain second line");
}

#[test]
fn resolve_block_refs_replaces_with_text() {
    use crate::core::document::Document;

    let mut doc = Document::new();
    let target_block = doc.create_block_with_text("This is the referenced content");
    let target_id = target_block;

    let text = format!("See (({target_id})) for details");
    let (resolved, refs) = resolve_block_refs_in_text(&text, |id| doc.resolve_block_text(id));

    assert_eq!(resolved, "See This is the referenced content for details");
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].start, 4);
    assert_eq!(refs[0].end, 34);
}

#[test]
fn resolve_block_refs_handles_not_found() {
    use crate::core::document::Document;

    let doc = Document::new();
    let fake_id = BlockId::new();

    let text = format!("See (({fake_id})) for details");
    let (resolved, refs) = resolve_block_refs_in_text(&text, |id| doc.resolve_block_text(id));

    assert_eq!(resolved, "See [Block not found] for details");
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].start, 4);
    // "[Block not found]" has 18 characters, but we're checking actual length
    let expected_text = "[Block not found]";
    assert_eq!(refs[0].end, 4 + expected_text.len());
}

#[test]
fn resolve_block_refs_handles_multiline_target() {
    use crate::core::document::Document;

    let mut doc = Document::new();
    let target_block = doc.create_block_with_text("First line\nSecond line");
    let target_id = target_block;

    let text = format!("See (({target_id})) for details");
    let (resolved, refs) = resolve_block_refs_in_text(&text, |id| doc.resolve_block_text(id));

    // Should only include first line
    assert_eq!(resolved, "See First line for details");
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].start, 4);
    assert_eq!(refs[0].end, 14);
}

#[test]
fn resolve_block_refs_preserves_non_refs() {
    use crate::core::document::Document;

    let doc = Document::new();

    let text = "This is plain text with no refs";
    let (resolved, refs) = resolve_block_refs_in_text(text, |id| doc.resolve_block_text(id));

    assert_eq!(resolved, text);
    assert_eq!(refs.len(), 0);
}

#[test]
fn resolve_block_refs_does_not_replace_markdown_block_ref_target() {
    use crate::core::document::Document;

    let mut doc = Document::new();
    let target_block = doc.create_block_with_text("Resolved content");
    let text = format!("See [alias]((({target_block}))) for details");

    let (resolved, refs) = resolve_block_refs_in_text(&text, |id| doc.resolve_block_text(id));

    // Markdown link targets must remain untouched so the alias renders correctly
    assert_eq!(resolved, text);
    assert!(refs.is_empty());
}

#[test]
fn format_cache_parses_once_per_revision() {
    let mut cache = FormatCache::new();
    let block_id = BlockId::new();

    let first_ptr = {
        let entry = cache.get_or_parse(block_id, 1, "**bold**", &LinkSchemeTable::default());
        entry as *const ParsedBlock
    };
    let second_ptr = {
        let entry = cache.get_or_parse(block_id, 1, "**bold**", &LinkSchemeTable::default());
        entry as *const ParsedBlock
    };

    assert_eq!(first_ptr, second_ptr);
    let cached = cache.get(block_id, 1).unwrap();
    assert_eq!(cached.block_id, block_id);
    assert_eq!(cached.revision, 1);
    assert_eq!(cached.spans.len(), 1);
    assert_eq!(cached.spans[0].style, SpanStyle::Bold);
}

// Tests for detect_link_at_cursor()

#[test]
fn detect_page_link_cursor_inside() {
    let text = "See [[My Page]] for details";
    // Cursor at offset 8 (inside "My Page")
    let link = detect_link_at_cursor(text, 8, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::PageLink(_))));
    if let Some(LinkTarget::PageLink(name)) = link {
        assert_eq!(name, "My Page");
    }
}

#[test]
fn detect_page_link_cursor_at_start() {
    let text = "See [[My Page]] for details";
    // Cursor at offset 4 (at opening [[)
    let link = detect_link_at_cursor(text, 4, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::PageLink(_))));
    if let Some(LinkTarget::PageLink(name)) = link {
        assert_eq!(name, "My Page");
    }
}

#[test]
fn detect_page_link_cursor_before_end() {
    let text = "See [[My Page]] for details";
    // Cursor at offset 14 (just before closing ]])
    let link = detect_link_at_cursor(text, 14, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::PageLink(_))));
    if let Some(LinkTarget::PageLink(name)) = link {
        assert_eq!(name, "My Page");
    }
}

#[test]
fn detect_page_link_cursor_outside() {
    let text = "See [[My Page]] for details";
    // Cursor at offset 0 (before link)
    let link = detect_link_at_cursor(text, 0, &LinkSchemeTable::default());
    assert!(link.is_none());

    // Cursor at offset 15 (after link, at closing ]])
    let link = detect_link_at_cursor(text, 15, &LinkSchemeTable::default());
    assert!(link.is_none());

    // Cursor at offset 20 (after link)
    let link = detect_link_at_cursor(text, 20, &LinkSchemeTable::default());
    assert!(link.is_none());
}

#[test]
fn detect_block_ref_cursor_inside() {
    use crate::core::document::Document;
    let mut doc = Document::new();
    let block_id = doc.create_block();

    let text = format!("Reference (({block_id})) here");
    // Cursor at offset 15 (inside block ID)
    let link = detect_link_at_cursor(&text, 15, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::BlockRef(_))));
    if let Some(LinkTarget::BlockRef(id)) = link {
        assert_eq!(id, block_id);
    }
}

#[test]
fn detect_block_ref_cursor_at_start() {
    use crate::core::document::Document;
    let mut doc = Document::new();
    let block_id = doc.create_block();

    let text = format!("Reference (({block_id})) here");
    // Cursor at offset 10 (at opening (()
    let link = detect_link_at_cursor(&text, 10, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::BlockRef(_))));
    if let Some(LinkTarget::BlockRef(id)) = link {
        assert_eq!(id, block_id);
    }
}

#[test]
fn detect_block_ref_cursor_outside() {
    use crate::core::document::Document;
    let mut doc = Document::new();
    let block_id = doc.create_block();

    let text = format!("Reference (({block_id})) here");
    // Cursor at offset 0 (before link)
    let link = detect_link_at_cursor(&text, 0, &LinkSchemeTable::default());
    assert!(link.is_none());

    // Cursor after link
    let link = detect_link_at_cursor(&text, 50, &LinkSchemeTable::default());
    assert!(link.is_none());
}

#[test]
fn detect_block_ref_invalid_uuid() {
    let text = "Reference ((not-a-uuid)) here";
    // Cursor inside invalid block ref
    let link = detect_link_at_cursor(text, 15, &LinkSchemeTable::default());
    // Should return None because UUID parsing fails
    assert!(link.is_none());
}

#[test]
fn detect_no_link_in_plain_text() {
    let text = "This is plain text with no links";
    let link = detect_link_at_cursor(text, 10, &LinkSchemeTable::default());
    assert!(link.is_none());
}

#[test]
fn detect_no_link_in_empty_text() {
    let text = "";
    let link = detect_link_at_cursor(text, 0, &LinkSchemeTable::default());
    assert!(link.is_none());
}

#[test]
fn detect_link_with_multiple_links() {
    use crate::core::document::Document;
    let mut doc = Document::new();
    let block_id = doc.create_block();

    let text = format!("See [[Page A]] and (({block_id})) and [[Page B]]");

    // Cursor in first page link (offset 8 is inside [[Page A]])
    let link = detect_link_at_cursor(&text, 8, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::PageLink(_))));
    if let Some(LinkTarget::PageLink(name)) = link {
        assert_eq!(name, "Page A");
    }

    // Cursor in block ref (offset 25 is inside block ID)
    let link = detect_link_at_cursor(&text, 25, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::BlockRef(_))));

    // Find the second page link position dynamically
    // Text format: "See [[Page A]] and ((uuid)) and [[Page B]]"
    // Second [[ starts after "and ((uuid)) and "
    let second_link_start = text.rfind("[[Page B]]").unwrap();
    let link = detect_link_at_cursor(&text, second_link_start + 4, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::PageLink(_))));
    if let Some(LinkTarget::PageLink(name)) = link {
        assert_eq!(name, "Page B");
    }

    // Cursor between first link and block ref
    let link = detect_link_at_cursor(&text, 15, &LinkSchemeTable::default());
    assert!(link.is_none());
}

// Tests for HTTP link detection

#[test]
fn parse_http_link() {
    let text = "Check http://example.com for info";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 6);
    assert_eq!(spans[0].end_byte, 24); // "http://example.com"
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn parse_https_link() {
    let text = "Visit https://secure.example.com/path now";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 6);
    assert_eq!(spans[0].end_byte, 37); // "https://secure.example.com/path"
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn parse_ftp_link() {
    let text = "Download from ftp://files.example.com/file.zip here";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 14);
    assert_eq!(spans[0].end_byte, 46); // "ftp://files.example.com/file.zip"
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn parse_file_link() {
    let text = "Open file:///home/user/document.txt locally";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 5);
    assert_eq!(spans[0].end_byte, 35); // "file:///home/user/document.txt" (30 chars)
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn http_link_stops_at_whitespace() {
    let text = "See https://example.com and more text";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 4);
    assert_eq!(spans[0].end_byte, 23); // "https://example.com" (stops at space)
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn http_link_at_end_of_text() {
    let text = "Visit https://example.com";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 6);
    assert_eq!(spans[0].end_byte, 25); // "https://example.com" (end of text)
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn http_link_with_query_params() {
    let text = "Search https://example.com?q=test&lang=en here";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 7);
    assert_eq!(spans[0].end_byte, 41); // Full URL with query params
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn http_link_with_trailing_period() {
    // Bug fix: Period at end of sentence should not be part of URL
    let text = "See https://rust-lang.org. for details";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 4);
    assert_eq!(spans[0].end_byte, 25); // "https://rust-lang.org" (without period)
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn http_link_with_trailing_comma() {
    let text = "Visit https://example.com, then continue";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 6);
    assert_eq!(spans[0].end_byte, 25); // "https://example.com" (without comma)
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn http_link_in_parentheses() {
    let text = "Check (https://example.com) for info";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 7);
    assert_eq!(spans[0].end_byte, 26); // "https://example.com" (without closing paren)
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn http_link_with_path_and_trailing_period() {
    let text = "Read https://example.com/docs/guide.html. for more";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 5);
    assert_eq!(spans[0].end_byte, 40); // Full URL without trailing period
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn detect_http_link_cursor_inside() {
    let text = "Check https://example.com for info";
    // Cursor at offset 15 (inside URL)
    let link = detect_link_at_cursor(text, 15, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::HttpLink(_))));
    if let Some(LinkTarget::HttpLink(url)) = link {
        assert_eq!(url, "https://example.com");
    }
}

#[test]
fn detect_http_link_cursor_at_start() {
    let text = "Check https://example.com for info";
    // Cursor at offset 6 (at start of URL)
    let link = detect_link_at_cursor(text, 6, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::HttpLink(_))));
    if let Some(LinkTarget::HttpLink(url)) = link {
        assert_eq!(url, "https://example.com");
    }
}

#[test]
fn detect_http_link_cursor_before_end() {
    let text = "Check https://example.com for info";
    // Cursor at offset 24 (just before end of URL)
    let link = detect_link_at_cursor(text, 24, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::HttpLink(_))));
    if let Some(LinkTarget::HttpLink(url)) = link {
        assert_eq!(url, "https://example.com");
    }
}

#[test]
fn detect_http_link_cursor_outside() {
    let text = "Check https://example.com for info";
    // Cursor at offset 0 (before URL)
    let link = detect_link_at_cursor(text, 0, &LinkSchemeTable::default());
    assert!(link.is_none());

    // Cursor at offset 25 (after URL, at space)
    let link = detect_link_at_cursor(text, 25, &LinkSchemeTable::default());
    assert!(link.is_none());
}

#[test]
fn multiple_http_links_in_text() {
    let text = "See http://a.com and https://b.com here";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].start_byte, 4);
    assert_eq!(spans[0].end_byte, 16); // "http://a.com"
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);

    assert_eq!(spans[1].start_byte, 21);
    assert_eq!(spans[1].end_byte, 34); // "https://b.com"
    assert_eq!(spans[1].style, SpanStyle::ExternalLink);
}

#[test]
fn http_link_mixed_with_other_markup() {
    let text = "See **bold** and https://example.com and [[Page]]";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 3);
    // Bold
    assert_eq!(spans[0].style, SpanStyle::Bold);
    // HTTP link
    assert_eq!(spans[1].style, SpanStyle::ExternalLink);
    assert_eq!(spans[1].start_byte, 17);
    assert_eq!(spans[1].end_byte, 36);
    // Page link
    assert_eq!(spans[2].style, SpanStyle::PageLink);
}

// Tests for Markdown link syntax (MD-1)

#[test]
fn parse_markdown_http_link() {
    let text = "Check [the docs](https://example.com/guide) for help";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 6);
    assert_eq!(spans[0].end_byte, 43); // Full Markdown link
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn parse_markdown_page_link() {
    let text = "See [my notes]([[Project Notes]]) for context";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 4);
    assert_eq!(spans[0].end_byte, 33); // Full Markdown link (corrected)
    assert_eq!(spans[0].style, SpanStyle::PageLink);
}

#[test]
fn parse_markdown_block_ref() {
    let block_id = BlockId::new();
    let text = format!("Reference [important](({block_id})) here");
    let spans = parse_inline_markup(&text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    // "Reference " = 10 bytes, then Markdown link starts
    // Block ID is 36 chars (UUID), so total is 10 + 1 + 9 + 2 + 1 + 36 + 2 + 1 = 62
    // Let's just check it exists and has correct style
    assert_eq!(spans[0].style, SpanStyle::BlockRef);
}

#[test]
fn parse_markdown_image() {
    let text = "Logo ![Sinota](assets/logo.png) here";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::Image);
    assert_eq!(spans[0].start_byte, 5);
    assert_eq!(spans[0].end_byte, 31);
}

#[test]
fn parse_markdown_image_empty_alt() {
    let text = "![](assets/logo.png)";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::Image);
    assert_eq!(spans[0].start_byte, 0);
    assert_eq!(spans[0].end_byte, text.len());
}

#[test]
fn parse_markdown_link_with_nested_parens_in_display() {
    let text = "Text with [nested (parens)](https://example.com) works";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 10);
    assert_eq!(spans[0].end_byte, 48); // Full Markdown link
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn parse_markdown_link_with_nested_brackets_in_display() {
    let text = "See [text with [brackets]](https://example.com) here";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 4);
    assert_eq!(spans[0].end_byte, 47); // Full Markdown link (corrected)
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn markdown_link_requires_no_whitespace_between_parts() {
    // Space between ]( should not parse as Markdown link
    let text = "Not [a link] (https://example.com) here";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    // Should parse as bare HTTP link only
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);
    assert_eq!(spans[0].start_byte, 14); // Start of bare URL
}

#[test]
fn markdown_link_with_invalid_target_not_parsed() {
    // Target doesn't match any valid format
    let text = "Not [a link](invalid-target) here";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    // Should not parse as Markdown link
    assert_eq!(spans.len(), 0);
}

#[test]
fn markdown_link_unclosed_bracket_not_parsed() {
    let text = "Not [a link(https://example.com) here";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    // Should parse as bare HTTP link only
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn markdown_link_unclosed_paren_not_parsed() {
    let text = "Not [a link](https://example.com here";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    // Should not parse as Markdown link (unclosed paren)
    assert_eq!(spans.len(), 0);
}

#[test]
fn detect_markdown_http_link_at_cursor() {
    let text = "Check [the docs](https://example.com) for help";

    // Cursor in display text
    let link = detect_link_at_cursor(text, 10, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::HttpLink(_))));
    if let Some(LinkTarget::HttpLink(url)) = link {
        assert_eq!(url, "https://example.com");
    }

    // Cursor in target
    let link = detect_link_at_cursor(text, 25, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::HttpLink(_))));
}

#[test]
fn detect_markdown_page_link_at_cursor() {
    let text = "See [my notes]([[Project Notes]]) for context";

    // Cursor in display text
    let link = detect_link_at_cursor(text, 8, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::PageLink(_))));
    if let Some(LinkTarget::PageLink(page)) = link {
        assert_eq!(page, "Project Notes");
    }

    // Cursor in target
    let link = detect_link_at_cursor(text, 20, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::PageLink(_))));
}

#[test]
fn detect_markdown_block_ref_at_cursor() {
    let block_id = BlockId::new();
    let text = format!("Reference [important](({block_id})) here");

    // Cursor in display text
    let link = detect_link_at_cursor(&text, 15, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::BlockRef(_))));
    if let Some(LinkTarget::BlockRef(id)) = link {
        assert_eq!(id, block_id);
    }
}

#[test]
fn markdown_link_takes_precedence_over_bare_http() {
    // Markdown link should be parsed instead of bare HTTP link
    let text = "See [both https://a.com](https://b.com) links";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    // Should parse as single Markdown link (not bare HTTP link in display text)
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);
    assert_eq!(spans[0].start_byte, 4); // Start of Markdown link
    assert_eq!(spans[0].end_byte, 39); // End of Markdown link

    // Cursor detection should return target URL (b.com), not display text URL (a.com)
    let link = detect_link_at_cursor(text, 10, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::HttpLink(_))));
    if let Some(LinkTarget::HttpLink(url)) = link {
        assert_eq!(url, "https://b.com");
    }
}

#[test]
fn multiple_markdown_links_in_text() {
    let text = "See [link1](https://a.com) and [link2]([[Page]]) here";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 2);

    // First Markdown link (HTTP)
    assert_eq!(spans[0].style, SpanStyle::ExternalLink);
    assert_eq!(spans[0].start_byte, 4);

    // Second Markdown link (Page)
    assert_eq!(spans[1].style, SpanStyle::PageLink);
    assert_eq!(spans[1].start_byte, 31);
}

// Display mapping tests for Markdown links

#[test]
fn display_mapping_markdown_http_link_hides_markers_and_target() {
    let text = "Check [the docs](https://example.com) for help";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);

    // Display text should be: "Check the docs for help"
    assert_eq!(mapping.display_text, "Check the docs for help");

    // Verify display span exists for "the docs"
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::ExternalLink);

    // "Check " = 6 chars, "the docs" starts at 6
    assert_eq!(mapping.display_spans[0].start, 6);
    assert_eq!(mapping.display_spans[0].end, 14); // "the docs" = 8 chars
}

#[test]
fn display_mapping_markdown_page_link_hides_markers_and_target() {
    let text = "See [my notes]([[Project Notes]]) for context";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);

    // Display text should be: "See my notes for context"
    assert_eq!(mapping.display_text, "See my notes for context");

    // Verify display span exists for "my notes"
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::PageLink);

    // "See " = 4 chars, "my notes" starts at 4
    assert_eq!(mapping.display_spans[0].start, 4);
    assert_eq!(mapping.display_spans[0].end, 12); // "my notes" = 8 chars
}

#[test]
fn display_mapping_markdown_block_ref_hides_markers_and_target() {
    let block_id = BlockId::new();
    let uuid_str = block_id.as_uuid().to_string();
    let text = format!("Reference [important](({uuid_str})) here");
    let test_block_id = BlockId::new();
    let parsed = parse_block_format(test_block_id, 1, &text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(&text, &parsed, None, false);

    // Display text should be: "Reference important here"
    assert_eq!(mapping.display_text, "Reference important here");

    // Verify display span exists for "important"
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::BlockRef);

    // "Reference " = 10 chars, "important" starts at 10
    assert_eq!(mapping.display_spans[0].start, 10);
    assert_eq!(mapping.display_spans[0].end, 19); // "important" = 9 chars
}

#[test]
fn display_mapping_markdown_image_shows_alt_text() {
    let text = "Logo ![Sinota](assets/logo.png) here";
    let parsed = parse_block_format(BlockId::new(), 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);

    assert_eq!(mapping.display_text, "Logo Sinota here");
    assert_eq!(mapping.display_images.len(), 1);
    assert_eq!(mapping.display_images[0].target, "assets/logo.png");
    assert_eq!(
        &mapping.display_text[mapping.display_images[0].start..mapping.display_images[0].end],
        "Sinota"
    );
}

#[test]
fn display_mapping_markdown_image_empty_alt_shows_no_text_but_keeps_image_target() {
    let text = "![](assets/logo.png)";
    let parsed = parse_block_format(BlockId::new(), 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);

    assert_eq!(mapping.display_text, "");
    assert_eq!(mapping.display_images.len(), 1);
    assert_eq!(mapping.display_images[0].target, "assets/logo.png");
    assert_eq!(mapping.display_images[0].start, 0);
    assert_eq!(mapping.display_images[0].end, 0);
}

#[test]
fn display_mapping_markdown_link_with_nested_parens() {
    let text = "Text with [nested (parens)](https://example.com) works";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);

    // Display text should be: "Text with nested (parens) works"
    assert_eq!(mapping.display_text, "Text with nested (parens) works");

    // Verify display span exists for "nested (parens)"
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::ExternalLink);

    // "Text with " = 10 chars, "nested (parens)" starts at 10
    assert_eq!(mapping.display_spans[0].start, 10);
    assert_eq!(mapping.display_spans[0].end, 25); // "nested (parens)" = 15 chars
}

#[test]
fn display_mapping_markdown_http_link_empty_label_shows_target() {
    let text = "Plugin [](https://example.com/plugin)";
    let parsed = parse_block_format(BlockId::new(), 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);

    assert_eq!(mapping.display_text, "Plugin https://example.com/plugin");
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::ExternalLink);
    assert_eq!(mapping.display_spans[0].start, 7);
    assert_eq!(mapping.display_spans[0].end, 33);
}

#[test]
fn display_mapping_markdown_page_link_empty_label_shows_target() {
    let text = "See []([[Project Notes]]) now";
    let parsed = parse_block_format(BlockId::new(), 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);

    assert_eq!(mapping.display_text, "See [[Project Notes]] now");
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::PageLink);
    assert_eq!(mapping.display_spans[0].start, 4);
    assert_eq!(mapping.display_spans[0].end, 21);
}

#[test]
fn display_mapping_bare_http_link_unchanged() {
    let text = "Check https://example.com for help";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);

    // Display text should be unchanged (bare HTTP links have no markers)
    assert_eq!(mapping.display_text, "Check https://example.com for help");

    // Verify display span exists for full URL
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::ExternalLink);
    assert_eq!(mapping.display_spans[0].start, 6);
    assert_eq!(mapping.display_spans[0].end, 25); // Full URL
}

#[test]
fn display_mapping_multiple_markdown_links() {
    let text = "See [link1](https://a.com) and [link2]([[Page]]) here";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);

    // Display text should be: "See link1 and link2 here"
    assert_eq!(mapping.display_text, "See link1 and link2 here");

    // Verify two display spans
    assert_eq!(mapping.display_spans.len(), 2);

    // First link: "link1"
    assert_eq!(mapping.display_spans[0].style, SpanStyle::ExternalLink);
    assert_eq!(mapping.display_spans[0].start, 4);
    assert_eq!(mapping.display_spans[0].end, 9);

    // Second link: "link2"
    assert_eq!(mapping.display_spans[1].style, SpanStyle::PageLink);
    assert_eq!(mapping.display_spans[1].start, 14);
    assert_eq!(mapping.display_spans[1].end, 19);
}

// Tests for find_first_link_in_block()

#[test]
fn find_first_link_single_page_link() {
    let text = "See [[My Page]] for details";
    let link = find_first_link_in_block(text, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::PageLink(_))));
    if let Some(LinkTarget::PageLink(name)) = link {
        assert_eq!(name, "My Page");
    }
}

#[test]
fn find_first_link_single_block_ref() {
    let block_id = BlockId::new();
    let text = format!("Reference (({block_id})) here");
    let link = find_first_link_in_block(&text, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::BlockRef(_))));
    if let Some(LinkTarget::BlockRef(id)) = link {
        assert_eq!(id, block_id);
    }
}

#[test]
fn find_first_link_single_http_link() {
    let text = "Check https://example.com for info";
    let link = find_first_link_in_block(text, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::HttpLink(_))));
    if let Some(LinkTarget::HttpLink(url)) = link {
        assert_eq!(url, "https://example.com");
    }
}

#[test]
fn find_first_link_single_markdown_http_link() {
    let text = "Check [the docs](https://example.com) for help";
    let link = find_first_link_in_block(text, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::HttpLink(_))));
    if let Some(LinkTarget::HttpLink(url)) = link {
        assert_eq!(url, "https://example.com");
    }
}

#[test]
fn find_first_link_single_markdown_page_link() {
    let text = "See [my notes]([[Project Notes]]) for context";
    let link = find_first_link_in_block(text, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::PageLink(_))));
    if let Some(LinkTarget::PageLink(page)) = link {
        assert_eq!(page, "Project Notes");
    }
}

#[test]
fn find_first_link_single_markdown_block_ref() {
    let block_id = BlockId::new();
    let text = format!("Reference [important]((({block_id}))) here");
    let link = find_first_link_in_block(&text, &LinkSchemeTable::default());
    assert!(matches!(link, Some(LinkTarget::BlockRef(_))));
    if let Some(LinkTarget::BlockRef(id)) = link {
        assert_eq!(id, block_id);
    }
}

#[test]
fn find_first_link_no_links() {
    let text = "This is plain text with no links";
    let link = find_first_link_in_block(text, &LinkSchemeTable::default());
    assert!(link.is_none());
}

#[test]
fn find_first_link_empty_text() {
    let text = "";
    let link = find_first_link_in_block(text, &LinkSchemeTable::default());
    assert!(link.is_none());
}

#[test]
fn find_first_link_multiple_links_page_first() {
    let block_id = BlockId::new();
    let text = format!("See [[Page A]] and (({block_id})) and [[Page B]]");
    let link = find_first_link_in_block(&text, &LinkSchemeTable::default());
    // First link is [[Page A]] at offset 4
    assert!(matches!(link, Some(LinkTarget::PageLink(_))));
    if let Some(LinkTarget::PageLink(name)) = link {
        assert_eq!(name, "Page A");
    }
}

#[test]
fn find_first_link_multiple_links_block_ref_first() {
    let block_id = BlockId::new();
    let text = format!("Start (({block_id})) then [[Page A]] end");
    let link = find_first_link_in_block(&text, &LinkSchemeTable::default());
    // First link is block ref at offset 6
    assert!(matches!(link, Some(LinkTarget::BlockRef(_))));
    if let Some(LinkTarget::BlockRef(id)) = link {
        assert_eq!(id, block_id);
    }
}

#[test]
fn find_first_link_multiple_links_http_first() {
    let text = "Check https://example.com and [[Page A]] here";
    let link = find_first_link_in_block(text, &LinkSchemeTable::default());
    // First link is HTTP at offset 6
    assert!(matches!(link, Some(LinkTarget::HttpLink(_))));
    if let Some(LinkTarget::HttpLink(url)) = link {
        assert_eq!(url, "https://example.com");
    }
}

#[test]
fn find_first_link_markdown_and_bare_links() {
    let text = "See [link](https://a.com) and https://b.com here";
    let link = find_first_link_in_block(text, &LinkSchemeTable::default());
    // First link is Markdown link at offset 4
    assert!(matches!(link, Some(LinkTarget::HttpLink(_))));
    if let Some(LinkTarget::HttpLink(url)) = link {
        assert_eq!(url, "https://a.com");
    }
}

#[test]
fn find_first_link_mixed_markdown_and_bare() {
    let text = "See [[Page A]] and [docs](https://example.com) or [[Page B]]";
    let link = find_first_link_in_block(text, &LinkSchemeTable::default());
    // First link is [[Page A]] at offset 4
    assert!(matches!(link, Some(LinkTarget::PageLink(_))));
    if let Some(LinkTarget::PageLink(name)) = link {
        assert_eq!(name, "Page A");
    }
}

#[test]
fn find_first_link_invalid_block_ref_skipped() {
    let text = "Bad ((not-a-uuid)) then [[Valid Page]] end";
    let link = find_first_link_in_block(text, &LinkSchemeTable::default());
    // Invalid block ref is skipped, first valid link is [[Valid Page]]
    assert!(matches!(link, Some(LinkTarget::PageLink(_))));
    if let Some(LinkTarget::PageLink(name)) = link {
        assert_eq!(name, "Valid Page");
    }
}

// Tests for HTTP link icons (QI-6)

#[test]
fn http_link_icon_inserted_when_enabled() {
    let text = "Check https://example.com for help";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, true);

    // Display text should have icon before URL
    assert_eq!(
        mapping.display_text,
        "Check 🌐\u{00A0}https://example.com for help"
    );

    // Verify display span exists and includes icon
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::ExternalLink);

    // Prefix is "🌐\u{00A0}" (6 bytes in UTF-8: 4 for emoji + 2 for NBSP)
    // "Check " = 6 bytes, prefix starts at 6, URL starts at 6+6=12
    assert_eq!(mapping.display_spans[0].start, 6);
    // Original URL end was at 25, now at 25+6=31
    assert_eq!(mapping.display_spans[0].end, 31);
}

#[test]
fn http_link_icon_not_inserted_when_disabled() {
    let text = "Check https://example.com for help";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);

    // Display text should be unchanged
    assert_eq!(mapping.display_text, "Check https://example.com for help");

    // Verify display span exists without icon
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::ExternalLink);
    assert_eq!(mapping.display_spans[0].start, 6);
    assert_eq!(mapping.display_spans[0].end, 25);
}

#[test]
fn markdown_http_link_icon_inserted_when_enabled() {
    let text = "Check [the docs](https://example.com) for help";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, true);

    // Display text should have icon before link text
    assert_eq!(mapping.display_text, "Check 🌐\u{00A0}the docs for help");

    // Verify display span exists and includes icon
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::ExternalLink);

    // "Check " = 6 bytes, prefix starts at 6, "the docs" starts at 6+6=12
    assert_eq!(mapping.display_spans[0].start, 6);
    // Original "the docs" end was at 14, now at 14+6=20
    assert_eq!(mapping.display_spans[0].end, 20);
}

#[test]
fn http_link_custom_symbol_inserted_when_configured() {
    let text = "Check https://example.com for help";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping_with_symbols(
        text,
        &parsed,
        None,
        &schemes_with_http_symbol("🔗"),
        "▶",
    );

    assert_eq!(
        mapping.display_text,
        "Check 🔗\u{00A0}https://example.com for help"
    );
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::ExternalLink);
    assert_eq!(mapping.display_spans[0].start, 6);
    assert_eq!(mapping.display_spans[0].end, 31);
}

#[test]
fn http_link_empty_symbol_suppresses_prefix() {
    let text = "Check https://example.com for help";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping =
        build_display_mapping_with_symbols(text, &parsed, None, &schemes_with_http_symbol(""), "▶");

    assert_eq!(mapping.display_text, "Check https://example.com for help");
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::ExternalLink);
    assert_eq!(mapping.display_spans[0].start, 6);
    assert_eq!(mapping.display_spans[0].end, 25);
}

#[test]
fn multiple_http_links_get_icons() {
    let text = "See https://a.com and https://b.com here";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, true);

    // Display text should have icons before both URLs
    assert_eq!(
        mapping.display_text,
        format!("See 🌐{ICON_GAP}https://a.com and 🌐{ICON_GAP}https://b.com here")
    );

    // Verify two display spans
    assert_eq!(mapping.display_spans.len(), 2);

    // Both should be HTTP links
    assert_eq!(mapping.display_spans[0].style, SpanStyle::ExternalLink);
    assert_eq!(mapping.display_spans[1].style, SpanStyle::ExternalLink);
}

#[test]
fn page_links_do_not_get_http_icons() {
    let text = "See [[My Page]] for details";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, true);

    // Display text should not have icon (page link, not HTTP link)
    assert_eq!(mapping.display_text, "See My Page for details");

    // Verify display span exists without icon
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::PageLink);
}

#[test]
fn page_link_markers_can_stay_visible_when_configured() {
    let text = "See [[My Page]] for details";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let marker_visibility = crate::core::config::LinkTargetMarkerVisibilityConfig {
        page_link: true,
        block_ref: false,
    };
    let mapping = build_display_mapping_with_options(
        text,
        &parsed,
        None,
        &schemes_with_http_symbol(""),
        "",
        &marker_visibility,
    );

    assert_eq!(mapping.display_text, "See [[My Page]] for details");
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::PageLink);
    assert_eq!(mapping.display_spans[0].start, 4);
    assert_eq!(mapping.display_spans[0].end, 15);
}

#[test]
fn markdown_alias_page_link_ignores_marker_visibility() {
    let text = "See [Alias]([[My Page]]) for details";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let marker_visibility = crate::core::config::LinkTargetMarkerVisibilityConfig {
        page_link: true,
        block_ref: true,
    };
    let mapping = build_display_mapping_with_options(
        text,
        &parsed,
        None,
        &schemes_with_http_symbol(""),
        "",
        &marker_visibility,
    );

    assert_eq!(mapping.display_text, "See Alias for details");
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::PageLink);
}

#[test]
fn parse_logseq_video_macro_as_video_embed() {
    let text = "Demo video: {{video https://www.youtube.com/watch?v=demo}}";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::VideoEmbed);
    assert_eq!(
        extract_video_embed_url(text, &spans[0]).as_deref(),
        Some("https://www.youtube.com/watch?v=demo")
    );
}

#[test]
fn video_macro_display_mapping_uses_symbol_without_http_globe() {
    let text = "Demo video: {{video https://www.youtube.com/watch?v=demo}}";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping_with_video_symbol(text, &parsed, None, true, "🎥");

    assert_eq!(
        mapping.display_text,
        format!("Demo video: 🎥{ICON_GAP}https://www.youtube.com/watch?v=demo")
    );
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn video_macro_empty_symbol_suppresses_prefix() {
    let text = "Watch {{video https://example.com/demo}} now";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping_with_symbols(
        text,
        &parsed,
        None,
        &schemes_with_http_symbol("🌐"),
        "",
    );

    assert_eq!(mapping.display_text, "Watch https://example.com/demo now");
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn known_video_host_http_link_uses_video_symbol() {
    let text = "Watch https://youtu.be/demo later";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping_with_symbols(
        text,
        &parsed,
        None,
        &schemes_with_http_symbol("🌐"),
        "🎥",
    );

    assert_eq!(
        mapping.display_text,
        format!("Watch 🎥{ICON_GAP}https://youtu.be/demo later")
    );
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn known_video_host_markdown_link_uses_video_symbol() {
    let text = "Watch [Clip](https://www.youtube.com/watch?v=demo) later";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping_with_symbols(
        text,
        &parsed,
        None,
        &schemes_with_http_symbol("🌐"),
        "🎥",
    );

    assert_eq!(
        mapping.display_text,
        format!("Watch 🎥{ICON_GAP}Clip later")
    );
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn known_video_host_http_link_uses_no_prefix_when_video_symbol_empty() {
    let text = "Watch https://vimeo.com/123 later";
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping_with_symbols(
        text,
        &parsed,
        None,
        &schemes_with_http_symbol("🌐"),
        "",
    );

    assert_eq!(mapping.display_text, "Watch https://vimeo.com/123 later");
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::ExternalLink);
}

#[test]
fn block_ref_resolution_can_keep_markers_visible_when_configured() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test".to_string());
    let page_key = PageKey::from_name("Test");
    let target_id = doc.create_block_with_text("Resolved block");
    doc.add_root_block_to_page(&page_key, target_id);

    let text = format!("See (({target_id})) later");
    let marker_visibility = crate::core::config::LinkTargetMarkerVisibilityConfig {
        page_link: false,
        block_ref: true,
    };
    let (resolved_text, resolved_refs) = resolve_block_refs_in_text_with_visibility(
        &text,
        |id| doc.resolve_block_text(id),
        &marker_visibility,
    );
    let parsed = parse_block_format(
        BlockId::new(),
        1,
        &resolved_text,
        &LinkSchemeTable::default(),
    );
    let mapping = build_display_mapping_with_options(
        &resolved_text,
        &parsed,
        Some(&resolved_refs),
        &schemes_with_http_symbol(""),
        "",
        &marker_visibility,
    );

    assert_eq!(resolved_text, "See ((Resolved block)) later");
    assert_eq!(mapping.display_text, "See ((Resolved block)) later");
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::BlockRef);
}

#[test]
fn markdown_alias_block_ref_ignores_marker_visibility() {
    let target_id = BlockId::new();
    let text = format!("See [Alias]((({target_id}))) later");
    let block_id = BlockId::new();
    let parsed = parse_block_format(block_id, 1, &text, &LinkSchemeTable::default());
    let marker_visibility = crate::core::config::LinkTargetMarkerVisibilityConfig {
        page_link: true,
        block_ref: true,
    };
    let mapping = build_display_mapping_with_options(
        &text,
        &parsed,
        None,
        &schemes_with_http_symbol(""),
        "",
        &marker_visibility,
    );

    assert_eq!(mapping.display_text, "See Alias later");
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::BlockRef);
}

#[test]
fn video_macro_is_followable_as_http_link() {
    let text = "Demo video: {{video https://www.youtube.com/watch?v=demo}}";

    assert_eq!(
        detect_link_at_cursor(
            text,
            "Demo video: {{video ".len(),
            &LinkSchemeTable::default()
        ),
        Some(LinkTarget::Video(
            "https://www.youtube.com/watch?v=demo".to_string()
        ))
    );
    assert_eq!(
        find_first_link_in_block(text, &LinkSchemeTable::default()),
        Some(LinkTarget::Video(
            "https://www.youtube.com/watch?v=demo".to_string()
        ))
    );
    assert_eq!(
        find_link_labels_in_block(text, &LinkSchemeTable::default()),
        vec!["https://www.youtube.com/watch?v=demo".to_string()]
    );
}

// ---------- Bold + Italic (triple-star) and emphasis-wrapped links ----------

#[test]
fn test_parse_bold_italic_triple_stars() {
    let text = "This is ***bold italic*** text";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_byte, 8);
    assert_eq!(spans[0].end_byte, 25); // "***bold italic***" = 17 bytes
    assert_eq!(spans[0].style, SpanStyle::BoldItalic);
}

#[test]
fn test_parse_bold_italic_requires_non_asterisk_inside() {
    // Four asterisks must not be consumed as a triple-marked span.
    let text = "**** and **** and ``";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    // Existing behaviour: two empty bold spans and one empty code span.
    assert_eq!(spans.len(), 3);
    assert_eq!(spans[0].style, SpanStyle::Bold);
    assert_eq!(spans[1].style, SpanStyle::Bold);
    assert_eq!(spans[2].style, SpanStyle::Code);
}

#[test]
fn test_parse_bold_italic_unclosed_falls_back_to_bold() {
    // `***text**` has a triple opener but only a double closer — must not
    // produce a BoldItalic span.
    let text = "***text**";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::Bold);
    assert_eq!(spans[0].start_byte, 0);
    assert_eq!(spans[0].end_byte, 9);
}

#[test]
fn test_parse_bold_wraps_page_link() {
    let text = "See **[[My Notes]]** for details";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].style, SpanStyle::Bold);
    assert_eq!(spans[0].start_byte, 4);
    assert_eq!(spans[0].end_byte, 20); // **[[My Notes]]** = 16 bytes
    assert_eq!(spans[1].style, SpanStyle::PageLink);
    assert_eq!(spans[1].start_byte, 6);
    assert_eq!(spans[1].end_byte, 18); // [[My Notes]] = 12 bytes
}

#[test]
fn test_parse_italic_wraps_page_link() {
    let text = "See *[[My Notes]]* for details";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].style, SpanStyle::Italic);
    assert_eq!(spans[1].style, SpanStyle::PageLink);
    assert_eq!(spans[1].start_byte, 5);
    assert_eq!(spans[1].end_byte, 17);
}

#[test]
fn test_parse_bold_italic_wraps_page_link() {
    let text = "See ***[[My Notes]]*** for details";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].style, SpanStyle::BoldItalic);
    assert_eq!(spans[0].start_byte, 4);
    assert_eq!(spans[0].end_byte, 22); // ***[[My Notes]]*** = 18 bytes
    assert_eq!(spans[1].style, SpanStyle::PageLink);
    assert_eq!(spans[1].start_byte, 7);
    assert_eq!(spans[1].end_byte, 19);
}

#[test]
fn test_parse_bold_wraps_block_ref() {
    let block_id = BlockId::new();
    let uuid = block_id.as_uuid().to_string();
    let text = format!("Note **(({uuid}))** here");
    let spans = parse_inline_markup(&text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].style, SpanStyle::Bold);
    assert_eq!(spans[1].style, SpanStyle::BlockRef);
}

#[test]
fn test_parse_emphasis_does_not_nest_emphasis() {
    // `**a *b* c**` must still produce a single Bold span; the inner `*b*`
    // is not re-parsed as italic (no nested emphasis).
    let text = "**a *b* c**";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].style, SpanStyle::Bold);
    assert_eq!(spans[0].start_byte, 0);
    assert_eq!(spans[0].end_byte, 11);
}

#[test]
fn test_detect_link_under_cursor_inside_bold() {
    let text = "See **[[My Notes]]** here";
    // Cursor inside "My Notes"
    let cursor = 10;
    let link = detect_link_at_cursor(text, cursor, &LinkSchemeTable::default());
    assert_eq!(link, Some(LinkTarget::PageLink("My Notes".to_string())));
}

#[test]
fn test_display_mapping_bold_italic_hides_triple_markers() {
    let text = "See ***bold italic*** end";
    let parsed = parse_block_format(BlockId::new(), 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);

    assert_eq!(mapping.display_text, "See bold italic end");
    assert_eq!(mapping.display_spans.len(), 1);
    assert_eq!(mapping.display_spans[0].style, SpanStyle::BoldItalic);
    assert_eq!(mapping.display_spans[0].start, 4); // "See " = 4 chars
    assert_eq!(mapping.display_spans[0].end, 15); // "See bold italic" = 15 chars
}

#[test]
fn test_display_mapping_bold_link_hides_all_markers() {
    let text = "See **[[My Notes]]** end";
    let parsed = parse_block_format(BlockId::new(), 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);

    assert_eq!(mapping.display_text, "See My Notes end");
    // Bold over content range + PageLink over link content. Both map to the
    // same visible range "My Notes".
    let styles: Vec<_> = mapping.display_spans.iter().map(|s| s.style).collect();
    assert!(styles.contains(&SpanStyle::Bold));
    assert!(styles.contains(&SpanStyle::PageLink));
    for span in &mapping.display_spans {
        assert_eq!(span.start, 4); // "See " = 4 chars
        assert_eq!(span.end, 12); // "See My Notes" = 12 chars
    }
}

#[test]
fn test_display_mapping_bold_italic_link_hides_all_markers() {
    let text = "See ***[[My Notes]]*** end";
    let parsed = parse_block_format(BlockId::new(), 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);

    assert_eq!(mapping.display_text, "See My Notes end");
    let styles: Vec<_> = mapping.display_spans.iter().map(|s| s.style).collect();
    assert!(styles.contains(&SpanStyle::BoldItalic));
    assert!(styles.contains(&SpanStyle::PageLink));
    for span in &mapping.display_spans {
        assert_eq!(span.start, 4);
        assert_eq!(span.end, 12);
    }
}

#[test]
fn test_find_first_link_inside_bold() {
    let text = "Title **[[Target]]** body";
    let link = find_first_link_in_block(text, &LinkSchemeTable::default());
    assert_eq!(link, Some(LinkTarget::PageLink("Target".to_string())));
}

#[test]
fn markdown_link_with_nested_link_in_label_uses_outer_separator() {
    let text = "[see [a](x) here](https://b.com)";
    let spans = parse_inline_markup(text, &LinkSchemeTable::default());
    let outer = spans
        .iter()
        .find(|s| s.start_byte == 0)
        .expect("outer span");
    assert_eq!(outer.end_byte, text.len());

    let sep = super::inline::find_markdown_separator(text, outer);
    assert_eq!(sep, Some(16));
    assert_eq!(
        super::inline::extract_markdown_link_label(text, outer).as_deref(),
        Some("see [a](x) here")
    );
    assert_eq!(
        super::inline::extract_markdown_link_target(text, outer).as_deref(),
        Some("https://b.com")
    );
}

#[test]
fn markdown_separator_requires_paren_after_closing_bracket() {
    let text = "[a [b](c) d] tail";
    let span = Span::new(0, 12, SpanStyle::ExternalLink);
    assert_eq!(super::inline::find_markdown_separator(text, &span), None);
}

#[test]
fn markdown_separator_for_image_span() {
    let text = "![alt [x](y)](pic.png)";
    let span = Span::new(0, text.len(), SpanStyle::Image);
    assert_eq!(
        super::inline::find_markdown_separator(text, &span),
        Some(12)
    );
}

#[test]
fn display_mapping_markdown_link_with_nested_link_label() {
    let text = "[see [a](x) here](https://b.com)";
    let parsed = parse_block_format(BlockId::new(), 1, text, &LinkSchemeTable::default());
    let mapping = build_display_mapping(text, &parsed, None, false);
    assert_eq!(mapping.display_text, "see [a](x) here");
}
