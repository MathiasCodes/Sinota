use super::*;
use crate::core::document::{Document, Page, PageOrigin};
use crate::core::index::LinkIndex;
use crate::core::workspace_ui_state::RecentTarget;
use crate::core::workspace_ui_state::WorkspaceUiState;

fn doc_with_pages(names: &[&str]) -> Document {
    let mut doc = Document::new();
    for name in names {
        doc.get_or_create_page((*name).to_string());
    }
    doc
}

#[test]
fn test_filter_pages_orders_display_prefix_first() {
    let doc = doc_with_pages(&["Alpha Page", "alpha match", "beta note"]);

    let results = filter_pages(&doc, "al", 10);
    assert_eq!(results.len(), 2);
    // Both are display-prefix matches (tier 1); order alphabetical by display name
    match &results[0] {
        QuickOpenResult::Page {
            display_name, tier, ..
        } => {
            assert_eq!(display_name, "alpha match");
            assert_eq!(*tier, 1);
        }
        _ => panic!("Expected Page result"),
    }
    match &results[1] {
        QuickOpenResult::Page {
            display_name, tier, ..
        } => {
            assert_eq!(display_name, "Alpha Page");
            assert_eq!(*tier, 1);
        }
        _ => panic!("Expected Page result"),
    }
}

#[test]
fn test_filter_pages_substring_match() {
    let doc = doc_with_pages(&["Browser Navigation", "Navigation Guide", "My Nav Tool"]);

    let results = filter_pages(&doc, "nav", 10);
    assert_eq!(results.len(), 3);

    // First result: prefix match (tier 1)
    match &results[0] {
        QuickOpenResult::Page {
            display_name, tier, ..
        } => {
            assert_eq!(display_name, "Navigation Guide");
            assert_eq!(*tier, 1);
        }
        _ => panic!("Expected Page result"),
    }

    // Second and third: substring matches (tier 2), alphabetically sorted
    match &results[1] {
        QuickOpenResult::Page {
            display_name, tier, ..
        } => {
            assert_eq!(display_name, "Browser Navigation");
            assert_eq!(*tier, 2);
        }
        _ => panic!("Expected Page result"),
    }

    match &results[2] {
        QuickOpenResult::Page {
            display_name, tier, ..
        } => {
            assert_eq!(display_name, "My Nav Tool");
            assert_eq!(*tier, 2);
        }
        _ => panic!("Expected Page result"),
    }
}

#[test]
fn test_filter_pages_substring_only() {
    let doc = doc_with_pages(&["Browser Navigation", "My Nav Tool", "Other Page"]);

    let results = filter_pages(&doc, "nav", 10);
    assert_eq!(results.len(), 2);

    // Both are substring matches (tier 2), alphabetically sorted
    match &results[0] {
        QuickOpenResult::Page {
            display_name, tier, ..
        } => {
            assert_eq!(display_name, "Browser Navigation");
            assert_eq!(*tier, 2);
        }
        _ => panic!("Expected Page result"),
    }

    match &results[1] {
        QuickOpenResult::Page {
            display_name, tier, ..
        } => {
            assert_eq!(display_name, "My Nav Tool");
            assert_eq!(*tier, 2);
        }
        _ => panic!("Expected Page result"),
    }
}

#[test]
fn test_filter_pages_includes_page_key_prefix() {
    let doc = doc_with_pages(&["My Page", "Other"]);

    // query matches page key "my page" even if display differs
    let results = filter_pages(&doc, "my p", 10);
    assert_eq!(results.len(), 1);
    match &results[0] {
        QuickOpenResult::Page {
            display_name, tier, ..
        } => {
            assert_eq!(display_name, "My Page");
            assert_eq!(*tier, 1);
        }
        _ => panic!("Expected Page result"),
    }
}

#[test]
fn test_filter_pages_prefix_and_substring_mixed() {
    let mut doc = Document::new();
    doc.get_or_create_page("Key Page".to_string()); // prefix match
    doc.get_or_create_page("My Key Tool".to_string()); // substring match
    doc.get_or_create_page("other".to_string()); // no match

    let results = filter_pages(&doc, "key", 10);
    assert_eq!(results.len(), 2);

    // First: prefix match (tier 1)
    match &results[0] {
        QuickOpenResult::Page {
            display_name, tier, ..
        } => {
            assert_eq!(display_name, "Key Page");
            assert_eq!(*tier, 1);
        }
        _ => panic!("Expected Page result"),
    }

    // Second: substring match (tier 2)
    match &results[1] {
        QuickOpenResult::Page {
            display_name, tier, ..
        } => {
            assert_eq!(display_name, "My Key Tool");
            assert_eq!(*tier, 2);
        }
        _ => panic!("Expected Page result"),
    }
}

#[test]
fn test_quick_open_state_selection_clamps() {
    let doc = doc_with_pages(&["Alpha", "Beta", "Gamma"]);
    let mut state = QuickOpenState::new(20);
    state.open(&doc);

    // Type a query to get results
    state.set_input("a".to_string(), &doc);

    assert_eq!(state.results.len(), 4);

    state.move_selection(-1);
    assert_eq!(state.selected, 0);

    state.move_selection(1);
    assert_eq!(state.selected, 1);
}

#[test]
fn test_selected_query_uses_result_name() {
    let doc = doc_with_pages(&["Page One"]);
    let mut state = QuickOpenState::new(20);
    state.open(&doc);

    // Type a query to get results
    state.set_input("page".to_string(), &doc);

    assert_eq!(state.selected_query(), "Page One");
}

#[test]
fn test_selected_query_falls_back_to_input() {
    let mut state = QuickOpenState::new(20);
    state.open = true;
    state.input =
        crate::ui::text_input::SingleLineTextInputState::with_value("New Page".to_string());
    assert_eq!(state.selected_query(), "New Page");
}

#[test]
fn test_filter_pages_respects_limit() {
    let mut names = Vec::new();
    for i in 0..30 {
        names.push(format!("Page {}", i));
    }
    let name_refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
    let doc = doc_with_pages(&name_refs);

    let results = filter_pages(&doc, "page", 5);
    assert_eq!(results.len(), 5);
}

#[test]
fn test_filter_pages_case_insensitive_matching() {
    let mut doc = Document::new();
    doc.get_or_create_page("Alpha Hit".to_string()); // prefix match
    doc.get_or_create_page("My Alpha Tool".to_string()); // substring match

    let results = filter_pages(&doc, "alpha", 10);
    assert_eq!(results.len(), 2);

    // First: prefix match (tier 1)
    match &results[0] {
        QuickOpenResult::Page {
            display_name, tier, ..
        } => {
            assert_eq!(display_name, "Alpha Hit");
            assert_eq!(*tier, 1);
        }
        _ => panic!("Expected Page result"),
    }

    // Second: substring match (tier 2)
    match &results[1] {
        QuickOpenResult::Page {
            display_name, tier, ..
        } => {
            assert_eq!(display_name, "My Alpha Tool");
            assert_eq!(*tier, 2);
        }
        _ => panic!("Expected Page result"),
    }
}

