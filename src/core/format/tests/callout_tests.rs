use super::*;

fn callout(text: &str) -> Option<(CalloutKind, usize)> {
    detect_callout(text).map(|info| (info.kind, info.content_start))
}

#[test]
fn recognises_all_five_kinds_with_content_start() {
    assert_eq!(callout("NOTE: x"), Some((CalloutKind::Note, 6)));
    assert_eq!(callout("TIP: x"), Some((CalloutKind::Tip, 5)));
    assert_eq!(callout("IMPORTANT: x"), Some((CalloutKind::Important, 11)));
    assert_eq!(callout("WARNING: x"), Some((CalloutKind::Warning, 9)));
    assert_eq!(callout("CAUTION: x"), Some((CalloutKind::Caution, 9)));
}

#[test]
fn empty_and_multiline_callouts_are_recognised() {
    assert_eq!(callout("WARNING: "), Some((CalloutKind::Warning, 9)));
    assert_eq!(callout("CAUTION: a\nb"), Some((CalloutKind::Caution, 9)));
}

#[test]
fn near_misses_are_not_callouts() {
    for text in [
        "Note: x",
        "NOTE:x",
        "NOTE:: x",
        " NOTE: x",
        "TODO NOTE: x",
        "NOTES: x",
        "WARNING:",
        "",
    ] {
        assert_eq!(callout(text), None, "{text:?}");
    }
}

#[test]
fn callout_with_todo_content_is_not_a_task() {
    let parsed = parse_block_format(
        BlockId::new(),
        1,
        "WARNING: TODO x",
        &LinkSchemeTable::default(),
    );
    assert_eq!(
        parsed.callout.map(|info| info.kind),
        Some(CalloutKind::Warning)
    );
    assert!(parsed.task_status.is_none());
}

#[test]
fn task_with_callout_keyword_is_not_a_callout() {
    let parsed = parse_block_format(
        BlockId::new(),
        1,
        "TODO WARNING: x",
        &LinkSchemeTable::default(),
    );
    assert!(parsed.callout.is_none());
    assert!(parsed.task_status.is_some());
}

fn callout_mapping(text: &str, replacement: &str) -> DisplayMapping {
    let schemes = LinkSchemeTable::default();
    let parsed = parse_block_format(BlockId::new(), 1, text, &schemes);
    let info = parsed.callout.expect("callout fixture");
    let mut mapping = build_display_mapping(text, &parsed, None, false);
    mapping.replace_raw_prefix(info.content_start, replacement);
    mapping
}

#[test]
fn replace_raw_prefix_maps_inserted_text_to_first_byte_after_marker() {
    let mapping = callout_mapping("WARNING: a **b**", "⚡ Warnung: ");
    let prefix = "⚡ Warnung: ".len();
    assert_eq!(mapping.display_text, "⚡ Warnung: a b");
    assert_eq!(mapping.display_to_raw.len(), mapping.display_text.len() + 1);
    assert!(mapping.display_to_raw[..prefix].iter().all(|raw| *raw == 9));
    assert_eq!(mapping.display_to_raw[prefix], 9);
    assert_eq!(mapping.display_to_raw[prefix + 2], 9 + 4);
    assert_eq!(mapping.display_to_raw[mapping.display_text.len()], 16);
}

#[test]
fn replace_raw_prefix_shifts_raw_to_display_and_spans() {
    let mapping = callout_mapping("NOTE: a **b**", "Hinweis: ");
    let prefix = "Hinweis: ".len();
    assert_eq!(mapping.raw_to_display[0], prefix);
    assert_eq!(mapping.raw_to_display[6], prefix);
    assert_eq!(mapping.raw_to_display[6 + 4], prefix + 2);
    assert_eq!(mapping.raw_to_display[13], mapping.display_text.len());
    assert_eq!(mapping.display_text, "Hinweis: a b");
    assert_eq!(
        mapping.display_spans,
        vec![DisplaySpan::new(prefix + 2, prefix + 3, SpanStyle::Bold)]
    );
}

#[test]
fn replace_raw_prefix_supports_empty_callout_and_empty_replacement() {
    let mapping = callout_mapping("TIP: ", "Tipp: ");
    assert_eq!(mapping.display_text, "Tipp: ");
    assert_eq!(mapping.display_to_raw.last(), Some(&5));
    let mapping = callout_mapping("TIP: x", "");
    assert_eq!(mapping.display_text, "x");
    assert_eq!(mapping.display_to_raw, vec![5, 6]);
}
