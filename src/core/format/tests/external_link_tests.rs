//! External link detection and rendering (`spec/60-content-formatting.md`
//! §4.4.2, §4.4.3).

use super::super::*;
use crate::core::config::LinksConfig;

const ONENOTE_LINK: &str =
    "onenote:https://d.docs.live.net/abc/Notes.one#Meeting&section-id={1A-2B}&end";

fn schemes(entries: &[(&str, &str)]) -> LinkSchemeTable {
    let config = LinksConfig {
        schemes: entries
            .iter()
            .map(|(scheme, symbol)| (scheme.to_string(), symbol.to_string()))
            .collect(),
    };
    config.resolve_schemes().table
}

fn with_onenote() -> LinkSchemeTable {
    schemes(&[("onenote", "📓")])
}

/// Raw text of every external link span.
fn external_links<'a>(text: &'a str, schemes: &LinkSchemeTable) -> Vec<&'a str> {
    parse_inline_markup(text, schemes)
        .into_iter()
        .filter(|span| span.style == SpanStyle::ExternalLink)
        .map(|span| &text[span.start_byte..span.end_byte])
        .collect()
}

fn display_text(text: &str, schemes: &LinkSchemeTable, video_symbol: &str) -> String {
    let parsed = parse_block_format(BlockId::new(), 1, text, schemes);
    build_display_mapping_with_symbols(text, &parsed, None, schemes, video_symbol).display_text
}

// --- Detection: scheme rule -------------------------------------------------

#[test]
fn note_colon_text_is_not_a_link() {
    let table = schemes(&[("note", "")]);
    assert!(external_links("Note: see agenda", &table).is_empty());
}

#[test]
fn logseq_property_is_not_a_link() {
    let table = schemes(&[("key", "")]);
    assert!(external_links("key:: value", &table).is_empty());
}

#[test]
fn scheme_glued_to_preceding_word_is_not_a_link() {
    assert!(external_links("Xonenote:page", &with_onenote()).is_empty());
}

#[test]
fn scheme_inside_parentheses_excludes_closing_paren() {
    assert_eq!(
        external_links("(onenote:page)", &with_onenote()),
        ["onenote:page"]
    );
}

#[test]
fn unconfigured_scheme_without_slashes_is_not_a_link() {
    assert!(external_links("onenote:page", &LinkSchemeTable::default()).is_empty());
}

#[test]
fn configured_onenote_link_wins_over_embedded_https() {
    let text = format!("See {ONENOTE_LINK} now");
    assert_eq!(external_links(&text, &with_onenote()), [ONENOTE_LINK]);
}

#[test]
fn unconfigured_onenote_link_leaves_embedded_https_as_link() {
    let text = format!("See {ONENOTE_LINK} now");
    assert_eq!(
        external_links(&text, &LinkSchemeTable::default()),
        ["https://d.docs.live.net/abc/Notes.one#Meeting&section-id={1A-2B}&end"]
    );
}

#[test]
fn mailto_excludes_trailing_period() {
    assert_eq!(
        external_links(
            "Write to mailto:max@example.com.",
            &LinkSchemeTable::default()
        ),
        ["mailto:max@example.com"]
    );
}

#[test]
fn tel_excludes_trailing_exclamation_mark() {
    assert_eq!(
        external_links("Call tel:+49301234567!", &LinkSchemeTable::default()),
        ["tel:+49301234567"]
    );
}

#[test]
fn scheme_rule_is_case_insensitive() {
    assert_eq!(
        external_links("MAILTO:max@example.com", &LinkSchemeTable::default()),
        ["MAILTO:max@example.com"]
    );
}

#[test]
fn scheme_rule_needs_non_space_after_colon() {
    assert!(external_links("mailto: max", &LinkSchemeTable::default()).is_empty());
    assert!(external_links("mailto:", &LinkSchemeTable::default()).is_empty());
    assert!(external_links("mailto:.", &LinkSchemeTable::default()).is_empty());
}

#[test]
fn scheme_rule_link_ends_at_angle_brackets_and_quotes() {
    let table = LinkSchemeTable::default();
    assert_eq!(external_links("<tel:123>", &table), ["tel:123"]);
    assert_eq!(external_links("\"tel:123\"", &table), ["tel:123"]);
}

#[test]
fn scheme_rule_keeps_balanced_brackets() {
    assert_eq!(
        external_links("onenote:page(1) and onenote:x]", &with_onenote()),
        ["onenote:page(1)", "onenote:x"]
    );
}

