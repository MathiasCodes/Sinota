use super::super::*;
use crate::core::autocomplete::{
    PageLinkSuggestionKind, property_key_suggestions, property_value_suggestions, tag_suggestions,
    visible_tag_suggestions,
};
use crate::core::index::LinkIndex;

fn is_non_create(kind: &PageLinkSuggestionKind) -> bool {
    !matches!(kind, PageLinkSuggestionKind::CreateNew)
}

#[test]
fn suggestions_match_case_insensitive_substrings() {
    let mut doc = document::Document::new();
    doc.get_or_create_page("Project Notes".to_string());
    doc.get_or_create_page("My Proposal".to_string());
    doc.get_or_create_page("Daily".to_string());

    let results = autocomplete::page_link_suggestions(&doc, "pro");
    let titles: Vec<String> = results
        .into_iter()
        .filter(|item| is_non_create(&item.kind))
        .map(|item| item.title)
        .collect();

    assert_eq!(titles, vec!["Project Notes", "My Proposal"]);
}

#[test]
fn suggestions_sort_prefix_before_contains() {
    let mut doc = document::Document::new();
    doc.get_or_create_page("Project".to_string());
    doc.get_or_create_page("Approach".to_string());
    doc.get_or_create_page("My Proposal".to_string());

    let results = autocomplete::page_link_suggestions(&doc, "pro");
    let titles: Vec<String> = results
        .into_iter()
        .filter(|item| is_non_create(&item.kind))
        .map(|item| item.title)
        .collect();

    assert_eq!(titles, vec!["Project", "Approach", "My Proposal"]);
}

#[test]
fn create_entry_shown_when_no_exact_match() {
    let mut doc = document::Document::new();
    doc.get_or_create_page("Alpha Page".to_string());

    let results = autocomplete::page_link_suggestions(&doc, "Alpha");
    assert_eq!(
        results.last().unwrap().kind,
        PageLinkSuggestionKind::CreateNew
    );
    assert_eq!(results.last().unwrap().title, "Create new page");
}

#[test]
fn create_entry_hidden_on_exact_match() {
    let mut doc = document::Document::new();
    doc.get_or_create_page("Project Notes".to_string());

    let results = autocomplete::page_link_suggestions(&doc, "project notes");
    assert!(matches!(
        results[0].kind,
        autocomplete::PageLinkSuggestionKind::Existing
    ));
}

#[test]
fn suggestions_exclude_journal_pages() {
    let mut doc = document::Document::new();
    let date = chrono::NaiveDate::from_ymd_opt(2026, 1, 8).unwrap();
    let journal_name = crate::core::journal::format_journal_filename(date);
    doc.get_or_create_page(journal_name);
    doc.get_or_create_page("Meeting Notes".to_string());

    let results = autocomplete::page_link_suggestions(&doc, "2026");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].kind, PageLinkSuggestionKind::CreateNew);
}

#[test]
fn suggestions_include_alias_matches() {
    let mut doc = document::Document::new();
    let page_key = document::PageKey::from_name("Project Notes");
    doc.get_or_create_page("Project Notes".to_string());
    doc.add_property_block(&page_key, "alias:: PN, Project");

    let results = autocomplete::page_link_suggestions(&doc, "pn");
    let titles: Vec<String> = results
        .into_iter()
        .filter(|item| is_non_create(&item.kind))
        .map(|item| item.title)
        .collect();

    assert_eq!(titles, vec!["PN", "Project Notes"]);
}

#[test]
fn suggestions_include_mounted_pages_and_aliases() {
    let mut doc = document::Document::new();
    let mounted_page = document::Page::new_mounted(
        "Mounted Notes".to_string(),
        "kb".to_string(),
        std::path::PathBuf::from("notes/Mounted Notes.md"),
    );
    let mounted_key = mounted_page.key.clone();
    doc.insert_page(mounted_page);
    doc.add_property_block(&mounted_key, "alias:: mn");

    let results = autocomplete::page_link_suggestions(&doc, "mn");
    let titles: Vec<String> = results
        .into_iter()
        .filter(|item| is_non_create(&item.kind))
        .map(|item| item.title)
        .collect();

    assert_eq!(titles, vec!["mn", "Mounted Notes"]);
}

