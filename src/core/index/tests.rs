use super::*;

#[test]
fn test_block_links_creation() {
    let links = BlockLinks::new(1);
    assert_eq!(links.revision, 1);
    assert!(links.pages.is_empty());
    assert!(links.page_display_names.is_empty());
    assert!(links.blocks.is_empty());
    assert!(links.tags.is_empty());
    assert!(links.tag_display_names.is_empty());
}

#[test]
fn test_link_index_creation() {
    let index = LinkIndex::new();
    let page_key = PageKey::from_name("test");

    assert!(index.get_page_backlinks(&page_key).is_empty());
}

#[test]
fn test_page_registry() {
    let mut index = LinkIndex::new();
    let key = PageKey::from_name("Test Page");

    index.register_page(key.clone(), "Test Page".to_string());

    let results = index.pages_by_prefix("test");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].0, key);
}

#[test]
fn test_unregister_page_removes_registry_entry() {
    let mut index = LinkIndex::new();
    let key = PageKey::from_name("Test Page");
    index.register_page(key.clone(), "Test Page".to_string());
    assert_eq!(index.pages_by_prefix("test").len(), 1);

    index.unregister_page(&key);
    assert!(index.pages_by_prefix("test").is_empty());
}

#[test]
fn test_remap_page_registration_moves_key_and_updates_name() {
    let mut index = LinkIndex::new();
    let old_key = PageKey::from_name("Old Name");
    let new_key = PageKey::from_name("New Name");
    index.register_page(old_key.clone(), "Old Name".to_string());

    index.remap_page_registration(&old_key, &new_key, "New Name".to_string());

    assert!(index.pages_by_prefix("old").is_empty());
    let new_results = index.pages_by_prefix("new");
    assert_eq!(new_results.len(), 1);
    assert_eq!(new_results[0].0, new_key);
    assert_eq!(new_results[0].1, "New Name");
}

#[test]
fn test_pages_by_prefix() {
    let mut index = LinkIndex::new();

    index.register_page(PageKey::from_name("Apple"), "Apple".to_string());
    index.register_page(PageKey::from_name("Application"), "Application".to_string());
    index.register_page(PageKey::from_name("Banana"), "Banana".to_string());

    let results = index.pages_by_prefix("app");
    assert_eq!(
        results
            .into_iter()
            .map(|(_, name)| name)
            .collect::<Vec<_>>(),
        vec!["Apple".to_string(), "Application".to_string()]
    );
}

#[test]
fn test_pages_by_prefix_canonicalization() {
    let mut index = LinkIndex::new();
    index.register_page(PageKey::from_name("My   Page"), "My   Page".to_string());
    index.register_page(PageKey::from_name("Other"), "Other".to_string());

    // Prefix lookup should be case-insensitive and use canonical key
    let results = index.pages_by_prefix("my p");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].0.as_str(), "my page");
    assert_eq!(results[0].1, "My   Page");
}

#[test]
fn test_pages_by_prefix_keeps_namespace_names_in_canonical_order() {
    let mut index = LinkIndex::new();
    index.register_page(
        PageKey::from_name("Project/Alpha"),
        "Project/Alpha".to_string(),
    );
    index.register_page(
        PageKey::from_name("Project Legacy"),
        "Project Legacy".to_string(),
    );
    index.register_page(
        PageKey::from_name("Project/Beta"),
        "Project/Beta".to_string(),
    );

    let results = index.pages_by_prefix("project");
    assert_eq!(
        results
            .into_iter()
            .map(|(_, name)| name)
            .collect::<Vec<_>>(),
        vec![
            "Project Legacy".to_string(),
            "Project/Alpha".to_string(),
            "Project/Beta".to_string(),
        ]
    );
}

#[test]
fn test_parse_page_links() {
    let links = BlockLinks::from_text("See [[My Page]] and [[My Page]] again", 1);
    let expected = PageKey::from_name("My Page");

    assert_eq!(links.revision, 1);
    assert_eq!(links.pages.len(), 1);
    assert_eq!(links.pages[0], expected);
    assert_eq!(
        links.page_display_names,
        vec![(expected.clone(), "My Page".to_string())]
    );
    assert!(links.blocks.is_empty());
    assert!(links.tags.is_empty());
    assert!(links.tag_display_names.is_empty());
}

