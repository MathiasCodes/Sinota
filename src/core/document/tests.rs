use super::*;

#[test]
fn test_block_id_uniqueness() {
    let id1 = BlockId::new();
    let id2 = BlockId::new();
    assert_ne!(id1, id2);
}

#[test]
fn test_page_key_canonicalization() {
    let key1 = PageKey::from_name("  Test  Page  ");
    let key2 = PageKey::from_name("test page");
    let key3 = PageKey::from_name("TEST PAGE");

    assert_eq!(key1, key2);
    assert_eq!(key2, key3);
    assert_eq!(key1.as_str(), "test page");
}

#[test]
fn test_page_key_canonicalization_edge_cases() {
    // Multiple spaces collapsed to single space
    let key1 = PageKey::from_name("Test    Multiple     Spaces");
    assert_eq!(key1.as_str(), "test multiple spaces");

    // Leading and trailing whitespace trimmed
    let key2 = PageKey::from_name("\n\t  Test  \t\n");
    assert_eq!(key2.as_str(), "test");

    // Mixed whitespace types
    let key3 = PageKey::from_name("Test\t\nPage\r\nName");
    assert_eq!(key3.as_str(), "test page name");

    // Empty after trimming
    let key4 = PageKey::from_name("   ");
    assert_eq!(key4.as_str(), "");

    // Single word
    let key5 = PageKey::from_name("  SingleWord  ");
    assert_eq!(key5.as_str(), "singleword");
}

#[test]
fn test_page_key_is_journal() {
    // Valid journal page keys
    let key1 = PageKey::from_name("2025_12_21");
    assert!(key1.is_journal());

    let key2 = PageKey::from_name("2026_01_08");
    assert!(key2.is_journal());

    // Non-journal page keys
    let key3 = PageKey::from_name("My Notes");
    assert!(!key3.is_journal());

    let key4 = PageKey::from_name("Project Plan");
    assert!(!key4.is_journal());

    // Edge cases
    let key5 = PageKey::from_name("2025_12_21 Notes"); // Has extra text
    assert!(!key5.is_journal());

    let key6 = PageKey::from_name("not-a-date");
    assert!(!key6.is_journal());
}

#[test]
fn test_page_display_name_preservation() {
    // Display name should preserve original casing
    let page1 = Page::new("Test Page".to_string());
    assert_eq!(page1.display_name, "Test Page");
    assert_eq!(page1.key.as_str(), "test page");

    let page2 = Page::new("UPPERCASE PAGE".to_string());
    assert_eq!(page2.display_name, "UPPERCASE PAGE");
    assert_eq!(page2.key.as_str(), "uppercase page");
}

#[test]
fn test_block_creation() {
    let block = Block::new();
    assert_eq!(block.revision, 0);
    assert!(block.parent.is_none());
    assert!(block.children.is_empty());
}

#[test]
fn test_block_revision_increment() {
    let mut block = Block::new();
    assert_eq!(block.revision, 0);

    block.increment_revision();
    assert_eq!(block.revision, 1);

    block.increment_revision();
    assert_eq!(block.revision, 2);
}

#[test]
fn test_block_id_serialization() {
    // BlockId should be serializable (used internally, not for Markdown persistence)
    let id = BlockId::new();
    let serialized = serde_json::to_string(&id).unwrap();
    let deserialized: BlockId = serde_json::from_str(&serialized).unwrap();
    assert_eq!(id, deserialized);
}

#[test]
fn test_page_key_serialization() {
    // PageKey should be serializable (used internally, not for Markdown persistence)
    let key = PageKey::from_name("Test Page");
    let serialized = serde_json::to_string(&key).unwrap();
    let deserialized: PageKey = serde_json::from_str(&serialized).unwrap();
    assert_eq!(key, deserialized);
    assert_eq!(deserialized.as_str(), "test page");
}

#[test]
fn test_document_creation() {
    let doc = Document::new();
    assert!(doc.blocks.is_empty());
    assert!(doc.pages.is_empty());
}

#[test]
fn test_create_block() {
    let mut doc = Document::new();
    let id1 = doc.create_block();
    let id2 = doc.create_block();

    assert_ne!(id1, id2);
    assert!(doc.get_block(&id1).is_some());
    assert!(doc.get_block(&id2).is_some());
}

#[test]
fn test_get_block() {
    let mut doc = Document::new();
    let id = doc.create_block();

    let block = doc.get_block(&id).unwrap();
    assert_eq!(block.id, id);
    assert_eq!(block.revision, 0);
    assert!(block.parent.is_none());
    assert!(block.children.is_empty());
}

