use crate::core::document::{Document, PageKey};

#[test]
fn test_get_aliases_for_lookup_splits_trims_and_canonicalizes() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("Project Alpha");
    document.get_or_create_page("Project Alpha".to_string());

    document.add_property_block(
        &page_key,
        "alias::  Alpha Team  , ALPHA   Team,  ,  Road Map  ",
    );
    document.add_property_block(&page_key, "Alias:: Legacy Alpha");
    document.add_property_block(&page_key, "tags:: project");

    // Stop property parsing at first content block.
    let content = document.create_block();
    document
        .get_block_mut(&content)
        .unwrap()
        .insert_text(0, "Content block");
    document.add_root_block_to_page(&page_key, content);

    let aliases: Vec<String> = document
        .get_aliases_for_lookup(&page_key)
        .iter()
        .map(|k| k.as_str().to_string())
        .collect();

    assert_eq!(
        aliases,
        vec!["alpha team", "alpha team", "road map", "legacy alpha"]
    );
}

#[test]
fn test_get_aliases_for_lookup_ignores_journal_pages() {
    let mut document = Document::new();
    let journal_key = PageKey::from_name("2026_02_11");
    document.get_or_create_page_with_key(journal_key.clone(), "2026-02-11".to_string());
    document.add_property_block(&journal_key, "alias:: Standup");

    let aliases = document.get_aliases_for_lookup(&journal_key);
    assert!(aliases.is_empty());
}

#[test]
fn test_get_aliases_for_lookup_missing_page_returns_empty() {
    let document = Document::new();
    let page_key = PageKey::from_name("missing");

    let aliases = document.get_aliases_for_lookup(&page_key);
    assert!(aliases.is_empty());
}
