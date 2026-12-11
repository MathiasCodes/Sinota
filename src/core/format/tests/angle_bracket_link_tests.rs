//! Markdown links with angle-bracket targets `[Text](<URI>)`
//! (`spec/60-content-formatting.md` §4.4.3).

use super::super::*;

const GUIDE_TEXT: &str = "Guide [Docs](<http://host/A Guide (v2).html>) here";
const GUIDE_LINK: &str = "[Docs](<http://host/A Guide (v2).html>)";
const GUIDE_TARGET: &str = "http://host/A Guide (v2).html";

fn link_spans(text: &str) -> Vec<(&str, SpanStyle)> {
    parse_inline_markup(text, &LinkSchemeTable::default())
        .into_iter()
        .filter(|span| span.style != SpanStyle::Plain)
        .map(|span| (&text[span.start_byte..span.end_byte], span.style))
        .collect()
}

fn display_mapping(text: &str) -> DisplayMapping {
    let parsed = parse_block_format(BlockId::new(), 1, text, &LinkSchemeTable::default());
    build_display_mapping(text, &parsed, None, false)
}

/// Display text of every external-link display span.
fn displayed_external_links(mapping: &DisplayMapping) -> Vec<&str> {
    mapping
        .display_spans
        .iter()
        .filter(|span| span.style == SpanStyle::ExternalLink)
        .map(|span| &mapping.display_text[span.start..span.end])
        .collect()
}

#[test]
fn angle_bracket_target_with_spaces_is_one_external_link_span() {
    assert_eq!(
        link_spans(GUIDE_TEXT),
        vec![(GUIDE_LINK, SpanStyle::ExternalLink)]
    );
}

#[test]
fn angle_bracket_link_displays_label_only() {
    let mapping = display_mapping(GUIDE_TEXT);

    assert_eq!(mapping.display_text, "Guide Docs here");
    assert_eq!(displayed_external_links(&mapping), vec!["Docs"]);
}

#[test]
fn angle_bracket_target_is_detected_without_brackets() {
    let table = LinkSchemeTable::default();
    let in_label = GUIDE_TEXT.find("Docs").unwrap() + 1;
    let in_target = GUIDE_TEXT.find("A Guide").unwrap() + 3;

    for offset in [in_label, in_target] {
        assert_eq!(
            detect_link_at_cursor(GUIDE_TEXT, offset, &table),
            Some(LinkTarget::HttpLink(GUIDE_TARGET.to_string()))
        );
    }
    assert_eq!(
        find_links_in_block(GUIDE_TEXT, &table),
        vec![LinkTarget::HttpLink(GUIDE_TARGET.to_string())]
    );
    assert_eq!(find_link_labels_in_block(GUIDE_TEXT, &table), vec!["Docs"]);
    assert_eq!(single_bare_external_link_target(GUIDE_LINK, &table), None);
}

#[test]
fn empty_label_falls_back_to_target_without_brackets() {
    let text = "Plain [](<http://host/A Guide.html>)";
    let mapping = display_mapping(text);

    assert_eq!(mapping.display_text, "Plain http://host/A Guide.html");
    assert_eq!(
        displayed_external_links(&mapping),
        vec!["http://host/A Guide.html"]
    );
    assert_eq!(
        find_link_labels_in_block(text, &LinkSchemeTable::default()),
        vec!["http://host/A Guide.html"]
    );
}

#[test]
fn backslash_inside_angle_brackets_is_kept() {
    let text = r"[](<http://h/a\b c.html>)";
    let target = r"http://h/a\b c.html";

    assert_eq!(display_mapping(text).display_text, target);
    assert_eq!(
        find_links_in_block(text, &LinkSchemeTable::default()),
        vec![LinkTarget::HttpLink(target.to_string())]
    );
}

#[test]
fn unbalanced_parentheses_inside_angle_brackets_are_allowed() {
    let table = LinkSchemeTable::default();
    for (text, target) in [
        ("[a](<http://h/x(1.html>) b", "http://h/x(1.html"),
        ("[a](<http://h/x)1.html>) b", "http://h/x)1.html"),
    ] {
        assert_eq!(
            find_links_in_block(text, &table),
            vec![LinkTarget::HttpLink(target.to_string())],
            "{text}"
        );
        assert_eq!(display_mapping(text).display_text, "a b", "{text}");
    }
}

#[test]
fn tab_inside_angle_brackets_is_allowed() {
    let text = "[a](<http://h/x\ty.html>)";
    assert_eq!(
        find_links_in_block(text, &LinkSchemeTable::default()),
        vec![LinkTarget::HttpLink("http://h/x\ty.html".to_string())]
    );
}

#[test]
fn configured_scheme_in_angle_brackets_is_external_link() {
    let table = crate::core::config::LinksConfig {
        schemes: [("onenote".to_string(), String::new())].into(),
    }
    .resolve_schemes()
    .table;
    let text = "[Notes](<onenote:https://x/My Notes.one#A>)";

    assert_eq!(
        find_links_in_block(text, &table),
        vec![LinkTarget::HttpLink(
            "onenote:https://x/My Notes.one#A".to_string()
        )]
    );
}

#[test]
fn rejected_angle_bracket_forms_are_not_markdown_links() {
    for text in [
        // `>` not immediately followed by `)`
        "[a](<http://h/x> y)",
        // `<` inside
        "[a](<http://h/<x>)",
        // line break inside
        "[a](<http://h/x\ny>)",
        // target that is not an external URI
        "[a](<[[Page]]>)",
        "[a](<no scheme>)",
        "[a](<>)",
        // unterminated
        "[a](<http://h/x",
    ] {
        let markdown_link = link_spans(text)
            .into_iter()
            .any(|(raw, _)| raw.starts_with("[a]"));
        assert!(!markdown_link, "{text:?} must not be a Markdown link");
    }
}

#[test]
fn rejected_angle_bracket_form_keeps_bare_link_detection() {
    let text = "[a](<http://h/x> y)";
    assert_eq!(
        find_links_in_block(text, &LinkSchemeTable::default()),
        vec![LinkTarget::HttpLink("http://h/x".to_string())]
    );
}

#[test]
fn edit_mode_styles_full_angle_bracket_syntax_as_one_span() {
    // Edit mode renders the raw text with the inline spans unchanged.
    let spans = parse_inline_markup(GUIDE_TEXT, &LinkSchemeTable::default());
    let start = GUIDE_TEXT.find('[').unwrap();
    assert_eq!(
        spans,
        vec![Span::new(
            start,
            start + GUIDE_LINK.len(),
            SpanStyle::ExternalLink
        )]
    );
}

#[test]
fn angle_bracket_link_shows_http_scheme_symbol_before_label() {
    let text = "[Docs](<http://host/A Guide.html>)";
    let table = LinkSchemeTable::default();
    let parsed = parse_block_format(BlockId::new(), 1, text, &table);
    let mapping = build_display_mapping_with_symbols(text, &parsed, None, &table, "▶");

    assert_eq!(mapping.display_text, "🌐\u{00A0}Docs");
}