#[test]
fn test_set_parent() {
    let mut doc = Document::new();
    let parent_id = doc.create_block();
    let child_id = doc.create_block();

    // Set parent
    assert!(doc.set_parent(&child_id, Some(parent_id)));

    // Verify child has parent
    let child = doc.get_block(&child_id).unwrap();
    assert_eq!(child.parent, Some(parent_id));

    // Verify parent has child
    let parent = doc.get_block(&parent_id).unwrap();
    assert_eq!(parent.children.len(), 1);
    assert_eq!(parent.children[0], child_id);
}

#[test]
fn test_set_parent_removes_from_old_parent() {
    let mut doc = Document::new();
    let parent1_id = doc.create_block();
    let parent2_id = doc.create_block();
    let child_id = doc.create_block();

    // Set first parent
    doc.set_parent(&child_id, Some(parent1_id));

    // Set second parent
    doc.set_parent(&child_id, Some(parent2_id));

    // Verify child has new parent
    let child = doc.get_block(&child_id).unwrap();
    assert_eq!(child.parent, Some(parent2_id));

    // Verify old parent no longer has child
    let parent1 = doc.get_block(&parent1_id).unwrap();
    assert!(parent1.children.is_empty());

    // Verify new parent has child
    let parent2 = doc.get_block(&parent2_id).unwrap();
    assert_eq!(parent2.children.len(), 1);
    assert_eq!(parent2.children[0], child_id);
}

#[test]
fn test_reorder_block() {
    let mut doc = Document::new();
    let parent_id = doc.create_block();
    let child1_id = doc.create_block();
    let child2_id = doc.create_block();
    let child3_id = doc.create_block();

    // Set up parent-child relationships
    doc.set_parent(&child1_id, Some(parent_id));
    doc.set_parent(&child2_id, Some(parent_id));
    doc.set_parent(&child3_id, Some(parent_id));

    // Verify initial order
    let parent = doc.get_block(&parent_id).unwrap();
    assert_eq!(parent.children, vec![child1_id, child2_id, child3_id]);

    // Reorder: move child3 to position 0
    assert!(doc.reorder_block(&child3_id, 0));

    // Verify new order
    let parent = doc.get_block(&parent_id).unwrap();
    assert_eq!(parent.children, vec![child3_id, child1_id, child2_id]);
}

#[test]
fn test_reorder_block_invalid_index() {
    let mut doc = Document::new();
    let parent_id = doc.create_block();
    let child_id = doc.create_block();

    doc.set_parent(&child_id, Some(parent_id));

    // Try to reorder to invalid index
    assert!(!doc.reorder_block(&child_id, 10));
}

#[test]
fn test_remove_block() {
    let mut doc = Document::new();
    let parent_id = doc.create_block();
    let child_id = doc.create_block();

    doc.set_parent(&child_id, Some(parent_id));

    // Remove child
    assert!(doc.remove_block(&child_id));

    // Verify child is gone
    assert!(doc.get_block(&child_id).is_none());

    // Verify parent no longer has child
    let parent = doc.get_block(&parent_id).unwrap();
    assert!(parent.children.is_empty());
}

#[test]
fn test_remove_nonexistent_block() {
    let mut doc = Document::new();
    let fake_id = BlockId::new();

    assert!(!doc.remove_block(&fake_id));
}

#[test]
fn test_get_or_create_page() {
    let mut doc = Document::new();

    // Create a new page
    let page1 = doc.get_or_create_page("Test Page".to_string());
    assert_eq!(page1.display_name, "Test Page");
    assert_eq!(page1.key.as_str(), "test page");
    assert!(page1.root_blocks.is_empty());

    // Get the same page again (should not create a new one)
    let page2 = doc.get_or_create_page("Test Page".to_string());
    assert_eq!(page2.display_name, "Test Page");

    // Different casing should return the same page
    let page3 = doc.get_or_create_page("TEST PAGE".to_string());
    assert_eq!(page3.key.as_str(), "test page");
}

#[test]
fn test_get_page_by_name() {
    let mut doc = Document::new();

    // Page doesn't exist yet
    assert!(doc.get_page_by_name("Test Page").is_none());

    // Create page
    doc.get_or_create_page("Test Page".to_string());

    // Now it should exist
    let page = doc.get_page_by_name("Test Page").unwrap();
    assert_eq!(page.display_name, "Test Page");

    // Case-insensitive lookup
    let page2 = doc.get_page_by_name("test page").unwrap();
    assert_eq!(page2.display_name, "Test Page");
}