#[test]
fn test_parse_journal_page_links_normalize_to_underscore_key() {
    let links = BlockLinks::from_text("See [[2025-12-19]] and [[2025_12_20]]", 1);
    assert_eq!(links.pages.len(), 2);
    assert_eq!(links.pages[0], PageKey::from_name("2025_12_19"));
    assert_eq!(links.pages[1], PageKey::from_name("2025_12_20"));
}

#[test]
fn test_parse_journal_page_links_dedupe_mixed_separators() {
    let links = BlockLinks::from_text("A [[2025-12-19]] B [[2025_12_19]]", 1);
    assert_eq!(links.pages.len(), 1);
    assert_eq!(links.pages[0], PageKey::from_name("2025_12_19"));
}

#[test]
fn test_parse_block_refs() {
    let uuid_str = "123e4567-e89b-12d3-a456-426614174000";
    let block_text = format!("Ref (({})) and duplicate (({}))", uuid_str, uuid_str);
    let links = BlockLinks::from_text(&block_text, 2);
    let expected = BlockId::from_str(uuid_str).unwrap();

    assert_eq!(links.revision, 2);
    assert_eq!(links.blocks.len(), 1);
    assert_eq!(links.blocks[0], expected);
    assert!(links.pages.is_empty());
    assert!(links.tags.is_empty());
}

#[test]
fn tag_index_keeps_a_tag_before_a_highlighted_tag() {
    let links = BlockLinks::from_text("#one #two#", 1);
    assert_eq!(links.tags, vec!["one"]);
    assert_eq!(
        links.tag_display_names,
        vec![("one".to_string(), "one".to_string())]
    );
}

#[test]
fn test_parse_tags_case_insensitive_dedup_l6() {
    let links = BlockLinks::from_text("Plan #Meeting and #meeting and #MEETING", 1);
    assert_eq!(links.tags, vec!["meeting".to_string()]);
    assert_eq!(
        links.tag_display_names,
        vec![("meeting".to_string(), "Meeting".to_string())]
    );
}

#[test]
fn test_parse_tags_excludes_inline_code_and_page_link_content() {
    let links = BlockLinks::from_text("`#skip` [[#skip]] [x](https://example.com/#skip) #keep", 1);
    assert_eq!(links.tags, vec!["keep".to_string()]);
}

#[test]
fn configured_link_schemes_exclude_markdown_label_tags_but_keep_standalone_tags() {
    let schemes = crate::core::config::LinksConfig {
        schemes: [("onenote".to_string(), "📓".to_string())].into(),
    }
    .resolve_schemes()
    .table;
    let links =
        BlockLinks::from_text_with_schemes("[Meeting #weekly](onenote:x) #weekly", 1, &schemes);
    assert_eq!(links.tags, vec!["weekly"]);
    assert_eq!(
        links.tag_display_names,
        vec![("weekly".into(), "weekly".into())]
    );

    let without_config = BlockLinks::from_text("[Meeting #weekly](onenote:x)", 1);
    assert_eq!(without_config.tags, vec!["weekly"]);
}

#[test]
fn scheme_aware_full_and_page_rebuilds_refresh_tag_membership() {
    let schemes = crate::core::config::LinksConfig {
        schemes: [("onenote".to_string(), "📓".to_string())].into(),
    }
    .resolve_schemes()
    .table;
    let mut document = crate::core::document::Document::new();
    let page_key = PageKey::from_name("Tags");
    document.get_or_create_page("Tags".to_string());
    let label_block = document.create_block();
    document
        .get_block_mut(&label_block)
        .unwrap()
        .insert_text(0, "[Meeting #weekly](onenote:x)");
    document.add_root_block_to_page(&page_key, label_block);
    let standalone_block = document.create_block();
    document
        .get_block_mut(&standalone_block)
        .unwrap()
        .insert_text(0, "#weekly");
    document.add_root_block_to_page(&page_key, standalone_block);

    let mut index = LinkIndex::new();
    index.rebuild_from_document_with_schemes(&document, &schemes);
    assert_eq!(index.blocks_by_tag("weekly"), vec![standalone_block]);
    assert_eq!(
        index.display_name_for_tag_target("weekly"),
        Some("weekly".into())
    );

    index.rebuild_from_document(&document);
    assert_eq!(index.blocks_by_tag("weekly").len(), 2);
    index.rebuild_for_page_with_schemes(&page_key, &document, None, &schemes);
    assert_eq!(index.blocks_by_tag("weekly"), vec![standalone_block]);
}