#[test]
fn configured_scheme_with_slashes_uses_scheme_rule() {
    assert_eq!(
        external_links("Open msteams://chat/1.", &schemes(&[("msteams", "")])),
        ["msteams://chat/1"]
    );
}

// --- Detection: linkify URLs and e-mail addresses ---------------------------

#[test]
fn bare_email_and_mailto_are_separate_links() {
    assert_eq!(
        external_links(
            "Mail max@example.com or mailto:team@example.com",
            &LinkSchemeTable::default()
        ),
        ["max@example.com", "mailto:team@example.com"]
    );
}

#[test]
fn email_inside_url_is_not_a_separate_link() {
    assert_eq!(
        external_links(
            "Go https://user@example.com/ now",
            &LinkSchemeTable::default()
        ),
        ["https://user@example.com/"]
    );
}

#[test]
fn email_without_dot_in_domain_is_not_a_link() {
    assert!(external_links("max@localhost", &LinkSchemeTable::default()).is_empty());
}

#[test]
fn any_hierarchical_scheme_is_a_link() {
    assert_eq!(
        external_links(
            "Mirror ftp://ftp.example.com/file.txt",
            &LinkSchemeTable::default()
        ),
        ["ftp://ftp.example.com/file.txt"]
    );
}

#[test]
fn url_edge_cases_keep_linkify_trimming() {
    let table = LinkSchemeTable::default();
    assert_eq!(
        external_links("See https://example.com.", &table),
        ["https://example.com"]
    );
    assert_eq!(
        external_links("(https://example.com)", &table),
        ["https://example.com"]
    );
    assert_eq!(
        external_links("https://example.com?q=test", &table),
        ["https://example.com?q=test"]
    );
}

#[test]
fn bare_email_target_is_mailto_uri() {
    assert_eq!(
        find_links_in_block("Mail max@example.com", &LinkSchemeTable::default()),
        [LinkTarget::HttpLink("mailto:max@example.com".to_string())]
    );
}

// --- Markdown link targets ---------------------------------------------------

#[test]
fn markdown_mailto_target_is_external_link() {
    let text = "[Mail](mailto:a@example.com)";
    let table = LinkSchemeTable::default();
    assert_eq!(external_links(text, &table), [text]);
    assert_eq!(
        find_links_in_block(text, &table),
        [LinkTarget::HttpLink("mailto:a@example.com".to_string())]
    );
}

#[test]
fn markdown_configured_scheme_target_is_external_link() {
    let text = "[x](onenote:https://d.docs.live.net/abc/Notes.one#Meeting&end)";
    let table = with_onenote();
    assert_eq!(external_links(text, &table), [text]);
    assert_eq!(
        detect_link_at_cursor(text, 1, &table),
        Some(LinkTarget::HttpLink(
            "onenote:https://d.docs.live.net/abc/Notes.one#Meeting&end".to_string()
        ))
    );
}

#[test]
fn markdown_unconfigured_scheme_target_leaves_embedded_https_link() {
    let text = "[x](onenote:https://d.docs.live.net/abc/Notes.one#Meeting&end)";
    assert_eq!(
        external_links(text, &LinkSchemeTable::default()),
        ["https://d.docs.live.net/abc/Notes.one#Meeting&end"]
    );
}

#[test]
fn markdown_any_hierarchical_scheme_target_is_external_link() {
    let text = "[file](ftp://ftp.example.com/file.txt)";
    assert_eq!(external_links(text, &LinkSchemeTable::default()), [text]);
}

#[test]
fn markdown_scheme_without_body_is_not_external_link() {
    assert!(external_links("[x](mailto:)", &LinkSchemeTable::default()).is_empty());
}

// --- Symbols -----------------------------------------------------------------

#[test]
fn default_symbols_for_email_mailto_and_tel() {
    let table = LinkSchemeTable::default();
    assert_eq!(
        display_text(
            "Mail max@example.com or mailto:team@example.com",
            &table,
            "▶"
        ),
        "Mail ✉\u{00A0}max@example.com or ✉\u{00A0}mailto:team@example.com"
    );
    assert_eq!(
        display_text("Hotline tel:+49301234567", &table, "▶"),
        "Hotline ☎\u{00A0}tel:+49301234567"
    );
}

#[test]
fn configured_symbol_for_markdown_link() {
    assert_eq!(
        display_text(
            "Notes [Meeting](onenote:https://d.docs.live.net/x/Notes.one#Meeting&end)",
            &with_onenote(),
            "▶"
        ),
        "Notes 📓\u{00A0}Meeting"
    );
}