#[test]
fn test_open_empty_query_shows_recent_targets() {
    let doc = doc_with_pages(&["Alpha", "Beta"]);
    let mut state = QuickOpenState::new(20);
    state.set_recent_targets(vec![
        RecentTarget::Page {
            page_key: crate::core::document::PageKey::from_name("Beta"),
        },
        RecentTarget::Page {
            page_key: crate::core::document::PageKey::from_name("Alpha"),
        },
    ]);

    state.open(&doc);

    assert_eq!(state.results.len(), 2);
    match &state.results[0] {
        QuickOpenResult::RecentTarget { display_name, .. } => assert_eq!(display_name, "Beta"),
        other => panic!("Expected RecentTarget result, got {:?}", other),
    }
}

#[test]
fn test_open_empty_query_caps_recent_targets_to_ten() {
    let page_names: Vec<String> = (0..12).map(|idx| format!("Page {idx}")).collect();
    let page_refs: Vec<&str> = page_names.iter().map(String::as_str).collect();
    let doc = doc_with_pages(&page_refs);
    let mut state = QuickOpenState::new(20);
    state.set_recent_targets(
        page_names
            .iter()
            .map(|name| RecentTarget::Page {
                page_key: crate::core::document::PageKey::from_name(name),
            })
            .collect(),
    );

    state.open(&doc);

    assert_eq!(state.results.len(), 10);
    for (idx, result) in state.results.iter().enumerate() {
        assert!(matches!(
            result,
            QuickOpenResult::RecentTarget { display_name, .. } if display_name == &format!("Page {idx}")
        ));
    }
}

#[test]
fn test_open_empty_query_caps_after_pinned_deduplication() {
    let page_names: Vec<String> = (0..12).map(|idx| format!("Page {idx}")).collect();
    let page_refs: Vec<&str> = page_names.iter().map(String::as_str).collect();
    let doc = doc_with_pages(&page_refs);
    let mut state = QuickOpenState::new(20);
    state.set_pinned_pages(vec![crate::core::document::PageKey::from_name("Page 0")]);
    state.set_recent_targets(
        page_names
            .iter()
            .map(|name| RecentTarget::Page {
                page_key: crate::core::document::PageKey::from_name(name),
            })
            .collect(),
    );

    state.open(&doc);

    assert_eq!(state.results.len(), 11);
    assert!(matches!(
        &state.results[0],
        QuickOpenResult::PinnedPage { display_name, .. } if display_name == "Page 0"
    ));
    for idx in 0..10 {
        assert!(matches!(
            &state.results[idx + 1],
            QuickOpenResult::RecentTarget { display_name, .. } if display_name == &format!("Page {}", idx + 1)
        ));
    }
}

#[test]
fn test_open_empty_query_shows_pinned_pages_before_recent_targets() {
    let doc = doc_with_pages(&["Alpha", "Beta"]);
    let mut state = QuickOpenState::new(20);
    state.set_pinned_pages(vec![crate::core::document::PageKey::from_name("Alpha")]);
    state.set_recent_targets(vec![
        RecentTarget::Page {
            page_key: crate::core::document::PageKey::from_name("Beta"),
        },
        RecentTarget::Page {
            page_key: crate::core::document::PageKey::from_name("Alpha"),
        },
    ]);

    state.open(&doc);

    assert!(matches!(
        &state.results[0],
        QuickOpenResult::PinnedPage { display_name, .. } if display_name == "Alpha"
    ));
    assert!(matches!(
        &state.results[1],
        QuickOpenResult::RecentTarget { display_name, .. } if display_name == "Beta"
    ));
}

#[test]
fn test_selected_page_pin_state_tracks_pinned_pages() {
    let doc = doc_with_pages(&["Alpha"]);
    let mut state = QuickOpenState::new(20);
    state.set_recent_targets(vec![RecentTarget::Page {
        page_key: crate::core::document::PageKey::from_name("Alpha"),
    }]);

    state.open(&doc);
    assert_eq!(
        state.selected_page_for_pinning(),
        Some(&crate::core::document::PageKey::from_name("Alpha"))
    );
    assert!(!state.selected_page_is_pinned());

    assert!(state.pin_page(crate::core::document::PageKey::from_name("Alpha")));
    state.refresh(&doc);

    assert!(state.selected_page_is_pinned());
    assert!(state.unpin_page(&crate::core::document::PageKey::from_name("Alpha")));
    state.refresh(&doc);
    assert!(!state.selected_page_is_pinned());
}

#[test]
fn test_move_selected_pinned_page_reorders_and_preserves_selection_target() {
    let doc = doc_with_pages(&["Alpha", "Beta", "Gamma"]);
    let mut state = QuickOpenState::new(20);
    state.set_pinned_pages(vec![
        crate::core::document::PageKey::from_name("Alpha"),
        crate::core::document::PageKey::from_name("Beta"),
        crate::core::document::PageKey::from_name("Gamma"),
    ]);

    state.open(&doc);
    state.selected = 1;

    let moved = state.move_selected_pinned_page(1);
    assert_eq!(
        moved,
        Some(crate::core::document::PageKey::from_name("Beta"))
    );
    assert_eq!(
        state.pinned_pages(),
        &[
            crate::core::document::PageKey::from_name("Alpha"),
            crate::core::document::PageKey::from_name("Gamma"),
            crate::core::document::PageKey::from_name("Beta"),
        ]
    );

    state.refresh(&doc);
    state.select_page_result(&crate::core::document::PageKey::from_name("Beta"));

    assert!(matches!(
        state.selected_result(),
        Some(QuickOpenResult::PinnedPage { display_name, .. }) if display_name == "Beta"
    ));
}

#[test]
fn test_restore_workspace_ui_state_replaces_quick_open_state_per_workspace() {
    let first_workspace = tempfile::tempdir().unwrap();
    let second_workspace = tempfile::tempdir().unwrap();
    for workspace in [&first_workspace, &second_workspace] {
        std::fs::create_dir(workspace.path().join(".sinota")).unwrap();
    }

    let mut first_state = WorkspaceUiState::default();
    first_state
        .quick_open_pinned_pages
        .push(crate::core::document::PageKey::from_name("Alpha"));
    first_state
        .quick_open_recent_targets
        .push(RecentTarget::TasksOverview);
    first_state.save(first_workspace.path()).unwrap();

    let mut second_state = WorkspaceUiState::default();
    second_state
        .quick_open_pinned_pages
        .push(crate::core::document::PageKey::from_name("Beta"));
    second_state
        .quick_open_recent_targets
        .push(RecentTarget::Page {
            page_key: crate::core::document::PageKey::from_name("Gamma"),
        });
    second_state.save(second_workspace.path()).unwrap();

    let mut state = QuickOpenState::new(20);
    state.restore_workspace_ui_state(first_workspace.path());
    assert_eq!(
        state.pinned_pages(),
        &[crate::core::document::PageKey::from_name("Alpha")]
    );
    assert_eq!(state.recent_targets(), &[RecentTarget::TasksOverview]);

    state.restore_workspace_ui_state(second_workspace.path());
    assert_eq!(
        state.pinned_pages(),
        &[crate::core::document::PageKey::from_name("Beta")]
    );
    assert_eq!(
        state.recent_targets(),
        &[RecentTarget::Page {
            page_key: crate::core::document::PageKey::from_name("Gamma"),
        }]
    );
}