#[test]
fn test_set_and_get_block_links_in_index() {
    let mut index = LinkIndex::new();
    let block_id = BlockId::new();
    let links = BlockLinks::from_text(
        "See [[Page]] and ((123e4567-e89b-12d3-a456-426614174000))",
        3,
    );

    index.set_block_links(block_id, links.clone());
    let stored = index.get_block_links(&block_id).unwrap();

    assert_eq!(stored.revision, 3);
    assert_eq!(stored.pages.len(), 1);
    assert_eq!(stored.blocks.len(), 1);
    assert!(stored.tags.is_empty());
}

#[test]
fn test_page_backlinks_deduplication_l1() {
    let mut index = LinkIndex::new();
    let block_a = BlockId::new();

    index.set_block_links(
        block_a,
        BlockLinks::from_text("See [[My Page]] and [[My Page]]", 1),
    );

    let page_key = PageKey::from_name("My Page");
    let backlinks = index.get_page_backlinks(&page_key);

    assert_eq!(backlinks.len(), 1);
    assert_eq!(backlinks[0], block_a);
}

#[test]
fn test_block_backlinks_deduplication_l2() {
    let mut index = LinkIndex::new();
    let block_a = BlockId::new();
    let target_uuid = "123e4567-e89b-12d3-a456-426614174000";
    let target_block = BlockId::from_str(target_uuid).unwrap();

    index.set_block_links(
        block_a,
        BlockLinks::from_text(
            &format!("Ref (({})) and again (({}))", target_uuid, target_uuid),
            2,
        ),
    );

    let backlinks = index.get_block_backlinks(&target_block);
    assert_eq!(backlinks.len(), 1);
    assert_eq!(backlinks[0], block_a);
}

#[test]
fn test_delta_update_rebuilds_backlinks_l3() {
    let mut index = LinkIndex::new();
    let block_a = BlockId::new();

    index.set_block_links(block_a, BlockLinks::from_text("See [[A]]", 1));
    let a_key = PageKey::from_name("A");
    let b_key = PageKey::from_name("B");

    assert_eq!(index.get_page_backlinks(&a_key), vec![block_a]);
    assert!(index.get_page_backlinks(&b_key).is_empty());

    // Update same block with new links (simulating text edit)
    index.set_block_links(block_a, BlockLinks::from_text("See [[B]]", 2));

    assert!(index.get_page_backlinks(&a_key).is_empty());
    assert_eq!(index.get_page_backlinks(&b_key), vec![block_a]);
}

#[test]
fn test_no_change_same_revision_noop() {
    let mut index = LinkIndex::new();
    let block_a = BlockId::new();
    let links = BlockLinks::from_text("See [[A]]", 1);

    index.set_block_links(block_a, links.clone());
    // Re-applying same revision should not duplicate backlinks
    index.set_block_links(block_a, links);

    let a_key = PageKey::from_name("A");
    assert_eq!(index.get_page_backlinks(&a_key), vec![block_a]);
}

#[test]
fn membership_change_updates_reverse_indices_without_changing_revision() {
    let mut index = LinkIndex::new();
    let source = BlockId::new();
    let page = PageKey::from_name("Alice");
    let links = BlockLinks::from_text("[[Alice]] #Meeting", 7);

    index.set_block_links_with_membership(source, links.clone(), true);
    assert_eq!(index.get_page_backlinks(&page), vec![source]);
    assert_eq!(index.blocks_by_tag("meeting"), vec![source]);

    index.set_block_links_with_membership(source, links.clone(), false);
    assert!(index.get_page_backlinks(&page).is_empty());
    assert!(index.blocks_by_tag("meeting").is_empty());
    assert_eq!(index.get_block_links(&source).unwrap().revision, 7);
    assert_eq!(index.get_block_links(&source).unwrap().pages, links.pages);

    index.set_block_links_with_membership(source, links, true);
    assert_eq!(index.get_page_backlinks(&page), vec![source]);
    assert_eq!(index.blocks_by_tag("meeting"), vec![source]);
}