#[test]
fn suggestions_exact_match_beats_prefix_and_substring() {
    let mut doc = document::Document::new();
    doc.get_or_create_page("Alpha".to_string());
    doc.get_or_create_page("Alpha Page".to_string());
    doc.get_or_create_page("My Alpha Notes".to_string());

    let results = autocomplete::page_link_suggestions(&doc, "alpha");
    let titles: Vec<String> = results
        .into_iter()
        .filter(|item| is_non_create(&item.kind))
        .map(|item| item.title)
        .collect();

    assert_eq!(titles, vec!["Alpha", "Alpha Page", "My Alpha Notes"]);
}

#[test]
fn suggestions_report_ambiguity_for_top_tier_conflict() {
    let mut doc = document::Document::new();

    let alpha_key = document::PageKey::from_name("Alpha Page");
    doc.get_or_create_page("Alpha Page".to_string());
    doc.add_property_block(&alpha_key, "alias:: Shared");

    let beta_key = document::PageKey::from_name("Beta Page");
    doc.get_or_create_page("Beta Page".to_string());
    doc.add_property_block(&beta_key, "alias:: Shared");

    let result = autocomplete::page_link_suggestions_with_meta(&doc, "shared");
    assert!(result.is_ambiguous);

    let titles: Vec<String> = result
        .suggestions
        .into_iter()
        .filter(|item| is_non_create(&item.kind))
        .map(|item| item.title)
        .collect();
    assert_eq!(titles, vec!["Alpha Page", "Beta Page", "Shared"]);
}

#[test]
fn suggestions_do_not_report_ambiguity_for_prefix_ties() {
    let mut doc = document::Document::new();
    doc.get_or_create_page("Shell".to_string());
    doc.get_or_create_page("Search".to_string());

    let result = autocomplete::page_link_suggestions_with_meta(&doc, "s");
    assert!(!result.is_ambiguous);
}

#[test]
fn suggestions_show_matching_alias_as_entry() {
    let mut doc = document::Document::new();
    let page_key = document::PageKey::from_name("Shell Guide");
    doc.get_or_create_page("Shell Guide".to_string());
    doc.add_property_block(&page_key, "alias:: Shell, CLI");

    let result = autocomplete::page_link_suggestions_with_meta(&doc, "she");
    let titles: Vec<String> = result
        .suggestions
        .into_iter()
        .filter(|item| is_non_create(&item.kind))
        .map(|item| item.title)
        .collect();

    assert!(titles.contains(&"Shell".to_string()));
    assert!(titles.contains(&"Shell Guide".to_string()));
}

#[test]
fn suggestions_with_index_include_virtual_targets() {
    let mut doc = document::Document::new();
    let host_key = document::PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());

    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "See [[Virtual Target]]");
    doc.add_root_block_to_page(&host_key, block);

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let result = autocomplete::page_link_suggestions_with_meta_with_index(&doc, &index, "virtual");
    let titles: Vec<String> = result
        .suggestions
        .into_iter()
        .filter(|item| is_non_create(&item.kind))
        .map(|item| item.title)
        .collect();

    assert_eq!(titles, vec!["Virtual Target".to_string()]);
}

#[test]
fn suggestions_with_index_prefer_existing_over_virtual_for_same_tier() {
    let mut doc = document::Document::new();
    let host_key = document::PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());
    doc.get_or_create_page("Shared Team".to_string());

    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "See [[shared copy]]");
    doc.add_root_block_to_page(&host_key, block);

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let result = autocomplete::page_link_suggestions_with_meta_with_index(&doc, &index, "shared");
    let titles: Vec<String> = result
        .suggestions
        .into_iter()
        .filter(|item| is_non_create(&item.kind))
        .map(|item| item.title)
        .collect();

    assert_eq!(titles, vec!["Shared Team", "shared copy"]);
}

#[test]
fn suggestions_with_index_exclude_virtual_journal_targets() {
    let mut doc = document::Document::new();
    let host_key = document::PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());

    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "See [[2026-02-18]]");
    doc.add_root_block_to_page(&host_key, block);

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let result = autocomplete::page_link_suggestions_with_meta_with_index(&doc, &index, "2026");
    assert_eq!(result.suggestions.len(), 1);
    assert_eq!(
        result.suggestions[0].kind,
        PageLinkSuggestionKind::CreateNew
    );
}