#[test]
fn test_record_recent_target_deduplicates_and_moves_to_front() {
    let mut state = QuickOpenState::new(20);
    let alpha = RecentTarget::Page {
        page_key: crate::core::document::PageKey::from_name("Alpha"),
    };
    let beta = RecentTarget::Page {
        page_key: crate::core::document::PageKey::from_name("Beta"),
    };

    state.record_recent_target(alpha.clone());
    state.record_recent_target(beta.clone());
    state.record_recent_target(alpha.clone());

    assert_eq!(state.recent_targets(), &[alpha, beta]);
}

#[test]
fn test_filter_pages_into_reuses_buffer_and_limits() {
    let doc = doc_with_pages(&["One", "Two", "Three"]);
    let mut out = Vec::new();

    filter_pages_into(&doc, "t", 1, &mut out);
    assert_eq!(out.len(), 1);

    // Ensure we reuse the same buffer without reallocating by reusing capacity
    let cap_before = out.capacity();
    filter_pages_into(&doc, "t", 2, &mut out);
    assert!(out.capacity() >= cap_before);
    assert_eq!(out.len(), 2);
}

#[test]
fn test_filter_pages_includes_journal_pages() {
    let mut doc = Document::new();
    let date1 = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let date2 = chrono::NaiveDate::from_ymd_opt(2025, 12, 22).unwrap();
    let name1 = crate::core::journal::format_journal_filename(date1);
    let name2 = crate::core::journal::format_journal_filename(date2);
    doc.get_or_create_page(name1.clone());
    doc.get_or_create_page(name2.clone());
    doc.get_or_create_page("My Notes".to_string());
    doc.get_or_create_page("Project Plan".to_string());

    // Query that matches journal pages (v1.1 behavior - journal pages included)
    let results = filter_pages(&doc, "2025", 10);
    assert_eq!(results.len(), 2, "Journal pages should be included");

    // Verify both journal pages are in results
    let journal_names: Vec<String> = results
        .iter()
        .filter_map(|r| match r {
            QuickOpenResult::Page { display_name, .. } => Some(display_name.clone()),
            _ => None,
        })
        .collect();
    assert!(journal_names.contains(&name1));
    assert!(journal_names.contains(&name2));

    // Query that matches regular pages
    let results = filter_pages(&doc, "my", 10);
    assert_eq!(results.len(), 1);
    match &results[0] {
        QuickOpenResult::Page { display_name, .. } => {
            assert_eq!(display_name, "My Notes");
        }
        _ => panic!("Expected Page result"),
    }

    // Empty query should show no results (v1.1 behavior)
    let results = filter_pages(&doc, "", 10);
    assert_eq!(results.len(), 0, "Empty query should show no results");
}

#[test]
fn test_filter_pages_regular_pages_still_shown() {
    let doc = doc_with_pages(&["Alpha", "Beta", "2025-12-21"]);

    // Query "a" matches both "Alpha" (prefix, tier 1) and "Beta" (substring, tier 2)
    let results = filter_pages(&doc, "a", 10);
    assert_eq!(results.len(), 2);

    // First: prefix match
    match &results[0] {
        QuickOpenResult::Page {
            display_name, tier, ..
        } => {
            assert_eq!(display_name, "Alpha");
            assert_eq!(*tier, 1);
        }
        _ => panic!("Expected Page result"),
    }

    // Second: substring match
    match &results[1] {
        QuickOpenResult::Page {
            display_name, tier, ..
        } => {
            assert_eq!(display_name, "Beta");
            assert_eq!(*tier, 2);
        }
        _ => panic!("Expected Page result"),
    }

    // Query "b" matches only "Beta" (prefix, tier 1)
    let results = filter_pages(&doc, "b", 10);
    assert_eq!(results.len(), 1);
    match &results[0] {
        QuickOpenResult::Page {
            display_name, tier, ..
        } => {
            assert_eq!(display_name, "Beta");
            assert_eq!(*tier, 1);
        }
        _ => panic!("Expected Page result"),
    }
}

#[test]
fn test_quick_open_with_tasks_includes_virtual_tasks_page_result() {
    let doc = doc_with_pages(&["Alpha"]);
    let mut state = QuickOpenState::with_tasks(20, true, "My Tasks".to_string());
    state.set_input("tasks".to_string(), &doc);

    assert!(state.results.iter().any(|r| {
        matches!(
            r,
            QuickOpenResult::Page {
                display_name,
                page_key,
                tier,
                ..
            }
                if display_name == "My Tasks"
                    && page_key == &PageKey::from_name("My Tasks")
                    && *tier == 2
        )
    }));
}

#[test]
fn test_quick_open_with_tasks_disabled_hides_virtual_tasks_page() {
    let doc = doc_with_pages(&["Alpha"]);
    let mut state = QuickOpenState::with_tasks(20, false, "My Tasks".to_string());
    state.set_input("tasks".to_string(), &doc);

    assert!(!state.results.iter().any(|r| {
        matches!(
            r,
            QuickOpenResult::Page { page_key, .. } if page_key == &PageKey::from_name("My Tasks")
        )
    }));
}

#[test]
fn test_quick_open_with_index_includes_virtual_namespace_target() {
    let mut doc = Document::new();
    doc.get_or_create_page("Project/Alpha".to_string());
    doc.get_or_create_page("Project/Beta".to_string());

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let mut state = QuickOpenState::new(20);
    state.set_input_with_index("proj".to_string(), &doc, Some(&index));

    assert!(state.results.iter().any(|r| {
        matches!(
            r,
            QuickOpenResult::Page { display_name, page_key, .. }
                if display_name == "project" && page_key == &PageKey::from_name("Project")
        )
    }));
}

#[test]
fn test_quick_open_with_index_includes_virtual_tag_target() {
    let mut doc = Document::new();
    let page = doc.get_or_create_page("Host".to_string());
    let page_key = page.key.clone();
    let block = doc.create_block_with_text("Discuss #Meeting");
    doc.add_root_block_to_page(&page_key, block);

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let mut state = QuickOpenState::new(20);
    state.set_input_with_index("tag:mee".to_string(), &doc, Some(&index));

    assert!(state.results.iter().any(|r| {
        matches!(
            r,
            QuickOpenResult::Tag { display_name, page_key, .. }
                if display_name == "tag:meeting"
                    && page_key == &PageKey::from_name("tag:meeting")
        )
    }));
}

#[test]
fn test_quick_open_with_index_includes_property_key_targets_in_dedicated_section() {
    let mut doc = Document::new();
    let alpha_key = PageKey::from_name("Alpha");
    doc.get_or_create_page("Alpha".to_string());
    doc.add_property_block(&alpha_key, "status:: Open");

    let beta_key = PageKey::from_name("Beta");
    doc.get_or_create_page("Beta".to_string());
    doc.add_property_block(&beta_key, "status:: Closed");

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let mut state = QuickOpenState::new(20);
    state.set_input_with_index("property:st".to_string(), &doc, Some(&index));

    assert!(matches!(
        state.results.first(),
        Some(QuickOpenResult::PropertyKey {
            display_name,
            property_key,
            tier
        }) if display_name == "property:status" && property_key == "status" && *tier == 1
    ));

    let visual_rows = build_visual_rows(&state.results, false);
    assert!(matches!(
        visual_rows.first(),
        Some(QuickOpenVisualRow::SectionHeader(
            QuickOpenSection::Properties
        ))
    ));
}