#[test]
fn test_split_reindexes_both_blocks_l4_split_case() {
    let mut index = LinkIndex::new();
    let block_a = BlockId::new();
    let block_b = BlockId::new();

    // After split: A keeps [[X]], new block B has [[Y]]
    index.set_block_links(block_a, BlockLinks::from_text("[[X]]", 1));
    index.set_block_links(block_b, BlockLinks::from_text("[[Y]]", 1));

    let x = PageKey::from_name("X");
    let y = PageKey::from_name("Y");

    assert_eq!(index.get_page_backlinks(&x), vec![block_a]);
    assert_eq!(index.get_page_backlinks(&y), vec![block_b]);
}

#[test]
fn test_merge_removes_deleted_block_l4_merge_case() {
    let mut index = LinkIndex::new();
    let block_a = BlockId::new();
    let block_b = BlockId::new();

    // Before merge: A links [[X]], B links [[X]] and [[Y]]
    index.set_block_links(block_a, BlockLinks::from_text("[[X]]", 1));
    index.set_block_links(block_b, BlockLinks::from_text("[[X]] [[Y]]", 1));

    let x = PageKey::from_name("X");
    let y = PageKey::from_name("Y");

    // Simulate merge: remove B, then reindex A with merged text ([[X]])
    index.remove_block_links(&block_b);
    index.set_block_links(block_a, BlockLinks::from_text("[[X]]", 2));

    assert_eq!(index.get_page_backlinks(&x), vec![block_a]);
    assert!(index.get_page_backlinks(&y).is_empty());
    assert!(index.get_block_backlinks(&block_b).is_empty());
}

#[test]
fn test_tag_backlinks_case_insensitive_l6() {
    let mut index = LinkIndex::new();
    let block_a = BlockId::new();
    let block_b = BlockId::new();

    index.set_block_links(block_a, BlockLinks::from_text("#Meeting", 1));
    index.set_block_links(block_b, BlockLinks::from_text("#meeting", 1));

    let mut backlinks = index.blocks_by_tag("meeting");
    backlinks.sort_by_key(|id| id.as_uuid().to_string());

    let mut expected = vec![block_a, block_b];
    expected.sort_by_key(|id| id.as_uuid().to_string());
    assert_eq!(backlinks, expected);
}

#[test]
fn test_tag_and_page_link_backlinks_stay_distinct_l7() {
    let mut index = LinkIndex::new();
    let block = BlockId::new();

    index.set_block_links(block, BlockLinks::from_text("#Meeting [[Meeting]]", 1));

    assert_eq!(index.blocks_by_tag("meeting"), vec![block]);
    assert_eq!(
        index.get_page_backlinks(&PageKey::from_name("Meeting")),
        vec![block]
    );
}

#[test]
fn test_tag_targets_are_sorted_canonical_keys() {
    let mut index = LinkIndex::new();
    let block_a = BlockId::new();
    let block_b = BlockId::new();
    let block_c = BlockId::new();

    index.set_block_links(block_a, BlockLinks::from_text("#alpha", 1));
    index.set_block_links(block_b, BlockLinks::from_text("#Meeting", 1));
    index.set_block_links(block_c, BlockLinks::from_text("#zeta", 1));

    assert_eq!(
        index.tag_targets(),
        vec![
            "alpha".to_string(),
            "meeting".to_string(),
            "zeta".to_string()
        ]
    );
}

#[test]
fn test_tag_display_name_prefers_first_seen_casing() {
    let mut index = LinkIndex::new();
    let block_a = BlockId::new();
    let block_b = BlockId::new();

    index.set_block_links(block_a, BlockLinks::from_text("#Meeting", 1));
    index.set_block_links(block_b, BlockLinks::from_text("#meeting", 1));

    assert_eq!(
        index.display_name_for_tag_target("meeting"),
        Some("Meeting".to_string())
    );
}

#[test]
fn test_tag_display_name_falls_back_when_first_seen_source_is_removed() {
    let mut index = LinkIndex::new();
    let block_a = BlockId::new();
    let block_b = BlockId::new();

    index.set_block_links(block_a, BlockLinks::from_text("#Meeting", 1));
    index.set_block_links(block_b, BlockLinks::from_text("#meeting", 1));
    index.remove_block_links(&block_a);

    assert_eq!(
        index.display_name_for_tag_target("meeting"),
        Some("meeting".to_string())
    );
}