#[test]
fn test_add_root_block_to_page() {
    let mut doc = Document::new();
    let block_id = doc.create_block();

    // Create page
    doc.get_or_create_page("Test Page".to_string());
    let page_key = PageKey::from_name("Test Page");

    // Add root block
    assert!(doc.add_root_block_to_page(&page_key, block_id));

    // Verify block was added
    let page = doc.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks.len(), 1);
    assert_eq!(page.root_blocks[0], block_id);
}

#[test]
fn test_add_multiple_root_blocks() {
    let mut doc = Document::new();
    let block1 = doc.create_block();
    let block2 = doc.create_block();
    let block3 = doc.create_block();

    doc.get_or_create_page("Test Page".to_string());
    let page_key = PageKey::from_name("Test Page");

    // Add multiple blocks
    doc.add_root_block_to_page(&page_key, block1);
    doc.add_root_block_to_page(&page_key, block2);
    doc.add_root_block_to_page(&page_key, block3);

    // Verify order
    let page = doc.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks.len(), 3);
    assert_eq!(page.root_blocks, vec![block1, block2, block3]);
}

#[test]
fn test_insert_root_block_at() {
    let mut doc = Document::new();
    let block1 = doc.create_block();
    let block2 = doc.create_block();
    let block3 = doc.create_block();

    doc.get_or_create_page("Test Page".to_string());
    let page_key = PageKey::from_name("Test Page");

    // Add blocks
    doc.add_root_block_to_page(&page_key, block1);
    doc.add_root_block_to_page(&page_key, block3);

    // Insert block2 in the middle
    assert!(doc.insert_root_block_at(&page_key, 1, block2));

    // Verify order
    let page = doc.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks, vec![block1, block2, block3]);
}

#[test]
fn test_insert_root_block_at_invalid_index() {
    let mut doc = Document::new();
    let block_id = doc.create_block();

    doc.get_or_create_page("Test Page".to_string());
    let page_key = PageKey::from_name("Test Page");

    // Try to insert at invalid index
    assert!(!doc.insert_root_block_at(&page_key, 10, block_id));
}

#[test]
fn test_remove_root_block_from_page() {
    let mut doc = Document::new();
    let block1 = doc.create_block();
    let block2 = doc.create_block();

    doc.get_or_create_page("Test Page".to_string());
    let page_key = PageKey::from_name("Test Page");

    doc.add_root_block_to_page(&page_key, block1);
    doc.add_root_block_to_page(&page_key, block2);

    // Remove first block
    assert!(doc.remove_root_block_from_page(&page_key, &block1));

    // Verify only block2 remains
    let page = doc.get_page(&page_key).unwrap();
    assert_eq!(page.root_blocks.len(), 1);
    assert_eq!(page.root_blocks[0], block2);
}

#[test]
fn test_remove_nonexistent_root_block() {
    let mut doc = Document::new();
    let block_id = doc.create_block();

    doc.get_or_create_page("Test Page".to_string());
    let page_key = PageKey::from_name("Test Page");

    // Try to remove block that's not in the page
    assert!(!doc.remove_root_block_from_page(&page_key, &block_id));
}

#[test]
fn test_remove_root_block_helper_clears_owner_lookup() {
    let mut doc = Document::new();
    doc.get_or_create_page("Page A".to_string());
    doc.get_or_create_page("Page B".to_string());
    let page_a = PageKey::from_name("Page A");
    let page_b = PageKey::from_name("Page B");

    let root_a = doc.create_block();
    let root_b = doc.create_block();
    assert!(doc.add_root_block_to_page(&page_a, root_a));
    assert!(doc.add_root_block_to_page(&page_b, root_b));

    assert_eq!(
        doc.find_page_of_block(&root_a)
            .expect("owner must exist")
            .key,
        page_a
    );
    assert!(doc.remove_root_block(&root_a));
    assert!(doc.find_page_of_block(&root_a).is_none());
    assert_eq!(
        doc.find_page_of_block(&root_b)
            .expect("other owner must exist")
            .key,
        page_b
    );
}

// ===== Phase B1: TextBuffer Integration Tests =====

#[test]
fn test_block_with_empty_text() {
    let block = Block::new();
    assert_eq!(block.text_content(), "");
    assert_eq!(block.text_len_bytes(), 0);
    assert_eq!(block.revision, 0);
}