#[test]
fn test_quick_open_with_index_includes_property_value_targets() {
    let mut doc = Document::new();
    let alpha_key = PageKey::from_name("Alpha");
    doc.get_or_create_page("Alpha".to_string());
    doc.add_property_block(&alpha_key, "status:: Open");

    let beta_key = PageKey::from_name("Beta");
    doc.get_or_create_page("Beta".to_string());
    doc.add_property_block(&beta_key, "status:: Ongoing");

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let mut state = QuickOpenState::new(20);
    state.set_input_with_index("property:status/o".to_string(), &doc, Some(&index));

    assert!(state.results.iter().any(|result| {
        matches!(
            result,
            QuickOpenResult::PropertyValue {
                display_name,
                property_key,
                property_value,
                tier
            }
            if display_name == "property:status/open"
                && property_key == "status"
                && property_value == "open"
                && *tier == 1
        )
    }));
}

#[test]
fn test_quick_open_with_index_includes_page_tag_value_results_for_ordinary_query() {
    let mut doc = Document::new();
    let alpha_key = PageKey::from_name("Alpha");
    doc.get_or_create_page("Alpha".to_string());
    doc.add_property_block(&alpha_key, "tags:: Meeting, Writing");

    let beta_key = PageKey::from_name("Beta");
    doc.get_or_create_page("Beta".to_string());
    doc.add_property_block(&beta_key, "tags:: Team Meeting");

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let mut state = QuickOpenState::new(20);
    state.set_input_with_index("meet".to_string(), &doc, Some(&index));

    assert!(matches!(
        state
            .results
            .iter()
            .find(|result| matches!(result, QuickOpenResult::PageTagValue { canonical_value, .. } if canonical_value == "meeting")),
        Some(QuickOpenResult::PageTagValue {
            display_name,
            canonical_value,
            tier
        }) if display_name == "Meeting" && canonical_value == "meeting" && *tier == 1
    ));
}

#[test]
fn test_quick_open_page_tag_value_results_sort_by_tier_then_canonical_value() {
    let mut doc = Document::new();
    let alpha_key = PageKey::from_name("Alpha");
    doc.get_or_create_page("Alpha".to_string());
    doc.add_property_block(&alpha_key, "tags:: Meeting, Team");

    let beta_key = PageKey::from_name("Beta");
    doc.get_or_create_page("Beta".to_string());
    doc.add_property_block(&beta_key, "tags:: Teamwork");

    let gamma_key = PageKey::from_name("Gamma");
    doc.get_or_create_page("Gamma".to_string());
    doc.add_property_block(&gamma_key, "tags:: Preteam");

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let mut state = QuickOpenState::new(20);
    state.set_input_with_index("team".to_string(), &doc, Some(&index));

    let page_tags: Vec<(&str, u8)> = state
        .results
        .iter()
        .filter_map(|result| match result {
            QuickOpenResult::PageTagValue {
                canonical_value,
                tier,
                ..
            } => Some((canonical_value.as_str(), *tier)),
            _ => None,
        })
        .collect();

    assert_eq!(
        page_tags,
        vec![("team", 0), ("teamwork", 1), ("preteam", 2)]
    );
}

#[test]
fn test_quick_open_explicit_property_query_does_not_return_page_tag_value_results() {
    let mut doc = Document::new();
    let alpha_key = PageKey::from_name("Alpha");
    doc.get_or_create_page("Alpha".to_string());
    doc.add_property_block(&alpha_key, "tags:: Meeting");

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let mut state = QuickOpenState::new(20);
    state.set_input_with_index("property:tags/meet".to_string(), &doc, Some(&index));

    assert!(
        state
            .results
            .iter()
            .any(|result| matches!(result, QuickOpenResult::PropertyValue { .. }))
    );
    assert!(
        !state
            .results
            .iter()
            .any(|result| matches!(result, QuickOpenResult::PageTagValue { .. }))
    );
}

#[test]
fn test_quick_open_journal_page_tags_are_excluded_from_page_tag_value_results() {
    let mut doc = Document::new();
    let journal_key = PageKey::from_name("2026_05_07");
    doc.get_or_create_page("2026_05_07".to_string());
    doc.add_property_block(&journal_key, "tags:: Meeting");

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let mut state = QuickOpenState::new(20);
    state.set_input_with_index("meet".to_string(), &doc, Some(&index));

    assert!(
        !state
            .results
            .iter()
            .any(|result| matches!(result, QuickOpenResult::PageTagValue { .. }))
    );
}

#[test]
fn test_quick_open_property_queries_do_not_offer_create_new_page() {
    let mut doc = Document::new();
    let page_key = PageKey::from_name("Alpha");
    doc.get_or_create_page("Alpha".to_string());
    doc.add_property_block(&page_key, "status:: Open");

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let mut state = QuickOpenState::new(20);
    state.set_input_with_index("property:status".to_string(), &doc, Some(&index));

    assert!(
        !state
            .results
            .iter()
            .any(|result| matches!(result, QuickOpenResult::CreateNewPage { .. }))
    );
}

#[test]
fn test_quick_open_property_results_sort_between_pages_and_tags() {
    let rows = build_visual_rows(
        &[
            QuickOpenResult::Page {
                display_name: "Alpha".to_string(),
                page_key: PageKey::from_name("Alpha"),
                origin_label: None,
                tier: 1,
            },
            QuickOpenResult::PropertyKey {
                display_name: "property:status".to_string(),
                property_key: "status".to_string(),
                tier: 0,
            },
            QuickOpenResult::Tag {
                display_name: "tag:status".to_string(),
                page_key: PageKey::from_name("tag:status"),
            },
        ],
        false,
    );

    assert_eq!(
        rows,
        vec![
            QuickOpenVisualRow::SectionHeader(QuickOpenSection::Pages),
            QuickOpenVisualRow::Result(0),
            QuickOpenVisualRow::Spacer,
            QuickOpenVisualRow::SectionHeader(QuickOpenSection::Properties),
            QuickOpenVisualRow::Result(1),
            QuickOpenVisualRow::Spacer,
            QuickOpenVisualRow::SectionHeader(QuickOpenSection::Tags),
            QuickOpenVisualRow::Result(2),
        ]
    );
}

