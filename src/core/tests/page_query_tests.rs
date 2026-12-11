use crate::core::document::{Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::page_query::{
    PageCandidateOrigin, PageMatchSource, PageMatchTier, PageQueryOptions,
    existing_page_candidates, format_ambiguity_opening_warning, format_ambiguity_warning,
    resolve_page_query, resolve_page_query_with_index, should_warn_on_ambiguity,
};

#[test]
fn existing_page_candidates_expose_existing_origin() {
    let mut doc = Document::new();
    doc.get_or_create_page("Alpha".to_string());
    doc.get_or_create_page("Beta".to_string());

    let candidates = existing_page_candidates(&doc, PageQueryOptions::default());
    assert_eq!(candidates.len(), 2);
    assert!(
        candidates
            .iter()
            .all(|candidate| candidate.origin == PageCandidateOrigin::Existing)
    );
}

#[test]
fn resolve_page_query_ranks_exact_over_prefix_over_substring() {
    let mut doc = Document::new();

    let exact_key = PageKey::from_name("Alpha");
    doc.get_or_create_page("Alpha".to_string());

    let prefix_key = PageKey::from_name("Alpha Project");
    doc.get_or_create_page("Alpha Project".to_string());

    let substring_key = PageKey::from_name("My Alpha Notes");
    doc.get_or_create_page("My Alpha Notes".to_string());

    let resolved = resolve_page_query(&doc, "alpha", PageQueryOptions::default());

    assert_eq!(
        resolved.selected.as_ref().map(|m| m.page_key.clone()),
        Some(exact_key.clone())
    );
    assert_eq!(resolved.all_matches.len(), 3);
    assert_eq!(resolved.all_matches[0].tier, PageMatchTier::Exact);
    assert_eq!(resolved.all_matches[0].page_key, exact_key);
    assert_eq!(resolved.all_matches[1].tier, PageMatchTier::Prefix);
    assert_eq!(resolved.all_matches[1].page_key, prefix_key);
    assert_eq!(resolved.all_matches[2].tier, PageMatchTier::Substring);
    assert_eq!(resolved.all_matches[2].page_key, substring_key);
}

#[test]
fn resolve_page_query_name_and_alias_have_same_priority() {
    let mut doc = Document::new();
    let name_page_key = PageKey::from_name("Alpha");
    doc.get_or_create_page("Alpha".to_string());

    let alias_page_key = PageKey::from_name("Project");
    doc.get_or_create_page("Project".to_string());
    doc.add_property_block(&alias_page_key, "alias:: Alpha");

    let resolved = resolve_page_query(&doc, "alpha", PageQueryOptions::default());
    assert!(resolved.is_ambiguous);
    assert_eq!(resolved.top_tier_matches.len(), 2);
    assert_eq!(
        resolved.selected.as_ref().map(|m| m.page_key.clone()),
        Some(name_page_key.clone())
    );
    assert_eq!(
        resolved
            .all_matches
            .iter()
            .find(|m| m.page_key == name_page_key)
            .map(|m| m.source),
        Some(PageMatchSource::Name)
    );
    assert_eq!(
        resolved
            .all_matches
            .iter()
            .find(|m| m.page_key == alias_page_key)
            .map(|m| m.source),
        Some(PageMatchSource::Alias)
    );
}

#[test]
fn resolve_page_query_tie_breaks_alphabetically_by_display_name() {
    let mut doc = Document::new();
    let first_key = PageKey::from_name("Alpha A");
    doc.get_or_create_page("Alpha A".to_string());

    let second_key = PageKey::from_name("Alpha B");
    doc.get_or_create_page("Alpha B".to_string());

    let resolved = resolve_page_query(&doc, "alpha", PageQueryOptions::default());
    assert!(resolved.is_ambiguous);
    assert_eq!(
        resolved.selected.as_ref().map(|m| m.page_key.clone()),
        Some(first_key.clone())
    );
    assert_eq!(resolved.top_tier_matches[0].page_key, first_key);
    assert_eq!(resolved.top_tier_matches[1].page_key, second_key);
}

#[test]
fn resolve_page_query_respects_page_filters() {
    let mut doc = Document::new();
    doc.get_or_create_page("default".to_string());

    let journal_key = PageKey::from_name("2026_02_11");
    doc.get_or_create_page_with_key(journal_key.clone(), "2026-02-11".to_string());

    let normal_key = PageKey::from_name("Project Notes");
    doc.get_or_create_page("Project Notes".to_string());

    let options = PageQueryOptions {
        include_default_page: false,
        include_journal_pages: false,
        include_virtual_targets: false,
        include_tag_targets: false,
    };
    let resolved = resolve_page_query(&doc, "2026", options);
    assert!(resolved.selected.is_none());

    let resolved = resolve_page_query(&doc, "project", options);
    assert_eq!(
        resolved.selected.as_ref().map(|m| m.page_key.clone()),
        Some(normal_key)
    );
}

#[test]
fn resolve_page_query_returns_empty_for_no_match_or_empty_query() {
    let mut doc = Document::new();
    doc.get_or_create_page("Project Notes".to_string());

    let empty_query = resolve_page_query(&doc, "   ", PageQueryOptions::default());
    assert!(empty_query.selected.is_none());
    assert!(empty_query.all_matches.is_empty());
    assert!(!empty_query.is_ambiguous);

    let no_match = resolve_page_query(&doc, "missing", PageQueryOptions::default());
    assert!(no_match.selected.is_none());
    assert!(no_match.all_matches.is_empty());
    assert!(!no_match.is_ambiguous);
}

#[test]
fn ambiguity_warning_format_is_stable() {
    assert_eq!(
        format_ambiguity_warning("  shared alias  "),
        "Ambiguous page match for 'shared alias'"
    );
    assert_eq!(
        format_ambiguity_opening_warning("shared alias", "Alpha Page"),
        "Ambiguous page match for 'shared alias': opening 'Alpha Page'"
    );
}

#[test]
fn ambiguity_warning_only_for_exact_alias_name_collisions() {
    let mut doc = Document::new();
    let alpha_key = PageKey::from_name("Alpha Page");
    doc.get_or_create_page("Alpha Page".to_string());
    doc.add_property_block(&alpha_key, "alias:: Shared");

    let beta_key = PageKey::from_name("Beta Page");
    doc.get_or_create_page("Beta Page".to_string());
    doc.add_property_block(&beta_key, "alias:: Shared");

    let exact = resolve_page_query(&doc, "shared", PageQueryOptions::default());
    assert!(exact.is_ambiguous);
    assert!(should_warn_on_ambiguity(&exact));

    let prefix = resolve_page_query(&doc, "s", PageQueryOptions::default());
    assert!(!should_warn_on_ambiguity(&prefix));
}

#[test]
fn resolve_page_query_with_index_includes_virtual_targets_when_enabled() {
    let mut doc = Document::new();
    let host_key = PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());

    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "See [[Virtual Target]]");
    doc.add_root_block_to_page(&host_key, block);

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let options = PageQueryOptions {
        include_default_page: false,
        include_journal_pages: false,
        include_virtual_targets: true,
        include_tag_targets: false,
    };
    let resolved = resolve_page_query_with_index(&doc, Some(&index), "virtual", options);
    let selected = resolved.selected.expect("virtual match expected");
    assert_eq!(selected.page_key, PageKey::from_name("Virtual Target"));
    assert_eq!(selected.display_name, "Virtual Target");
    assert_eq!(selected.origin, PageCandidateOrigin::Virtual);
}