#[test]
fn test_block_with_initial_text() {
    let block = Block::with_text("Hello, world!");
    assert_eq!(block.text_content(), "Hello, world!");
    assert_eq!(block.text_len_bytes(), 13);
    assert_eq!(block.revision, 0);
}

#[test]
fn test_block_insert_text() {
    let mut block = Block::with_text("Hello!");
    let initial_revision = block.revision;

    block.insert_text(5, " world");

    assert_eq!(block.text_content(), "Hello world!");
    assert_eq!(block.revision, initial_revision + 1);
}

#[test]
fn test_block_delete_text() {
    let mut block = Block::with_text("Hello, world!");
    let initial_revision = block.revision;

    block.delete_text(5, 7); // Remove ", "

    assert_eq!(block.text_content(), "Helloworld!");
    assert_eq!(block.revision, initial_revision + 1);
}

#[test]
fn test_block_multiple_edits_increment_revision() {
    let mut block = Block::with_text("Test");
    assert_eq!(block.revision, 0);

    block.insert_text(4, " text");
    assert_eq!(block.revision, 1);

    block.insert_text(0, "My ");
    assert_eq!(block.revision, 2);

    block.delete_text(0, 3); // Remove "My "
    assert_eq!(block.revision, 3);

    assert_eq!(block.text_content(), "Test text");
}

#[test]
fn test_block_insert_at_start() {
    let mut block = Block::with_text("world");
    block.insert_text(0, "Hello ");
    assert_eq!(block.text_content(), "Hello world");
}

#[test]
fn test_block_insert_at_end() {
    let mut block = Block::with_text("Hello");
    let len = block.text_len_bytes();
    block.insert_text(len, " world");
    assert_eq!(block.text_content(), "Hello world");
}

#[test]
fn test_block_delete_entire_text() {
    let mut block = Block::with_text("Delete me");
    let len = block.text_len_bytes();
    block.delete_text(0, len);
    assert_eq!(block.text_content(), "");
    assert_eq!(block.text_len_bytes(), 0);
}

#[test]
fn test_block_large_text_insert() {
    // Test with a large string (10k chars) to verify rope efficiency
    let large_text = "a".repeat(10_000);
    let mut block = Block::with_text(&large_text);

    assert_eq!(block.text_len_bytes(), 10_000);

    // Insert in the middle
    block.insert_text(5_000, "MIDDLE");

    assert_eq!(block.text_len_bytes(), 10_006);
    assert_eq!(&block.text_content()[5_000..5_006], "MIDDLE");
}

#[test]
fn test_block_large_text_delete() {
    // Test with a large string (10k chars) to verify rope efficiency
    let large_text = "a".repeat(10_000);
    let mut block = Block::with_text(&large_text);

    // Delete a large chunk from the middle
    block.delete_text(2_000, 8_000);

    assert_eq!(block.text_len_bytes(), 4_000);
    assert_eq!(block.text_content(), "a".repeat(4_000));
}

#[test]
fn test_block_unicode_text() {
    let mut block = Block::with_text("Hello 世界");

    // "世界" is 6 bytes (3 bytes per character)
    assert_eq!(block.text_len_bytes(), 12); // "Hello " (6) + "世界" (6)

    // Insert emoji
    block.insert_text(6, "🌍 ");

    // 🌍 is 4 bytes
    assert_eq!(block.text_content(), "Hello 🌍 世界");
}

#[test]
fn test_block_multiline_text() {
    let text = "Line 1\nLine 2\nLine 3";
    let mut block = Block::with_text(text);

    assert_eq!(block.text_content(), text);

    // Insert at line break
    block.insert_text(6, " end");
    assert_eq!(block.text_content(), "Line 1 end\nLine 2\nLine 3");
}

#[test]
fn test_document_create_block_with_text() {
    let mut doc = Document::new();
    let block_id = doc.create_block();

    // Get mutable reference and add text
    if let Some(block) = doc.get_block_mut(&block_id) {
        block.insert_text(0, "Initial text");
    }

    // Verify text was added
    let block = doc.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "Initial text");
    assert_eq!(block.revision, 1);
}

#[test]
fn test_find_page_of_block_single_page() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test Page".to_string());
    let page_key = PageKey::from_name("Test Page");

    let block_id = doc.create_block();
    doc.add_root_block_to_page(&page_key, block_id);

    let found = doc.find_page_of_block(&block_id).unwrap();
    assert_eq!(found.key, page_key);
}