#[test]
fn test_quick_open_page_tag_results_render_in_dedicated_section_after_tags() {
    let rows = build_visual_rows(
        &[
            QuickOpenResult::Tag {
                display_name: "tag:meeting".to_string(),
                page_key: PageKey::from_name("tag:meeting"),
            },
            QuickOpenResult::PageTagValue {
                display_name: "Meeting".to_string(),
                canonical_value: "meeting".to_string(),
                tier: 0,
            },
            QuickOpenResult::CreateNewPage {
                title: "meet".to_string(),
            },
            QuickOpenResult::Block {
                page_name: "Alpha".to_string(),
                page_key: PageKey::from_name("Alpha"),
                block_id: crate::core::document::BlockId::new(),
                text: "meet notes".to_string(),
                tier: 4,
            },
        ],
        false,
    );

    assert_eq!(
        rows,
        vec![
            QuickOpenVisualRow::SectionHeader(QuickOpenSection::Tags),
            QuickOpenVisualRow::Result(0),
            QuickOpenVisualRow::Spacer,
            QuickOpenVisualRow::SectionHeader(QuickOpenSection::PageTags),
            QuickOpenVisualRow::Result(1),
            QuickOpenVisualRow::Spacer,
            QuickOpenVisualRow::Result(2),
            QuickOpenVisualRow::Spacer,
            QuickOpenVisualRow::SectionHeader(QuickOpenSection::Blocks),
            QuickOpenVisualRow::BlockPageHeader("Alpha".to_string()),
            QuickOpenVisualRow::Result(3),
        ]
    );
}

#[test]
fn test_filter_pages_includes_alias_exact_prefix_and_substring() {
    let mut doc = Document::new();
    let exact_key = PageKey::from_name("Project Alpha");
    doc.get_or_create_page("Project Alpha".to_string());
    doc.add_property_block(&exact_key, "alias:: Alpha");

    let prefix_key = PageKey::from_name("Project Legacy");
    doc.get_or_create_page("Project Legacy".to_string());
    doc.add_property_block(&prefix_key, "alias:: Alpha Team");

    let substring_key = PageKey::from_name("Project Notes");
    doc.get_or_create_page("Project Notes".to_string());
    doc.add_property_block(&substring_key, "alias:: Team Alpha Archive");

    let results = filter_pages(&doc, "alpha", 10);
    assert_eq!(results.len(), 3);

    match &results[0] {
        QuickOpenResult::Page {
            display_name, tier, ..
        } => {
            assert_eq!(display_name, "Project Alpha");
            assert_eq!(*tier, 0);
        }
        _ => panic!("Expected Page result"),
    }
    match &results[1] {
        QuickOpenResult::Page {
            display_name, tier, ..
        } => {
            assert_eq!(display_name, "Project Legacy");
            assert_eq!(*tier, 1);
        }
        _ => panic!("Expected Page result"),
    }
    match &results[2] {
        QuickOpenResult::Page {
            display_name, tier, ..
        } => {
            assert_eq!(display_name, "Project Notes");
            assert_eq!(*tier, 2);
        }
        _ => panic!("Expected Page result"),
    }
}

#[test]
fn test_quick_open_page_results_include_origin_labels_for_local_and_mount() {
    let mut doc = Document::new();
    doc.get_or_create_page("Local Alpha".to_string());

    let mounted = Page::new_mounted(
        "Mounted Alpha".to_string(),
        "kb".to_string(),
        std::path::PathBuf::from("docs/Mounted Alpha.md"),
    );
    let mounted_key = mounted.key.clone();
    doc.insert_page(mounted);
    let block = doc.create_block_with_text("content");
    doc.add_root_block_to_page(&mounted_key, block);

    let mut state = QuickOpenState::new(20);
    state.set_input("alpha".to_string(), &doc);

    let local = state.results.iter().find(|result| {
        matches!(
            result,
            QuickOpenResult::Page {
                display_name, ..
            } if display_name == "Local Alpha"
        )
    });
    assert!(matches!(
        local,
        Some(QuickOpenResult::Page {
            origin_label: Some(origin),
            ..
        }) if origin == "local"
    ));

    let mounted = state.results.iter().find(|result| {
        matches!(
            result,
            QuickOpenResult::Page {
                display_name, ..
            } if display_name == "Mounted Alpha"
        )
    });
    assert!(matches!(
        mounted,
        Some(QuickOpenResult::Page {
            origin_label: Some(origin),
            ..
        }) if origin == "kb"
    ));

    assert!(matches!(
        doc.get_page(&mounted_key).map(|page| &page.origin),
        Some(PageOrigin::Mounted { mount_alias, .. }) if mount_alias == "kb"
    ));
}

#[test]
fn test_refresh_sets_ambiguous_flag_for_alias_collision() {
    let mut doc = Document::new();

    let page_a_key = PageKey::from_name("Alpha One");
    doc.get_or_create_page("Alpha One".to_string());
    doc.add_property_block(&page_a_key, "alias:: Shared Alias");

    let page_b_key = PageKey::from_name("Alpha Two");
    doc.get_or_create_page("Alpha Two".to_string());
    doc.add_property_block(&page_b_key, "alias:: Shared Alias");

    let mut state = QuickOpenState::new(20);
    state.set_input("shared alias".to_string(), &doc);

    assert!(state.page_results_ambiguous);
}

#[test]
fn test_refresh_clears_ambiguous_flag_for_empty_or_unique_query() {
    let mut doc = Document::new();
    let page_key = PageKey::from_name("Project Alpha");
    doc.get_or_create_page("Project Alpha".to_string());
    doc.add_property_block(&page_key, "alias:: Shared Alias");

    let mut state = QuickOpenState::new(20);

    state.set_input("shared alias".to_string(), &doc);
    assert!(!state.page_results_ambiguous);

    state.clear_input();
    state.refresh(&doc);
    assert!(!state.page_results_ambiguous);
}

#[test]
fn test_quick_open_treats_pages_with_query_blocks_as_ordinary_page_and_block_results() {
    let mut doc = Document::new();
    let host_key = PageKey::from_name("Smart Planning Hub");
    doc.get_or_create_page("Smart Planning Hub".to_string());
    doc.add_property_block(&host_key, "tags:: Planning");
    let query_block = doc.create_block_with_text(
        "{{query\nFROM pages\nWHERE page.properties.status IS \"open\"\nSELECT page.link\nVIEW TABLE\n}}",
    );
    doc.add_root_block_to_page(&host_key, query_block);

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let mut state = QuickOpenState::new(20);
    state.set_input_with_index("planning".to_string(), &doc, Some(&index));

    assert!(state.results.iter().any(|result| {
        matches!(
            result,
            QuickOpenResult::Page { display_name, page_key, tier, .. }
                if display_name == "Smart Planning Hub"
                    && page_key == &host_key
                    && *tier == 2
        )
    }));
    assert!(state.results.iter().any(|result| {
        matches!(
            result,
            QuickOpenResult::PageTagValue { canonical_value, .. }
                if canonical_value == "planning"
        )
    }));
    assert!(state.results.iter().any(|result| {
        matches!(
            result,
            QuickOpenResult::CreateNewPage { title } if title == "planning"
        )
    }));

    state.set_input_with_index("from pages".to_string(), &doc, Some(&index));
    assert!(state.results.iter().any(|result| {
        matches!(
            result,
            QuickOpenResult::Block { page_name, page_key, block_id, text, .. }
                if page_name == "Smart Planning Hub"
                    && page_key == &host_key
                    && *block_id == query_block
                    && text.contains("FROM pages")
        )
    }));

    let rows = build_visual_rows(&state.results, false);
    assert!(matches!(
        rows.iter()
            .find(|row| matches!(row, QuickOpenVisualRow::SectionHeader(_))),
        Some(QuickOpenVisualRow::SectionHeader(QuickOpenSection::Blocks))
    ));
}