#[test]
fn test_rebuild_from_document() {
    use crate::core::document::Document;

    // Create a document with links
    let mut doc = Document::new();

    // Create page "Test Page"
    let _ = doc.get_or_create_page("Test Page".to_string());
    let key = PageKey::from_name("Test Page");

    // Create blocks with links
    let block1 = doc.create_block();
    doc.get_block_mut(&block1)
        .unwrap()
        .insert_text(0, "See [[Other Page]]");
    doc.add_root_block_to_page(&key, block1);

    let block2 = doc.create_block();
    doc.get_block_mut(&block2)
        .unwrap()
        .insert_text(0, "Link to [[Test Page]]");
    doc.add_root_block_to_page(&key, block2);

    // Rebuild index
    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    // Verify page registry
    let pages = index.pages_by_prefix("test");
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].1, "Test Page");

    // Verify backlinks
    let other_key = PageKey::from_name("Other Page");
    let test_key = PageKey::from_name("Test Page");

    let other_backlinks = index.get_page_backlinks(&other_key);
    assert_eq!(other_backlinks.len(), 1);
    assert_eq!(other_backlinks[0], block1);

    let test_backlinks = index.get_page_backlinks(&test_key);
    assert_eq!(test_backlinks.len(), 1);
    assert_eq!(test_backlinks[0], block2);
}

#[test]
fn test_rebuild_from_document_rebuilds_namespace_children_once() {
    use crate::core::document::Document;

    let mut doc = Document::new();
    doc.get_or_create_page("Project/Alpha".to_string());
    doc.get_or_create_page("Project/Beta".to_string());
    doc.get_or_create_page("Personal/Notes".to_string());

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    assert_eq!(index.rebuild_count(), 1);
    assert_eq!(index.namespace_rebuild_count(), 1);
    assert_eq!(
        index.namespace_targets(),
        vec![
            PageKey::from_name("Personal"),
            PageKey::from_name("Project"),
        ]
    );
}

#[test]
fn test_rebuild_clears_existing_data() {
    use crate::core::document::Document;

    let mut index = LinkIndex::new();

    // Add some existing data
    let old_block = BlockId::new();
    index.set_block_links(old_block, BlockLinks::from_text("[[Old Page]]", 1));
    index.register_page(PageKey::from_name("Old Page"), "Old Page".to_string());

    // Verify data exists
    let old_key = PageKey::from_name("Old Page");
    assert_eq!(index.get_page_backlinks(&old_key).len(), 1);
    assert_eq!(index.pages_by_prefix("old").len(), 1);

    // Rebuild from empty document
    let doc = Document::new();
    index.rebuild_from_document(&doc);

    // Verify data is cleared
    assert!(index.get_page_backlinks(&old_key).is_empty());
    assert!(index.pages_by_prefix("old").is_empty());
}

#[test]
fn test_rebuild_for_page_removes_old_links() {
    use crate::core::document::Document;

    let mut doc = Document::new();
    let mut index = LinkIndex::new();

    // Create page "Test Page" with a block linking to "Old Target"
    let _ = doc.get_or_create_page("Test Page".to_string());
    let page_key = PageKey::from_name("Test Page");

    let block1 = doc.create_block();
    doc.get_block_mut(&block1)
        .unwrap()
        .insert_text(0, "Link to [[Old Target]]");
    doc.add_root_block_to_page(&page_key, block1);

    // Build initial index
    index.rebuild_from_document(&doc);

    // Verify initial backlinks
    let old_target = PageKey::from_name("Old Target");
    assert_eq!(index.get_page_backlinks(&old_target).len(), 1);
    assert_eq!(index.get_page_backlinks(&old_target)[0], block1);

    // Modify the block to link to "New Target" instead
    let text_len = doc.get_block(&block1).unwrap().text_len_bytes();
    doc.get_block_mut(&block1).unwrap().delete_text(0, text_len);
    doc.get_block_mut(&block1)
        .unwrap()
        .insert_text(0, "Link to [[New Target]]");

    // Rebuild index for this page
    index.rebuild_for_page(&page_key, &doc, None);

    // Verify old link is removed and new link is added
    assert!(index.get_page_backlinks(&old_target).is_empty());

    let new_target = PageKey::from_name("New Target");
    assert_eq!(index.get_page_backlinks(&new_target).len(), 1);
    assert_eq!(index.get_page_backlinks(&new_target)[0], block1);
}