#[test]
fn test_find_page_of_block_nested() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test Page".to_string());
    let page_key = PageKey::from_name("Test Page");

    let root_id = doc.create_block();
    doc.add_root_block_to_page(&page_key, root_id);

    let child_id = doc.create_block();
    doc.set_parent(&child_id, Some(root_id));

    let grandchild_id = doc.create_block();
    doc.set_parent(&grandchild_id, Some(child_id));

    // All blocks should find the same page
    assert_eq!(doc.find_page_of_block(&root_id).unwrap().key, page_key);
    assert_eq!(doc.find_page_of_block(&child_id).unwrap().key, page_key);
    assert_eq!(
        doc.find_page_of_block(&grandchild_id).unwrap().key,
        page_key
    );
}

#[test]
fn test_find_page_of_block_multiple_pages() {
    let mut doc = Document::new();

    // Create three journal pages
    doc.get_or_create_page("2025-12-19".to_string());
    doc.get_or_create_page("2025-12-20".to_string());
    doc.get_or_create_page("2025-12-21".to_string());

    let key_19 = PageKey::from_name("2025-12-19");
    let key_20 = PageKey::from_name("2025-12-20");
    let key_21 = PageKey::from_name("2025-12-21");

    // Create blocks for each page
    let block_19 = doc.create_block();
    let block_20 = doc.create_block();
    let block_21 = doc.create_block();

    doc.add_root_block_to_page(&key_19, block_19);
    doc.add_root_block_to_page(&key_20, block_20);
    doc.add_root_block_to_page(&key_21, block_21);

    // Each block should find its correct page
    assert_eq!(doc.find_page_of_block(&block_19).unwrap().key, key_19);
    assert_eq!(doc.find_page_of_block(&block_20).unwrap().key, key_20);
    assert_eq!(doc.find_page_of_block(&block_21).unwrap().key, key_21);
}

#[test]
fn test_find_page_of_block_updates_after_rename_page() {
    let mut doc = Document::new();
    doc.get_or_create_page("Old Name".to_string());
    let old_key = PageKey::from_name("Old Name");

    let root_id = doc.create_block();
    assert!(doc.add_root_block_to_page(&old_key, root_id));

    let new_key = doc
        .rename_page(&old_key, "New Name".to_string())
        .expect("rename should succeed");

    let owner = doc
        .find_page_of_block(&root_id)
        .expect("owner should exist");
    assert_eq!(owner.key, new_key);
}

#[test]
fn test_find_page_of_block_after_remove_root_block() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test Page".to_string());
    let page_key = PageKey::from_name("Test Page");

    let root_id = doc.create_block();
    assert!(doc.add_root_block_to_page(&page_key, root_id));
    assert!(doc.find_page_of_block(&root_id).is_some());

    assert!(doc.remove_root_block_from_page(&page_key, &root_id));
    assert!(doc.find_page_of_block(&root_id).is_none());
}

#[test]
fn test_add_property_block_updates_owner_lookup() {
    let mut doc = Document::new();
    doc.get_or_create_page("Test Page".to_string());
    let page_key = PageKey::from_name("Test Page");

    let property_id = doc
        .add_property_block(&page_key, "alias:: Example")
        .expect("property block should be created");

    let owner = doc
        .find_page_of_block(&property_id)
        .expect("property owner should exist");
    assert_eq!(owner.key, page_key);
}

#[test]
fn test_insert_page_registers_root_ownership_index() {
    let mut doc = Document::new();
    let root_id = doc.create_block();

    let mut page = Page::new("Inserted Page".to_string());
    page.root_blocks.push(root_id);
    let page_key = page.key.clone();
    doc.insert_page(page);

    let owner = doc
        .find_page_of_block(&root_id)
        .expect("owner should exist after page insert");
    assert_eq!(owner.key, page_key);
}

#[test]
fn test_find_page_of_block_not_found() {
    let doc = Document::new();
    let fake_id = BlockId::new();

    assert!(doc.find_page_of_block(&fake_id).is_none());
}

#[test]
fn test_find_page_of_block_orphan() {
    let mut doc = Document::new();
    let block_id = doc.create_block(); // Created but not added to any page

    // Block exists but not in any page's root_blocks
    assert!(doc.find_page_of_block(&block_id).is_none());
}