#[test]
fn suggestions_with_index_dedupe_existing_virtual_overlap() {
    let mut doc = document::Document::new();
    let host_key = document::PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());
    doc.get_or_create_page("Alpha".to_string());

    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "See [[alpha]]");
    doc.add_root_block_to_page(&host_key, block);

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let result = autocomplete::page_link_suggestions_with_meta_with_index(&doc, &index, "alpha");
    let titles: Vec<String> = result
        .suggestions
        .into_iter()
        .filter(|item| is_non_create(&item.kind))
        .map(|item| item.title)
        .collect();

    assert_eq!(titles, vec!["Alpha"]);
}

#[test]
fn suggestions_with_index_limited_preserve_order_for_large_prefix_sets() {
    let mut doc = document::Document::new();
    for index in 0..12 {
        doc.get_or_create_page(format!("Project {:02}", index));
    }

    let mut link_index = LinkIndex::new();
    link_index.rebuild_from_document(&doc);

    let result = autocomplete::page_link_suggestions_with_meta_with_index_limited(
        &doc,
        &link_index,
        "project",
        document::BlockId::new(),
        10,
    );
    let existing_titles: Vec<String> = result
        .suggestions
        .iter()
        .filter(|item| is_non_create(&item.kind))
        .map(|item| item.title.clone())
        .collect();

    assert_eq!(
        existing_titles,
        (0..10)
            .map(|index| format!("Project {:02}", index))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        result.suggestions.last().map(|item| &item.kind),
        Some(&PageLinkSuggestionKind::CreateNew)
    );
}

#[test]
fn suggestions_with_index_limited_keep_namespace_prefix_order() {
    let mut doc = document::Document::new();
    doc.get_or_create_page("Project/Alpha".to_string());
    doc.get_or_create_page("Project/Beta".to_string());
    doc.get_or_create_page("Project Legacy".to_string());

    let mut link_index = LinkIndex::new();
    link_index.rebuild_from_document(&doc);

    let result = autocomplete::page_link_suggestions_with_meta_with_index_limited(
        &doc,
        &link_index,
        "project",
        document::BlockId::new(),
        10,
    );
    let existing_titles: Vec<String> = result
        .suggestions
        .into_iter()
        .filter(|item| is_non_create(&item.kind))
        .map(|item| item.title)
        .collect();

    assert_eq!(
        existing_titles,
        vec![
            "project".to_string(),
            "Project Legacy".to_string(),
            "Project/Alpha".to_string(),
            "Project/Beta".to_string(),
        ]
    );
}

#[test]
fn suggestions_with_index_limited_keep_exact_alias_hits_ahead_of_prefix_pages() {
    let mut doc = document::Document::new();
    for index in 0..12 {
        doc.get_or_create_page(format!("Shared {:02}", index));
    }

    let alias_key = document::PageKey::from_name("Project Phoenix");
    doc.get_or_create_page("Project Phoenix".to_string());
    doc.add_property_block(&alias_key, "alias:: Shared");

    let mut link_index = LinkIndex::new();
    link_index.rebuild_from_document(&doc);

    let result = autocomplete::page_link_suggestions_with_meta_with_index_limited(
        &doc,
        &link_index,
        "shared",
        document::BlockId::new(),
        10,
    );
    let existing_titles: Vec<String> = result
        .suggestions
        .iter()
        .filter(|item| is_non_create(&item.kind))
        .map(|item| item.title.clone())
        .collect();

    assert_eq!(existing_titles[0], "Project Phoenix");
    assert_eq!(existing_titles[1], "Shared");
    assert!(
        existing_titles
            .iter()
            .skip(2)
            .all(|title| title.starts_with("Shared "))
    );
}

#[test]
fn create_entry_shown_when_virtual_target_only_from_active_block() {
    // The active block contains [[ma]] (auto-close adds ]]). "ma" should NOT suppress
    // "Create new page" because the only backlink is the block being typed.
    let mut doc = document::Document::new();
    let host_key = document::PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());
    doc.get_or_create_page("Marcus".to_string());

    let active_block = doc.create_block();
    doc.get_block_mut(&active_block)
        .unwrap()
        .insert_text(0, "See [[ma]]");
    doc.add_root_block_to_page(&host_key, active_block);

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let result = autocomplete::page_link_suggestions_with_meta_with_index_limited(
        &doc,
        &index,
        "ma",
        active_block,
        10,
    );

    let has_create_new = result
        .suggestions
        .iter()
        .any(|item| item.kind == PageLinkSuggestionKind::CreateNew);
    assert!(
        has_create_new,
        "Create new page should appear because 'ma' is only referenced by the active block"
    );

    let titles: Vec<&str> = result
        .suggestions
        .iter()
        .filter(|item| is_non_create(&item.kind))
        .map(|item| item.title.as_str())
        .collect();
    assert!(
        titles.contains(&"Marcus"),
        "'Marcus' should still appear as a suggestion"
    );
}