// Block search tests

fn doc_with_blocks(page_name: &str, block_texts: &[&str]) -> Document {
    let mut doc = Document::new();
    let page = doc.get_or_create_page(page_name.to_string());
    let page_key = page.key.clone();

    for text in block_texts {
        let block_id = doc.create_block_with_text(text);
        doc.add_root_block_to_page(&page_key, block_id);
    }

    doc
}

#[test]
fn test_filter_blocks_empty_query() {
    let doc = doc_with_blocks("Test Page", &["Hello world", "Foo bar"]);
    let results = filter_blocks(&doc, "", 10);
    assert_eq!(results.len(), 0);
}

#[test]
fn test_filter_blocks_single_match() {
    let doc = doc_with_blocks("Test Page", &["Hello world", "Foo bar"]);
    let results = filter_blocks(&doc, "world", 10);

    assert_eq!(results.len(), 1);
    match &results[0] {
        QuickOpenResult::Block {
            page_name,
            text,
            tier,
            ..
        } => {
            assert_eq!(page_name, "Test Page");
            assert!(text.contains("world"));
            assert_eq!(*tier, 4); // Word boundary match
        }
        _ => panic!("Expected Block result"),
    }
}

#[test]
fn quick_open_still_finds_blocks_inside_template_subtrees() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("Notes");
    document.get_or_create_page("Notes".to_string());
    let template = document.create_block_with_text("template:: Samples");
    let sample =
        document.create_block_with_text("UniqueTemplateSearchText [[VirtualOnly]] #HiddenTag");
    document.add_root_block_to_page(&page_key, template);
    document.set_parent(&sample, Some(template));

    let results = filter_blocks(&document, "UniqueTemplateSearchText", 10);
    assert!(results.iter().any(|result| matches!(
        result,
        QuickOpenResult::Block { block_id, .. } if *block_id == sample
    )));
}

#[test]
fn test_filter_blocks_multiple_matches() {
    let doc = doc_with_blocks(
        "Test Page",
        &[
            "The navigation feature is great",
            "Browser navigation works well",
            "This is unrelated",
        ],
    );

    let results = filter_blocks(&doc, "navigation", 10);
    assert_eq!(results.len(), 2);

    // Both should be word boundary matches (tier 2)
    for result in &results {
        match result {
            QuickOpenResult::Block { tier, text, .. } => {
                assert_eq!(*tier, 4);
                assert!(text.contains("navigation"));
            }
            _ => panic!("Expected Block result"),
        }
    }
}

#[test]
fn test_filter_blocks_excludes_empty_blocks() {
    let doc = doc_with_blocks("Test Page", &["Hello world", "", "   ", "Foo bar"]);
    let results = filter_blocks(&doc, "o", 10);

    // Should only match "Hello world" and "Foo bar", not empty blocks
    assert_eq!(results.len(), 2);
}

#[test]
fn test_filter_blocks_case_insensitive() {
    let doc = doc_with_blocks("Test Page", &["Hello WORLD", "foo BAR"]);

    let results = filter_blocks(&doc, "world", 10);
    assert_eq!(results.len(), 1);

    let results = filter_blocks(&doc, "WORLD", 10);
    assert_eq!(results.len(), 1);

    let results = filter_blocks(&doc, "WoRlD", 10);
    assert_eq!(results.len(), 1);
}

#[test]
fn test_filter_blocks_word_boundary_vs_substring() {
    let doc = doc_with_blocks(
        "Test Page",
        &[
            "navigation is great", // Word boundary
            "subnavigation works", // Substring
        ],
    );

    let results = filter_blocks(&doc, "navigation", 10);
    assert_eq!(results.len(), 2);

    // First result should be word boundary (tier 2)
    match &results[0] {
        QuickOpenResult::Block { tier, text, .. } => {
            assert_eq!(*tier, 4);
            assert!(text.contains("navigation is great"));
        }
        _ => panic!("Expected Block result"),
    }

    // Second result should be substring (tier 3)
    match &results[1] {
        QuickOpenResult::Block { tier, text, .. } => {
            assert_eq!(*tier, 5);
            assert!(text.contains("subnavigation"));
        }
        _ => panic!("Expected Block result"),
    }
}

// Context preview tests

#[test]
fn test_context_preview_at_start() {
    let text = "navigation feature is great for browsing";
    let preview = generate_context_preview(text, 0, 10); // "navigation"

    // Should not have leading ellipsis
    assert!(!preview.starts_with("..."));
    assert!(preview.contains("navigation"));

    // Should have trailing ellipsis if text is long
    if text.len() > 60 {
        assert!(preview.ends_with("..."));
    }
}

#[test]
fn test_context_preview_in_middle() {
    let text =
        "This is a very long text with the word navigation somewhere in the middle of it all";
    let match_pos = text.find("navigation").unwrap();
    let preview = generate_context_preview(text, match_pos, 10); // "navigation"

    // Should have both leading and trailing ellipsis
    assert!(preview.starts_with("..."));
    assert!(preview.ends_with("..."));
    assert!(preview.contains("navigation"));
}

#[test]
fn test_context_preview_at_end() {
    let text = "This is a very long text that ends with the word navigation";
    let match_pos = text.find("navigation").unwrap();
    let preview = generate_context_preview(text, match_pos, 10); // "navigation"

    // Should have leading ellipsis
    assert!(preview.starts_with("..."));
    // Should not have trailing ellipsis
    assert!(!preview.ends_with("..."));
    assert!(preview.contains("navigation"));
}

#[test]
fn test_context_preview_short_text() {
    let text = "short navigation text";
    let match_pos = text.find("navigation").unwrap();
    let preview = generate_context_preview(text, match_pos, 10); // "navigation"

    // Should not have ellipsis for short text
    assert!(!preview.starts_with("..."));
    assert!(!preview.ends_with("..."));
    assert_eq!(preview, text);
}

#[test]
fn test_context_preview_length() {
    let text = "a".repeat(200); // Very long text
    let preview = generate_context_preview(&text, 100, 5);

    // Preview should be around 60 chars + ellipsis
    assert!(preview.len() <= 66); // 60 + "..." prefix + "..." suffix
}

#[test]
fn test_context_preview_with_utf8() {
    let text = "Plattform\nthema: New Platform Board\nzeit: 2023-10-11T14:00:00\n\nDas ist ein Test mit Umlauten: äöü ÄÖÜ ß";
    let match_pos = text.find("Umlauten").unwrap();
    let preview = generate_context_preview(text, match_pos, 8);

    // Should handle UTF-8 characters correctly without panicking
    assert!(preview.contains("Umlauten"));
    assert!(preview.contains("äöü"));
}

#[test]
fn test_block_list_preview_is_single_line() {
    let preview = block_list_preview("first line\nsecond navigation line", "navigation");
    assert!(!preview.contains('\n'));
    assert!(preview.contains("navigation"));
}