#[test]
fn test_rebuild_for_page_removes_stale_old_block_ids() {
    use crate::core::document::Document;

    let mut doc = Document::new();
    let mut index = LinkIndex::new();
    let _ = doc.get_or_create_page("Test Page".to_string());
    let page_key = PageKey::from_name("Test Page");

    let active_block = doc.create_block();
    doc.get_block_mut(&active_block)
        .unwrap()
        .insert_text(0, "Link to [[Fresh Target]]");
    doc.add_root_block_to_page(&page_key, active_block);

    let stale_block = BlockId::new();
    index.set_block_links(
        stale_block,
        BlockLinks::from_text("Link to [[Stale Target]]", 1),
    );
    assert_eq!(
        index.get_page_backlinks(&PageKey::from_name("Stale Target")),
        vec![stale_block]
    );

    index.rebuild_for_page(&page_key, &doc, Some(&[stale_block]));

    assert!(
        index
            .get_page_backlinks(&PageKey::from_name("Stale Target"))
            .is_empty()
    );
    assert_eq!(
        index.get_page_backlinks(&PageKey::from_name("Fresh Target")),
        vec![active_block]
    );
}

#[test]
fn test_rebuild_for_page_preserves_other_pages() {
    use crate::core::document::Document;

    let mut doc = Document::new();
    let mut index = LinkIndex::new();

    // Create two pages with links
    let _ = doc.get_or_create_page("Page A".to_string());
    let page_a_key = PageKey::from_name("Page A");
    let block_a = doc.create_block();
    doc.get_block_mut(&block_a)
        .unwrap()
        .insert_text(0, "Link to [[Target A]]");
    doc.add_root_block_to_page(&page_a_key, block_a);

    let _ = doc.get_or_create_page("Page B".to_string());
    let page_b_key = PageKey::from_name("Page B");
    let block_b = doc.create_block();
    doc.get_block_mut(&block_b)
        .unwrap()
        .insert_text(0, "Link to [[Target B]]");
    doc.add_root_block_to_page(&page_b_key, block_b);

    // Build initial index
    index.rebuild_from_document(&doc);

    // Verify initial state
    let target_a = PageKey::from_name("Target A");
    let target_b = PageKey::from_name("Target B");
    assert_eq!(index.get_page_backlinks(&target_a).len(), 1);
    assert_eq!(index.get_page_backlinks(&target_b).len(), 1);

    // Modify Page A's block
    let text_len = doc.get_block(&block_a).unwrap().text_len_bytes();
    doc.get_block_mut(&block_a)
        .unwrap()
        .delete_text(0, text_len);
    doc.get_block_mut(&block_a)
        .unwrap()
        .insert_text(0, "Link to [[New Target]]");

    // Rebuild index only for Page A
    index.rebuild_for_page(&page_a_key, &doc, None);

    // Verify Page A's old link is removed
    assert!(index.get_page_backlinks(&target_a).is_empty());

    // Verify Page A's new link is added
    let new_target = PageKey::from_name("New Target");
    assert_eq!(index.get_page_backlinks(&new_target).len(), 1);

    // Verify Page B's links are unaffected
    assert_eq!(index.get_page_backlinks(&target_b).len(), 1);
    assert_eq!(index.get_page_backlinks(&target_b)[0], block_b);
}

#[test]
fn test_rebuild_for_page_handles_nested_blocks() {
    use crate::core::document::Document;

    let mut doc = Document::new();
    let mut index = LinkIndex::new();

    // Create page with nested blocks
    let _ = doc.get_or_create_page("Test Page".to_string());
    let page_key = PageKey::from_name("Test Page");

    let root_block = doc.create_block();
    doc.get_block_mut(&root_block)
        .unwrap()
        .insert_text(0, "Root [[Link A]]");
    doc.add_root_block_to_page(&page_key, root_block);

    let child_block = doc.create_block();
    doc.get_block_mut(&child_block)
        .unwrap()
        .insert_text(0, "Child [[Link B]]");
    doc.set_parent(&child_block, Some(root_block));

    // Build initial index
    index.rebuild_from_document(&doc);

    // Verify both links are indexed
    let link_a = PageKey::from_name("Link A");
    let link_b = PageKey::from_name("Link B");
    assert_eq!(index.get_page_backlinks(&link_a).len(), 1);
    assert_eq!(index.get_page_backlinks(&link_b).len(), 1);

    // Modify child block
    let text_len = doc.get_block(&child_block).unwrap().text_len_bytes();
    doc.get_block_mut(&child_block)
        .unwrap()
        .delete_text(0, text_len);
    doc.get_block_mut(&child_block)
        .unwrap()
        .insert_text(0, "Child [[Link C]]");

    // Rebuild index for this page
    index.rebuild_for_page(&page_key, &doc, None);

    // Verify root block link is preserved
    assert_eq!(index.get_page_backlinks(&link_a).len(), 1);

    // Verify child block old link is removed
    assert!(index.get_page_backlinks(&link_b).is_empty());

    // Verify child block new link is added
    let link_c = PageKey::from_name("Link C");
    assert_eq!(index.get_page_backlinks(&link_c).len(), 1);
}