#[test]
fn test_walk_parent_chain_normal() {
    use std::ops::ControlFlow;

    let mut doc = Document::new();
    let root = doc.create_block();
    let child = doc.create_block();
    let grandchild = doc.create_block();

    doc.set_parent(&child, Some(root));
    doc.set_parent(&grandchild, Some(child));

    // Walk from grandchild to root
    let mut visited = Vec::new();
    doc.walk_parent_chain(grandchild, |block, depth| {
        visited.push((block.id, depth));
        ControlFlow::<()>::Continue(())
    });

    assert_eq!(visited.len(), 3);
    assert_eq!(visited[0], (grandchild, 0));
    assert_eq!(visited[1], (child, 1));
    assert_eq!(visited[2], (root, 2));
}

#[test]
fn test_walk_parent_chain_detects_cycle_without_visiting() {
    use std::ops::ControlFlow;

    let mut doc = Document::new();
    let first = doc.create_block();
    let second = doc.create_block();

    doc.set_parent(&first, Some(second));
    doc.set_parent(&second, Some(first));

    let mut visited = Vec::new();
    let result = doc.walk_parent_chain(first, |block, depth| {
        visited.push((block.id, depth));
        ControlFlow::<()>::Continue(())
    });

    assert_eq!(result, None);
    assert!(visited.is_empty());
}

// MD-C1: Block ID Type Tests

#[test]
fn test_new_block_has_temporary_id() {
    let block = Block::new();
    assert_eq!(block.id_type, BlockIdType::Temporary);
    assert!(!block.is_permanent());
}

#[test]
fn test_block_with_text_has_temporary_id() {
    let block = Block::with_text("test content");
    assert_eq!(block.id_type, BlockIdType::Temporary);
    assert!(!block.is_permanent());
}

#[test]
fn test_promote_to_permanent_preserves_id() {
    let mut block = Block::with_text("test");
    let original_id = block.id;

    assert_eq!(block.id_type, BlockIdType::Temporary);

    block.promote_to_permanent();

    assert_eq!(block.id_type, BlockIdType::Permanent);
    assert!(block.is_permanent());
    assert_eq!(block.id, original_id); // UUID unchanged
}

#[test]
fn test_with_id_text_and_type_creates_permanent_block() {
    let id = BlockId::new();
    let block = Block::with_id_text_and_type(id, "content", BlockIdType::Permanent);

    assert_eq!(block.id, id);
    assert_eq!(block.id_type, BlockIdType::Permanent);
    assert!(block.is_permanent());
    assert_eq!(block.text_content(), "content");
}

// MD-C3: Document-Level ID Management Tests

#[test]
fn test_document_tracks_permanent_ids() {
    let mut doc = Document::new();
    let block_id = doc.create_block();

    // Initially, block should not be in permanent set
    assert!(!doc.is_block_id_permanent(&block_id));
    assert_eq!(doc.permanent_block_ids().len(), 0);

    // Promote the block ID
    assert!(doc.promote_block_id(&block_id));

    // Now it should be in the permanent set
    assert!(doc.is_block_id_permanent(&block_id));
    assert_eq!(doc.permanent_block_ids().len(), 1);
    assert!(doc.permanent_block_ids().contains(&block_id));
}

#[test]
fn test_document_promote_idempotent() {
    let mut doc = Document::new();
    let block_id = doc.create_block();

    // Promote twice
    assert!(doc.promote_block_id(&block_id));
    assert!(doc.promote_block_id(&block_id));

    // Should still only have one entry
    assert_eq!(doc.permanent_block_ids().len(), 1);
    assert!(doc.is_block_id_permanent(&block_id));
}

#[test]
fn test_document_insert_block_with_permanent_id() {
    let mut doc = Document::new();
    let id = BlockId::new();
    let block = Block::with_id_text_and_type(id, "test", BlockIdType::Permanent);

    // Insert block with permanent ID
    assert!(doc.insert_block_with_id(block));

    // Should be tracked as permanent
    assert!(doc.is_block_id_permanent(&id));
    assert_eq!(doc.permanent_block_ids().len(), 1);
}

#[test]
fn test_document_remove_block_clears_permanent_id() {
    let mut doc = Document::new();
    let block_id = doc.create_block();

    // Promote and verify
    doc.promote_block_id(&block_id);
    assert!(doc.is_block_id_permanent(&block_id));

    // Remove block
    assert!(doc.remove_block(&block_id));

    // Should no longer be in permanent set
    assert!(!doc.is_block_id_permanent(&block_id));
    assert_eq!(doc.permanent_block_ids().len(), 0);
}