#[test]
fn resolve_page_query_prefers_existing_over_virtual_on_tier_tie() {
    let mut doc = Document::new();
    let host_key = PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());
    doc.get_or_create_page("Shared Team".to_string());

    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "See [[shared copy]]");
    doc.add_root_block_to_page(&host_key, block);

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let options = PageQueryOptions {
        include_default_page: false,
        include_journal_pages: false,
        include_virtual_targets: true,
        include_tag_targets: false,
    };
    let resolved = resolve_page_query_with_index(&doc, Some(&index), "shared", options);
    let selected = resolved.selected.expect("match expected");
    assert_eq!(resolved.top_tier_matches.len(), 2);
    assert!(
        resolved
            .top_tier_matches
            .iter()
            .any(|m| m.origin == PageCandidateOrigin::Virtual)
    );
    assert_eq!(selected.page_key, PageKey::from_name("Shared Team"));
    assert_eq!(selected.origin, PageCandidateOrigin::Existing);
}

#[test]
fn resolve_page_query_with_index_dedupes_existing_virtual_overlap() {
    let mut doc = Document::new();
    let host_key = PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());
    doc.get_or_create_page("Alpha".to_string());

    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "See [[alpha]]");
    doc.add_root_block_to_page(&host_key, block);

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let options = PageQueryOptions {
        include_default_page: false,
        include_journal_pages: false,
        include_virtual_targets: true,
        include_tag_targets: false,
    };
    let resolved = resolve_page_query_with_index(&doc, Some(&index), "alpha", options);
    assert_eq!(resolved.all_matches.len(), 1);
    assert_eq!(
        resolved.all_matches[0].page_key,
        PageKey::from_name("Alpha")
    );
    assert_eq!(
        resolved.all_matches[0].origin,
        PageCandidateOrigin::Existing
    );
}

#[test]
fn resolve_page_query_with_index_includes_namespace_targets_when_enabled() {
    let mut doc = Document::new();
    doc.get_or_create_page("Project/Alpha".to_string());
    doc.get_or_create_page("Project/Beta/Notes".to_string());

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let options = PageQueryOptions {
        include_default_page: false,
        include_journal_pages: false,
        include_virtual_targets: true,
        include_tag_targets: false,
    };
    let resolved = resolve_page_query_with_index(&doc, Some(&index), "project", options);
    let selected = resolved.selected.expect("namespace target expected");
    assert_eq!(selected.page_key, PageKey::from_name("Project"));
    assert_eq!(selected.origin, PageCandidateOrigin::Virtual);
}

#[test]
fn resolve_page_query_with_index_includes_tag_targets_when_enabled() {
    let mut doc = Document::new();
    let host_key = PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());

    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "Discuss #Meeting");
    doc.add_root_block_to_page(&host_key, block);

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let options = PageQueryOptions {
        include_default_page: false,
        include_journal_pages: false,
        include_virtual_targets: true,
        include_tag_targets: true,
    };
    let resolved = resolve_page_query_with_index(&doc, Some(&index), "tag:meet", options);
    let selected = resolved.selected.expect("tag target expected");
    assert_eq!(selected.page_key, PageKey::from_name("tag:meeting"));
    assert_eq!(selected.display_name, "tag:meeting");
    assert_eq!(selected.origin, PageCandidateOrigin::Virtual);
}

#[test]
fn resolve_page_query_with_index_excludes_tag_targets_when_disabled() {
    let mut doc = Document::new();
    let host_key = PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());

    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "Discuss #Meeting");
    doc.add_root_block_to_page(&host_key, block);

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let options = PageQueryOptions {
        include_default_page: false,
        include_journal_pages: false,
        include_virtual_targets: true,
        include_tag_targets: false,
    };
    let resolved = resolve_page_query_with_index(&doc, Some(&index), "tag:meet", options);
    assert!(resolved.selected.is_none());
    assert!(resolved.all_matches.is_empty());
}