#[test]
fn test_selected_block_detail_uses_full_text() {
    let results = vec![QuickOpenResult::Block {
        page_name: "Page".to_string(),
        page_key: PageKey::from_name("Page"),
        block_id: crate::core::document::BlockId::new(),
        text: "first line\nsecond line".to_string(),
        tier: 4,
    }];

    let detail = selected_block_detail(&results, 0, "line").expect("detail");
    assert_eq!(detail, "first line\nsecond line");
}

// Quote-insensitive matching (190D)

fn page_tier(results: &[QuickOpenResult], name: &str) -> Option<u8> {
    results.iter().find_map(|result| match result {
        QuickOpenResult::Page {
            display_name, tier, ..
        } if display_name == name => Some(*tier),
        _ => None,
    })
}

#[test]
fn test_quote_folding_page_name_is_exact_tier_zero() {
    let doc = doc_with_pages(&["„Foo“"]);
    assert_eq!(
        page_tier(&filter_pages(&doc, "\"foo\"", 10), "„Foo“"),
        Some(0)
    );
    assert_eq!(
        page_tier(&filter_pages(&doc, "“foo”", 10), "„Foo“"),
        Some(0)
    );
}

#[test]
fn test_quote_folding_page_name_prefix_and_substring_tiers() {
    let doc = doc_with_pages(&["„Foo“ Bar", "Say ‘Foo’ now", "geht’s los"]);
    let results = filter_pages(&doc, "\"foo", 10);
    assert_eq!(page_tier(&results, "„Foo“ Bar"), Some(1));
    assert_eq!(page_tier(&results, "Say ‘Foo’ now"), None);

    let results = filter_pages(&doc, "'foo'", 10);
    assert_eq!(page_tier(&results, "Say ‘Foo’ now"), Some(2));

    let results = filter_pages(&doc, "geht's", 10);
    assert_eq!(page_tier(&results, "geht’s los"), Some(1));
    let results = filter_pages(&doc, "geht‚s", 10);
    assert_eq!(page_tier(&results, "geht’s los"), Some(1));
}

#[test]
fn test_quote_folding_does_not_mix_double_and_single_quotes() {
    let doc = doc_with_pages(&["„Foo“"]);
    assert_eq!(page_tier(&filter_pages(&doc, "'foo'", 10), "„Foo“"), None);
}

#[test]
fn test_quote_folding_alias_tiers() {
    let mut doc = Document::new();
    let key = PageKey::from_name("Project Alpha");
    doc.get_or_create_page("Project Alpha".to_string());
    doc.add_property_block(&key, "alias:: „Alpha“, Legacy ‘Beta’");

    assert_eq!(
        page_tier(&filter_pages(&doc, "\"alpha\"", 10), "Project Alpha"),
        Some(0)
    );
    assert_eq!(
        page_tier(&filter_pages(&doc, "legacy 'be", 10), "Project Alpha"),
        Some(1)
    );
    assert_eq!(
        page_tier(&filter_pages(&doc, "'beta", 10), "Project Alpha"),
        Some(2)
    );
}

#[test]
fn test_quote_folding_block_text_matches_and_keeps_word_tier() {
    let mut doc = Document::new();
    let page = doc.get_or_create_page("Host".to_string());
    let page_key = page.key.clone();
    let block = doc.create_block_with_text("er sagte „Hallo“ und ging");
    doc.add_root_block_to_page(&page_key, block);
    let block = doc.create_block_with_text("das geht’s gut");
    doc.add_root_block_to_page(&page_key, block);

    let results = filter_blocks(&doc, "\"hallo\"", 10);
    assert_eq!(results.len(), 1);
    assert!(matches!(
        &results[0],
        QuickOpenResult::Block { tier: 4, .. }
    ));

    let results = filter_blocks(&doc, "geht's", 10);
    assert_eq!(results.len(), 1);

    // A quote before the match counts as a word boundary, like `"`.
    let results = filter_blocks(&doc, "hallo", 10);
    assert!(matches!(
        &results[0],
        QuickOpenResult::Block { tier: 4, .. }
    ));
}

#[test]
fn test_quote_folding_highlight_range_covers_original_characters() {
    use crate::core::page_query::find_folded_range;

    let text = "äö „Foo“ ü geht’s";
    let range = find_folded_range(text, "\"foo\"").expect("match");
    assert_eq!(&text[range], "„Foo“");

    let range = find_folded_range(text, "t's").expect("match");
    assert_eq!(&text[range], "t’s");

    // Multi-byte quotes before and after the match; query without quotes.
    let range = find_folded_range(text, "foo").expect("match");
    assert_eq!(&text[range], "Foo");

    assert_eq!(find_folded_range(text, "'foo'"), None);
    assert_eq!(find_folded_range(text, ""), None);
}

#[test]
fn test_find_folded_range_with_prefolded_query() {
    use crate::core::page_query::{find_folded_range_with, fold_for_search};

    let query = fold_for_search("\"Foo\"");
    assert_eq!(query, "\"foo\"");

    // Non-matching block.
    assert_eq!(find_folded_range_with("äö „bar“ ü", &query), None);

    // Match after multi-byte quotes and letters whose lowercase differs.
    let text = "ÄÖ ‚x‘ „Foo“ ü";
    let range = find_folded_range_with(text, &query).expect("match");
    assert_eq!(&text[range], "„Foo“");

    assert_eq!(find_folded_range_with(text, ""), None);
}

#[test]
fn test_quote_folding_block_list_preview_centres_on_match() {
    let text = format!("{} „Ziel“ rest", "ä".repeat(60));
    let preview = block_list_preview(&text, "\"ziel\"");
    assert!(preview.contains("„Ziel“"));
}

#[test]
fn test_quote_folding_keeps_create_offer_for_straight_quotes() {
    let doc = doc_with_pages(&["„Foo“"]);
    let mut state = QuickOpenState::new(20);
    state.set_input("\"Foo\"".to_string(), &doc);

    assert_eq!(page_tier(&state.results, "„Foo“"), Some(0));
    assert!(state.results.iter().any(|result| {
        matches!(result, QuickOpenResult::CreateNewPage { title } if title == "\"Foo\"")
    }));
}

// Tests for QuickOpenState integration

#[test]
fn test_refresh_combines_page_and_block_results() {
    let mut doc = Document::new();

    // Create a page with blocks containing "search"
    let page = doc.get_or_create_page("Test Page".to_string());
    let page_key = page.key.clone();
    let block1 = doc.create_block_with_text("This contains search term");
    let block2 = doc.create_block_with_text("Another search result");
    doc.add_root_block_to_page(&page_key, block1);
    doc.add_root_block_to_page(&page_key, block2);

    // Create another page that matches "search" in name
    doc.get_or_create_page("Search Page".to_string());

    let mut state = QuickOpenState::new(20);
    state.set_input("search".to_string(), &doc);

    // Should have both page and block results
    assert!(state.results.len() >= 2);

    // First result should be the page (tier 0 - display name prefix)
    match &state.results[0] {
        QuickOpenResult::Page { display_name, .. } => {
            assert_eq!(display_name, "Search Page");
        }
        _ => panic!("Expected Page result first"),
    }

    // Subsequent results should include blocks
    let has_block_results = state
        .results
        .iter()
        .any(|r| matches!(r, QuickOpenResult::Block { .. }));
    assert!(has_block_results, "Should have block results");
}