#[test]
fn create_entry_hidden_when_virtual_target_referenced_by_another_block() {
    // "ma" is referenced by BOTH the active block and another block — it is a real
    // virtual page and should count as an exact match, suppressing "Create new page".
    let mut doc = document::Document::new();
    let host_key = document::PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());

    let active_block = doc.create_block();
    doc.get_block_mut(&active_block)
        .unwrap()
        .insert_text(0, "See [[ma]]");
    doc.add_root_block_to_page(&host_key, active_block);

    let other_block = doc.create_block();
    doc.get_block_mut(&other_block)
        .unwrap()
        .insert_text(0, "Also [[ma]] here");
    doc.add_root_block_to_page(&host_key, other_block);

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let result = autocomplete::page_link_suggestions_with_meta_with_index_limited(
        &doc,
        &index,
        "ma",
        active_block,
        10,
    );

    let has_create_new = result
        .suggestions
        .iter()
        .any(|item| item.kind == PageLinkSuggestionKind::CreateNew);
    assert!(
        !has_create_new,
        "Create new page should be suppressed because 'ma' is referenced by another block too"
    );
}

#[test]
fn tag_suggestions_match_exact_then_prefix_only() {
    let mut index = LinkIndex::new();
    let mut doc = document::Document::new();
    let page_key = document::PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());
    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "#pro #project #my-project");
    doc.add_root_block_to_page(&page_key, block);
    index.rebuild_from_document(&doc);

    let suggestions = tag_suggestions(&index, "pro");
    let tags: Vec<String> = suggestions.into_iter().map(|item| item.tag).collect();
    assert_eq!(tags, vec!["pro", "project"]);
}

#[test]
fn tag_suggestions_drop_to_empty_when_only_substring_matches_remain() {
    let mut index = LinkIndex::new();
    let mut doc = document::Document::new();
    let page_key = document::PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());
    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "#project #alpha");
    doc.add_root_block_to_page(&page_key, block);
    index.rebuild_from_document(&doc);

    let suggestions = tag_suggestions(&index, "ject");
    assert!(suggestions.is_empty());
}

#[test]
fn tag_suggestions_support_unicode_queries() {
    let mut index = LinkIndex::new();
    let mut doc = document::Document::new();
    let page_key = document::PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());
    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "#für #überblick #日本語");
    doc.add_root_block_to_page(&page_key, block);
    index.rebuild_from_document(&doc);

    let suggestions = tag_suggestions(&index, "ü");
    let tags: Vec<String> = suggestions.into_iter().map(|item| item.tag).collect();
    assert_eq!(tags, vec!["überblick"]);
}

#[test]
fn property_key_suggestions_include_builtins_and_workspace_keys() {
    let mut doc = document::Document::new();
    let page_key = document::PageKey::from_name("Page");
    doc.get_or_create_page("Page".to_string());
    doc.add_property_block(&page_key, "status:: active");

    let suggestions = property_key_suggestions(&doc, "ta");
    assert_eq!(suggestions, vec!["tags".to_string(), "status".to_string()]);
}

#[test]
fn property_value_suggestions_for_alias_split_comma_values() {
    let mut doc = document::Document::new();
    let page_key = document::PageKey::from_name("Page");
    doc.get_or_create_page("Page".to_string());
    doc.add_property_block(&page_key, "alias:: Alpha, Project Alpha");

    let index = LinkIndex::new();
    let suggestions = property_value_suggestions(&doc, &index, "alias", "alp");
    assert_eq!(
        suggestions,
        vec!["Alpha".to_string(), "Project Alpha".to_string()]
    );
}