#[test]
fn test_walk_parent_chain_early_return() {
    use std::ops::ControlFlow;

    let mut doc = Document::new();
    let root = doc.create_block();
    let child = doc.create_block();
    let grandchild = doc.create_block();

    doc.set_parent(&child, Some(root));
    doc.set_parent(&grandchild, Some(child));

    // Find root block (early return)
    let result = doc.walk_parent_chain(grandchild, |block, _depth| {
        if block.parent.is_none() {
            ControlFlow::Break(block.id)
        } else {
            ControlFlow::Continue(())
        }
    });

    assert_eq!(result, Some(root));
}

#[test]
fn test_walk_parent_chain_nonexistent_block() {
    use std::ops::ControlFlow;

    let doc = Document::new();
    let fake_id = BlockId::new();

    let result = doc.walk_parent_chain(fake_id, |_block, _depth| ControlFlow::<()>::Continue(()));

    assert_eq!(result, None);
}

#[test]
fn test_walk_parent_chain_reaches_root() {
    use std::ops::ControlFlow;

    let mut doc = Document::new();
    let root = doc.create_block();

    // Walk from root (no parent)
    let mut count = 0;
    let result = doc.walk_parent_chain(root, |_block, _depth| {
        count += 1;
        ControlFlow::<()>::Continue(())
    });

    assert_eq!(count, 1); // Only visited root
    assert_eq!(result, None); // Reached root without early return
}

#[test]
fn test_find_page_of_block_returns_none_for_cycle() {
    let mut doc = Document::new();
    let page = PageKey::from_name("Cycle Page");
    doc.get_or_create_page("Cycle Page".to_string());

    let root = doc.create_block();
    let child = doc.create_block();
    assert!(doc.add_root_block_to_page(&page, root));
    doc.set_parent(&child, Some(root));
    doc.set_parent(&root, Some(child));

    assert!(doc.find_page_of_block(&root).is_none());
    assert!(doc.find_page_of_block(&child).is_none());
}

// ===== Block Reference Text Resolution Tests =====

#[test]
fn test_resolve_block_text_single_line() {
    let mut doc = Document::new();
    let block_id = doc.create_block_with_text("This is the referenced content");

    let resolved = doc.resolve_block_text(&block_id);
    assert_eq!(resolved, Some("This is the referenced content".to_string()));
}

#[test]
fn test_resolve_block_text_multiline_returns_first_line() {
    let mut doc = Document::new();
    let block_id = doc.create_block_with_text("First line\nSecond line\nThird line");

    let resolved = doc.resolve_block_text(&block_id);
    assert_eq!(resolved, Some("First line".to_string()));
}

#[test]
fn test_resolve_block_text_empty_block() {
    let mut doc = Document::new();
    let block_id = doc.create_block_with_text("");

    let resolved = doc.resolve_block_text(&block_id);
    assert_eq!(resolved, Some("".to_string()));
}

#[test]
fn test_resolve_block_text_nonexistent_block() {
    let doc = Document::new();
    let fake_id = BlockId::new();

    let resolved = doc.resolve_block_text(&fake_id);
    assert_eq!(resolved, None);
}

// ===== PageProperties Tests (PP-3) =====

// REFACTOR-08: PageProperties tests removed
// PageProperties struct has been removed in favor of property blocks
// Property functionality is now tested in:
// - src/core/persistence.rs: test_refactor_06_property_blocks_round_trip()
// - src/core/persistence.rs: test_refactor_06_frontmatter_serialization()