#[test]
fn test_refresh_respects_max_results() {
    let mut doc = Document::new();

    // Create 10 pages that match "page"
    for i in 1..=10 {
        doc.get_or_create_page(format!("Page {}", i));
    }

    // Create state with max_results = 5
    let mut state = QuickOpenState::new(5);
    state.set_input("page".to_string(), &doc);

    // Should respect max_results limit
    let page_count = state
        .results
        .iter()
        .filter(|result| matches!(result, QuickOpenResult::Page { .. }))
        .count();
    assert!(
        page_count <= 5,
        "Should have at most 5 page results, got {}",
        page_count
    );
}

#[test]
fn test_refresh_adds_create_row_when_query_is_not_exact_page_name() {
    let doc = doc_with_pages(&["Navigation Guide"]);
    let mut state = QuickOpenState::new(20);
    state.set_input("nav".to_string(), &doc);

    assert!(state.results.iter().any(|result| {
        matches!(
            result,
            QuickOpenResult::CreateNewPage { title } if title == "nav"
        )
    }));
}

#[test]
fn test_refresh_hides_create_row_for_exact_existing_page_name() {
    let doc = doc_with_pages(&["Navigation Guide"]);
    let mut state = QuickOpenState::new(20);
    state.set_input(" navigation guide ".to_string(), &doc);

    assert!(
        !state
            .results
            .iter()
            .any(|result| { matches!(result, QuickOpenResult::CreateNewPage { .. }) })
    );
}

#[test]
fn test_refresh_keeps_create_row_alongside_other_matches() {
    let mut doc = Document::new();
    let page = doc.get_or_create_page("Navigation Guide".to_string());
    let page_key = page.key.clone();
    let block = doc.create_block_with_text("navigation details");
    doc.add_root_block_to_page(&page_key, block);

    let mut state = QuickOpenState::new(20);
    state.set_input("nav".to_string(), &doc);

    assert!(
        state
            .results
            .iter()
            .any(|result| matches!(result, QuickOpenResult::Page { .. }))
    );
    assert!(
        state
            .results
            .iter()
            .any(|result| matches!(result, QuickOpenResult::Block { .. }))
    );
    assert!(state.results.iter().any(|result| {
        matches!(result, QuickOpenResult::CreateNewPage { title } if title == "nav")
    }));
}

#[test]
fn test_tags_are_ordered_before_create_and_blocks() {
    let mut doc = Document::new();
    let page = doc.get_or_create_page("Host".to_string());
    let page_key = page.key.clone();
    let block = doc.create_block_with_text("Discuss #Meeting nav");
    doc.add_root_block_to_page(&page_key, block);

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let mut state = QuickOpenState::new(20);
    state.set_input_with_index("mee".to_string(), &doc, Some(&index));

    let tag_index = state
        .results
        .iter()
        .position(|result| matches!(result, QuickOpenResult::Tag { .. }))
        .expect("expected tag result");
    let create_index = state
        .results
        .iter()
        .position(|result| matches!(result, QuickOpenResult::CreateNewPage { .. }))
        .expect("expected create result");
    let block_index = state
        .results
        .iter()
        .position(|result| matches!(result, QuickOpenResult::Block { .. }))
        .expect("expected block result");

    assert!(tag_index < create_index);
    assert!(create_index < block_index);
}

#[test]
fn test_scroll_offset_tracks_visual_rows_including_headers() {
    let mut doc = Document::new();
    doc.get_or_create_page("Alpha".to_string());
    doc.get_or_create_page("Beta".to_string());
    doc.get_or_create_page("Gamma".to_string());
    doc.get_or_create_page("Delta".to_string());

    let mut state = QuickOpenState::new(20);
    state.set_viewport_height(2);
    state.set_input("a".to_string(), &doc);

    assert_eq!(state.scroll_offset(), 0);
    state.move_selection(1);
    assert_eq!(state.scroll_offset(), 1);
    state.move_selection(1);
    assert_eq!(state.scroll_offset(), 2);
}

#[test]
fn test_refresh_shows_all_results_when_max_results_high() {
    let mut doc = Document::new();

    // Create a page with 15 blocks containing "block"
    let page = doc.get_or_create_page("Test Page".to_string());
    let page_key = page.key.clone();
    for i in 1..=15 {
        let block_id = doc.create_block_with_text(&format!("This is block {}", i));
        doc.add_root_block_to_page(&page_key, block_id);
    }

    // Create state with high max_results
    let mut state = QuickOpenState::new(100);
    state.set_input("block".to_string(), &doc);

    // Should show all matching blocks
    let block_count = state
        .results
        .iter()
        .filter(|r| matches!(r, QuickOpenResult::Block { .. }))
        .count();
    assert_eq!(block_count, 15, "Should have all 15 block results");
}

#[test]
fn test_selection_navigation_across_page_and_block_results() {
    let mut doc = Document::new();

    // Create pages and blocks
    doc.get_or_create_page("Alpha Page".to_string());
    let page = doc.get_or_create_page("Beta Page".to_string());
    let page_key = page.key.clone();
    let block_id = doc.create_block_with_text("Contains alpha term");
    doc.add_root_block_to_page(&page_key, block_id);

    let mut state = QuickOpenState::new(20);
    state.set_input("alpha".to_string(), &doc);

    // Should have at least 2 results (1 page, 1 block)
    assert!(state.results.len() >= 2);
    let result_count = state.results.len();

    // Initial selection should be 0
    assert_eq!(state.selected, 0);

    // Move selection down
    state.move_selection(1);
    assert_eq!(state.selected, 1);

    // Move selection up
    state.move_selection(-1);
    assert_eq!(state.selected, 0);

    // Large positive moves clamp at end
    state.move_selection(result_count as isize);
    assert_eq!(state.selected, result_count - 1);

    // Moving above the start clamps at the beginning
    state.move_selection(-(result_count as isize));
    assert_eq!(state.selected, 0);
}

#[test]
fn test_refresh_with_empty_query_shows_no_results() {
    let mut doc = Document::new();

    // Create pages and blocks
    let page = doc.get_or_create_page("Test Page".to_string());
    let page_key = page.key.clone();
    let block_id = doc.create_block_with_text("Some content");
    doc.add_root_block_to_page(&page_key, block_id);

    let mut state = QuickOpenState::new(20);
    state.set_input("".to_string(), &doc);

    // With empty query, should show no results (v1.1 behavior)
    assert_eq!(state.results.len(), 0, "Empty query should show no results");
    assert_eq!(state.selected, 0, "Selection should be reset to 0");
}

#[test]
fn test_refresh_with_non_empty_query_shows_results() {
    let mut doc = Document::new();

    // Create pages and blocks
    let page = doc.get_or_create_page("Test Page".to_string());
    let page_key = page.key.clone();
    let block_id = doc.create_block_with_text("Some content");
    doc.add_root_block_to_page(&page_key, block_id);

    let mut state = QuickOpenState::new(20);
    state.set_input("test".to_string(), &doc);

    // With non-empty query, should show results
    assert!(
        !state.results.is_empty(),
        "Non-empty query should show results"
    );
}