#[test]
fn test_virtual_page_targets_excludes_existing_pages() {
    use crate::core::document::Document;

    let mut doc = Document::new();
    let host_page_key = PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());
    doc.get_or_create_page("Real Target".to_string());

    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "[[Real Target]] [[Virtual Target]]");
    doc.add_root_block_to_page(&host_page_key, block);

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let existing: HashSet<PageKey> = doc.pages().map(|page| page.key.clone()).collect();
    let targets = index.virtual_page_targets(&existing);

    assert_eq!(targets, vec![PageKey::from_name("Virtual Target")]);
}

#[test]
fn test_virtual_page_targets_are_sorted_deterministically() {
    use crate::core::document::Document;

    let mut doc = Document::new();
    let host_page_key = PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());

    let block = doc.create_block();
    doc.get_block_mut(&block)
        .unwrap()
        .insert_text(0, "[[Zulu]] [[alpha]] [[beta]]");
    doc.add_root_block_to_page(&host_page_key, block);

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let existing: HashSet<PageKey> = doc.pages().map(|page| page.key.clone()).collect();
    let targets = index.virtual_page_targets(&existing);

    assert_eq!(
        targets,
        vec![
            PageKey::from_name("alpha"),
            PageKey::from_name("beta"),
            PageKey::from_name("Zulu")
        ]
    );
}

#[test]
fn test_virtual_page_target_display_name_uses_first_seen_link_casing() {
    use crate::core::document::Document;

    let mut doc = Document::new();
    let host_page_key = PageKey::from_name("Host");
    doc.get_or_create_page("Host".to_string());

    let first = doc.create_block();
    doc.get_block_mut(&first)
        .unwrap()
        .insert_text(0, "See [[Beispiel]]");
    doc.add_root_block_to_page(&host_page_key, first);

    let second = doc.create_block();
    doc.get_block_mut(&second)
        .unwrap()
        .insert_text(0, "See [[beispiel]]");
    doc.add_root_block_to_page(&host_page_key, second);

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    let key = PageKey::from_name("beispiel");
    assert_eq!(
        index.display_name_for_page_target(&key),
        Some("Beispiel".to_string())
    );
}

#[test]
fn test_pages_in_namespace_lists_descendant_concrete_pages_l5() {
    let mut index = LinkIndex::new();
    index.register_page(
        PageKey::from_name("Project/Alpha"),
        "Project/Alpha".to_string(),
    );
    index.register_page(
        PageKey::from_name("Project/Beta/Notes"),
        "Project/Beta/Notes".to_string(),
    );
    index.register_page(
        PageKey::from_name("Personal/Ideas"),
        "Personal/Ideas".to_string(),
    );

    let project = index.pages_in_namespace(&PageKey::from_name("Project"));
    assert_eq!(
        project,
        vec![
            PageKey::from_name("Project/Alpha"),
            PageKey::from_name("Project/Beta/Notes")
        ]
    );

    let personal = index.pages_in_namespace(&PageKey::from_name("Personal"));
    assert_eq!(personal, vec![PageKey::from_name("Personal/Ideas")]);
}