/*
#[test]
fn test_page_properties_from_frontmatter_tags() {
    let frontmatter = vec![
        ("tags".to_string(), "project, work, urgent".to_string()),
    ];

    let props = PageProperties::from_frontmatter(&frontmatter);

    assert_eq!(props.tags, vec!["project", "work", "urgent"]);
    assert!(props.aliases.is_empty());
    assert!(props.other.is_empty());
}

#[test]
fn test_page_properties_from_frontmatter_aliases() {
    let frontmatter = vec![
        ("alias".to_string(), "Alpha, Beta".to_string()),
    ];

    let props = PageProperties::from_frontmatter(&frontmatter);

    assert_eq!(props.aliases, vec!["Alpha", "Beta"]);
    assert!(props.tags.is_empty());
    assert!(props.other.is_empty());
}

#[test]
fn test_page_properties_from_frontmatter_case_insensitive() {
    let frontmatter = vec![
        ("TAGS".to_string(), "project".to_string()),
        ("Alias".to_string(), "Alpha".to_string()),
    ];

    let props = PageProperties::from_frontmatter(&frontmatter);

    assert_eq!(props.tags, vec!["project"]);
    assert_eq!(props.aliases, vec!["Alpha"]);
}

#[test]
fn test_page_properties_from_frontmatter_merge_tags() {
    let frontmatter = vec![
        ("tags".to_string(), "project, work".to_string()),
        ("tags".to_string(), "urgent".to_string()),
    ];

    let props = PageProperties::from_frontmatter(&frontmatter);

    assert_eq!(props.tags, vec!["project", "work", "urgent"]);
}

#[test]
fn test_page_properties_from_frontmatter_merge_aliases() {
    let frontmatter = vec![
        ("alias".to_string(), "Alpha".to_string()),
        ("alias".to_string(), "Beta, Gamma".to_string()),
    ];

    let props = PageProperties::from_frontmatter(&frontmatter);

    assert_eq!(props.aliases, vec!["Alpha", "Beta", "Gamma"]);
}

#[test]
fn test_page_properties_from_frontmatter_other_properties() {
    let frontmatter = vec![
        ("status".to_string(), "active".to_string()),
        ("priority".to_string(), "high".to_string()),
    ];

    let props = PageProperties::from_frontmatter(&frontmatter);

    assert_eq!(props.other.get("status"), Some(&"active".to_string()));
    assert_eq!(props.other.get("priority"), Some(&"high".to_string()));
    assert!(props.tags.is_empty());
    assert!(props.aliases.is_empty());
}

#[test]
fn test_page_properties_from_frontmatter_other_last_wins() {
    let frontmatter = vec![
        ("status".to_string(), "draft".to_string()),
        ("status".to_string(), "active".to_string()),
    ];

    let props = PageProperties::from_frontmatter(&frontmatter);

    assert_eq!(props.other.get("status"), Some(&"active".to_string()));
}

#[test]
fn test_page_properties_from_frontmatter_mixed() {
    let frontmatter = vec![
        ("tags".to_string(), "project, work".to_string()),
        ("alias".to_string(), "Alpha".to_string()),
        ("status".to_string(), "active".to_string()),
    ];

    let props = PageProperties::from_frontmatter(&frontmatter);

    assert_eq!(props.tags, vec!["project", "work"]);
    assert_eq!(props.aliases, vec!["Alpha"]);
    assert_eq!(props.other.get("status"), Some(&"active".to_string()));
}

#[test]
fn test_page_properties_from_frontmatter_with_slashes() {
    let frontmatter = vec![
        ("tags".to_string(), "project/alpha, work\\tasks".to_string()),
    ];

    let props = PageProperties::from_frontmatter(&frontmatter);

    assert_eq!(props.tags, vec!["project/alpha", "work\\tasks"]);
}

// ===== PageProperties Tests - Other Properties (PP-4) =====

#[test]
fn test_page_properties_from_frontmatter_empty_value_ignored() {
    let frontmatter = vec![
        ("empty".to_string(), "".to_string()),
        ("whitespace".to_string(), "   ".to_string()),
        ("status".to_string(), "active".to_string()),
    ];

    let props = PageProperties::from_frontmatter(&frontmatter);

    // Empty and whitespace-only values should be ignored
    assert_eq!(props.other.len(), 1);
    assert_eq!(props.other.get("status"), Some(&"active".to_string()));
    assert_eq!(props.other.get("empty"), None);
    assert_eq!(props.other.get("whitespace"), None);
}

#[test]
fn test_page_properties_from_frontmatter_value_trimmed() {
    let frontmatter = vec![
        ("status".to_string(), "  active  ".to_string()),
    ];

    let props = PageProperties::from_frontmatter(&frontmatter);

    assert_eq!(props.other.get("status"), Some(&"active".to_string()));
}
*/

#[test]
fn test_document_split_modules_preserve_page_lookup_and_dirty_state() {
    let mut doc = Document::new();
    let page_key = PageKey::from_name("Split Modules");
    doc.get_or_create_page("Split Modules".to_string());

    let root = doc.create_block_with_text("Root");
    let child = doc.create_block_with_text("Child");
    doc.add_root_block_to_page(&page_key, root);
    doc.set_parent(&child, Some(root));

    assert!(doc.find_page_of_block(&child).is_some());
    assert_eq!(doc.dirty_page_count(), 1);

    doc.mark_page_clean(&page_key);
    assert_eq!(doc.dirty_page_count(), 0);
}