#[test]
fn overridden_symbol_replaces_default() {
    let table = schemes(&[("mailto", "📧")]);
    assert_eq!(
        display_text("Mail max@example.com", &table, "▶"),
        "Mail 📧\u{00A0}max@example.com"
    );
}

#[test]
fn empty_symbol_inserts_nothing() {
    let table = schemes(&[("tel", "")]);
    assert_eq!(display_text("Call tel:123", &table, "▶"), "Call tel:123");
}

#[test]
fn unlisted_scheme_gets_no_symbol() {
    let table = LinkSchemeTable::default();
    let text = "Mirror ftp://ftp.example.com/file.txt";
    let parsed = parse_block_format(BlockId::new(), 1, text, &table);
    let mapping = build_display_mapping_with_symbols(text, &parsed, None, &table, "▶");

    assert_eq!(mapping.display_text, text);
    assert_eq!(
        mapping.display_spans,
        [DisplaySpan::new(7, text.len(), SpanStyle::ExternalLink)]
    );
}

#[test]
fn video_host_uses_video_symbol_instead_of_scheme_symbol() {
    let table = LinkSchemeTable::default();
    assert_eq!(
        display_text("Watch https://youtu.be/demo later", &table, "🎥"),
        "Watch 🎥\u{00A0}https://youtu.be/demo later"
    );
}

#[test]
fn non_link_text_renders_unchanged() {
    let table = with_onenote();
    let text = "Note: see agenda";
    let parsed = parse_block_format(BlockId::new(), 1, text, &table);
    let mapping = build_display_mapping_with_symbols(text, &parsed, None, &table, "▶");

    assert_eq!(mapping.display_text, text);
    assert!(mapping.display_spans.is_empty());
}

// --- Bare e-mail narrowing (§4.4.2 item 3) -------------------------------------

/// Style and raw text of every span.
fn spans(text: &str) -> Vec<(SpanStyle, &str)> {
    parse_inline_markup(text, &LinkSchemeTable::default())
        .into_iter()
        .map(|span| (span.style, &text[span.start_byte..span.end_byte]))
        .collect()
}

fn mailto(address: &str) -> Vec<LinkTarget> {
    vec![LinkTarget::HttpLink(format!("mailto:{address}"))]
}

#[test]
fn email_in_inline_code_stays_code() {
    assert_eq!(
        spans("`max@example.com`"),
        [(SpanStyle::Code, "`max@example.com`")]
    );
}

#[test]
fn email_in_bold_is_bold_text_containing_link() {
    assert_eq!(
        spans("**max@example.com**"),
        [
            (SpanStyle::Bold, "**max@example.com**"),
            (SpanStyle::ExternalLink, "max@example.com"),
        ]
    );
}

#[test]
fn email_in_italic_is_italic_text_containing_link() {
    assert_eq!(
        spans("*max@example.com*"),
        [
            (SpanStyle::Italic, "*max@example.com*"),
            (SpanStyle::ExternalLink, "max@example.com"),
        ]
    );
}

#[test]
fn tag_followed_by_at_domain_stays_tag() {
    assert_eq!(spans("See #tag@example.com"), [(SpanStyle::Tag, "#tag")]);
}

#[test]
fn german_quoted_email_links_address_only() {
    let text = "Mail „max@example.com“ now";
    assert_eq!(
        external_links(text, &LinkSchemeTable::default()),
        ["max@example.com"]
    );
    assert_eq!(
        find_links_in_block(text, &LinkSchemeTable::default()),
        mailto("max@example.com")
    );
}

#[test]
fn single_quoted_email_links_address_only() {
    let text = "Mail 'max@example.com' now";
    assert_eq!(
        external_links(text, &LinkSchemeTable::default()),
        ["max@example.com"]
    );
    assert_eq!(
        find_links_in_block(text, &LinkSchemeTable::default()),
        mailto("max@example.com")
    );
}

#[test]
fn email_followed_by_colon_and_path_is_not_a_link() {
    assert!(external_links("git@github.com:org/repo.git", &LinkSchemeTable::default()).is_empty());
}

#[test]
fn email_followed_by_colon_and_space_is_a_link() {
    assert_eq!(
        external_links("Mail max@example.com: Danke", &LinkSchemeTable::default()),
        ["max@example.com"]
    );
}