#[test]
fn test_property_index_collects_known_keys_values_and_matching_pages() {
    use crate::core::document::Document;

    let mut doc = Document::new();
    let alpha_key = PageKey::from_name("Alpha");
    let beta_key = PageKey::from_name("Beta");
    let journal_key = PageKey::from_name("2026_04_08");

    doc.get_or_create_page("Alpha".to_string());
    doc.get_or_create_page("Beta".to_string());
    doc.get_or_create_page_with_key(journal_key.clone(), "2026-04-08".to_string());

    doc.add_property_block(&alpha_key, "status:: Open");
    doc.add_property_block(&alpha_key, "status:: Closed");
    doc.add_property_block(&alpha_key, "tags:: Project, Writing");
    doc.add_property_block(&beta_key, "status:: closed");
    doc.add_property_block(&beta_key, "tags:: project, Review");
    doc.add_property_block(&journal_key, "status:: archived");
    doc.add_property_block(&journal_key, "tags:: daily");

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    assert_eq!(
        index.property_keys(),
        vec!["status".to_string(), "tags".to_string()]
    );
    assert!(index.has_property_key("STATUS"));
    assert_eq!(
        index.pages_with_property_key("status"),
        vec![alpha_key.clone(), beta_key.clone()]
    );

    assert_eq!(
        index.property_values("status"),
        vec![PropertyValueMatch {
            canonical_value: "closed".to_string(),
            display_value: "Closed".to_string(),
            pages: vec![alpha_key.clone(), beta_key.clone()],
        }]
    );

    assert_eq!(
        index.property_values("tags"),
        vec![
            PropertyValueMatch {
                canonical_value: "project".to_string(),
                display_value: "Project".to_string(),
                pages: vec![alpha_key.clone(), beta_key.clone()],
            },
            PropertyValueMatch {
                canonical_value: "review".to_string(),
                display_value: "Review".to_string(),
                pages: vec![beta_key.clone()],
            },
            PropertyValueMatch {
                canonical_value: "writing".to_string(),
                display_value: "Writing".to_string(),
                pages: vec![alpha_key.clone()],
            },
        ]
    );

    assert_eq!(
        index.pages_with_property_value("status", "closed"),
        vec![alpha_key, beta_key]
    );
    assert!(
        index
            .pages_with_property_value("status", "archived")
            .is_empty()
    );
}

#[test]
fn test_property_index_dedupes_case_insensitive_matches() {
    use crate::core::document::Document;

    let mut doc = Document::new();
    let alpha_key = PageKey::from_name("Alpha");
    let beta_key = PageKey::from_name("Beta");
    doc.get_or_create_page("Alpha".to_string());
    doc.get_or_create_page("Beta".to_string());

    doc.add_property_block(&alpha_key, "status:: Open");
    doc.add_property_block(&beta_key, "STATUS:: open");
    doc.add_property_block(&alpha_key, "tags:: Project, project");
    doc.add_property_block(&beta_key, "tags:: project");

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);

    assert_eq!(
        index.property_values("status"),
        vec![PropertyValueMatch {
            canonical_value: "open".to_string(),
            display_value: "Open".to_string(),
            pages: vec![alpha_key.clone(), beta_key.clone()],
        }]
    );
    assert_eq!(
        index.pages_with_property_value("tags", "PROJECT"),
        vec![alpha_key, beta_key]
    );
}

#[test]
fn test_property_index_rebuild_for_page_refreshes_values_incrementally() {
    use crate::core::document::Document;

    let mut doc = Document::new();
    let alpha_key = PageKey::from_name("Alpha");
    doc.get_or_create_page("Alpha".to_string());
    doc.add_property_block(&alpha_key, "status:: open");
    doc.add_property_block(&alpha_key, "tags:: project");

    let mut index = LinkIndex::new();
    index.rebuild_from_document(&doc);
    assert_eq!(
        index.pages_with_property_value("status", "open"),
        vec![alpha_key.clone()]
    );

    let status_block = doc
        .get_property_blocks(&alpha_key)
        .into_iter()
        .find(|(_, key, _)| key.eq_ignore_ascii_case("status"))
        .map(|(block_id, _, _)| block_id)
        .expect("status property block");
    let text_len = doc.get_block(&status_block).unwrap().text_len_bytes();
    doc.get_block_mut(&status_block)
        .unwrap()
        .delete_text(0, text_len);
    doc.get_block_mut(&status_block)
        .unwrap()
        .insert_text(0, "status:: closed");

    index.rebuild_for_page(&alpha_key, &doc, None);

    assert!(index.pages_with_property_value("status", "open").is_empty());
    assert_eq!(
        index.pages_with_property_value("status", "closed"),
        vec![alpha_key.clone()]
    );

    doc.remove_page(&alpha_key);
    index.rebuild_for_page(&alpha_key, &doc, None);

    assert!(!index.has_property_key("status"));
    assert!(index.property_values("tags").is_empty());
}