#[test]
fn property_value_suggestions_for_tags_use_tag_index() {
    let mut doc = document::Document::new();
    let page_key = document::PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());
    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "#project #proposal");
    doc.add_root_block_to_page(&page_key, block);

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let suggestions = property_value_suggestions(&doc, &index, "tags", "pro");
    assert_eq!(
        suggestions,
        vec!["project".to_string(), "proposal".to_string()]
    );
}

#[test]
fn property_value_suggestions_for_tags_include_page_property_tags() {
    let mut doc = document::Document::new();
    let source_page = document::PageKey::from_name("Source");
    doc.get_or_create_page("Source".to_string());
    doc.add_property_block(&source_page, "tags:: project, proposal");

    let index = LinkIndex::new();
    let suggestions = property_value_suggestions(&doc, &index, "tags", "pro");

    assert_eq!(
        suggestions,
        vec!["project".to_string(), "proposal".to_string()]
    );
}

#[test]
fn property_value_suggestions_for_tags_merge_index_and_page_property_tags_without_duplicates() {
    let mut doc = document::Document::new();
    let source_page = document::PageKey::from_name("Source");
    let host_page = document::PageKey::from_name("Host");
    doc.get_or_create_page("Source".to_string());
    doc.get_or_create_page("Host".to_string());
    doc.add_property_block(&source_page, "tags:: project, proposal");

    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "#project #progress");
    doc.add_root_block_to_page(&host_page, block);

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let suggestions = property_value_suggestions(&doc, &index, "tags", "pro");

    assert_eq!(
        suggestions,
        vec![
            "progress".to_string(),
            "project".to_string(),
            "proposal".to_string()
        ]
    );
}

#[test]
fn visible_tag_suggestions_exclude_active_in_progress_query_from_same_block() {
    let mut index = LinkIndex::new();
    let mut doc = document::Document::new();
    let page_key = document::PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());
    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "#au #auto");
    doc.add_root_block_to_page(&page_key, block);
    index.rebuild_from_document(&doc);

    let suggestions = visible_tag_suggestions(&doc, &index, block, 0, "au");
    let tags: Vec<String> = suggestions.into_iter().map(|item| item.tag).collect();
    assert_eq!(tags, vec!["auto"]);
}

#[test]
fn visible_tag_suggestions_keep_same_query_when_it_exists_elsewhere() {
    let mut index = LinkIndex::new();
    let mut doc = document::Document::new();
    let page_key = document::PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());
    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "#au #auto");
    doc.add_root_block_to_page(&page_key, block);

    let other_page_key = document::PageKey::from_name("Other");
    doc.get_or_create_page("Other".to_string());
    let other_block = doc.create_block();
    doc.get_block_mut(&other_block)
        .unwrap()
        .insert_text(0, "#au");
    doc.add_root_block_to_page(&other_page_key, other_block);
    index.rebuild_from_document(&doc);

    let suggestions = visible_tag_suggestions(&doc, &index, block, 0, "au");
    let tags: Vec<String> = suggestions.into_iter().map(|item| item.tag).collect();
    assert_eq!(tags, vec!["au", "auto"]);
}

#[test]
fn tag_suggestions_use_first_seen_display_casing() {
    let mut index = LinkIndex::new();
    let mut doc = document::Document::new();
    let page_key = document::PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());
    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "#Meeting #meeting");
    doc.add_root_block_to_page(&page_key, block);
    index.rebuild_from_document(&doc);

    let suggestions = tag_suggestions(&index, "mee");
    let tags: Vec<String> = suggestions.into_iter().map(|item| item.tag).collect();
    assert_eq!(tags, vec!["Meeting"]);
}

#[test]
fn autocomplete_excludes_virtual_pages_and_tags_from_template_subtrees() {
    let mut doc = document::Document::new();
    let page_key = document::PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());
    let template = doc.create_block_with_text("template:: Samples");
    let sample = doc.create_block_with_text("[[VirtualOnly]] #HiddenTag");
    doc.add_root_block_to_page(&page_key, template);
    doc.set_parent(&sample, Some(template));

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);
    assert!(tag_suggestions(&index, "Hidden").is_empty());
    let pages = autocomplete::page_link_suggestions_with_meta_with_index(&doc, &index, "Virtual");
    assert!(!pages.suggestions.iter().any(|suggestion| {
        suggestion.kind != PageLinkSuggestionKind::CreateNew
            && suggestion.title.eq_ignore_ascii_case("VirtualOnly")
    }));
}
