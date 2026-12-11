use crate::core::document::{Document, PageKey};

#[test]
fn test_get_property_value_ignores_invalid_lines() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test-page");
    document.get_or_create_page("test-page".to_string());

    // Add invalid and empty-key property blocks, plus a valid one
    document.add_property_block(&page_key, "not a property");
    document.add_property_block(&page_key, ":: value");
    document.add_property_block(&page_key, "tags:: project");

    // Add a content block to end property area
    let content = document.create_block();
    document.add_root_block_to_page(&page_key, content);

    assert_eq!(
        document.get_property_value(&page_key, "tags"),
        Some("project".to_string())
    );
    assert_eq!(document.get_property_value(&page_key, "alias"), None);
}

#[test]
fn test_get_property_blocks_includes_invalid_lines() {
    let mut document = Document::new();
    let page_key = PageKey::from_name("test-page");
    document.get_or_create_page("test-page".to_string());

    let invalid = document
        .add_property_block(&page_key, "heading: not a property")
        .unwrap();
    let empty_key = document.add_property_block(&page_key, ":: value").unwrap();
    let valid = document
        .add_property_block(&page_key, "alias:: Test Page")
        .unwrap();

    let content_id = document.create_block();
    document
        .get_block_mut(&content_id)
        .unwrap()
        .insert_text(0, "Content");
    document.add_root_block_to_page(&page_key, content_id);

    let property_blocks = document.get_property_blocks(&page_key);
    assert_eq!(property_blocks.len(), 3);
    assert_eq!(property_blocks[0].0, invalid);
    assert_eq!(property_blocks[1].0, empty_key);
    assert_eq!(property_blocks[2].0, valid);

    assert_eq!(property_blocks[0].1, "");
    assert_eq!(property_blocks[1].1, "");
    assert_eq!(property_blocks[2].1, "alias".to_string());
    assert_eq!(property_blocks[2].2, "Test Page".to_string());
}

#[test]
fn test_add_property_block_missing_page_has_no_side_effect() {
    let mut document = Document::new();
    let missing_page_key = PageKey::from_name("missing-page");
    let initial_block_count = document.blocks().count();

    let result = document.add_property_block(&missing_page_key, "alias:: Missing");

    assert_eq!(result, None);
    assert_eq!(document.blocks().count(), initial_block_count);
    assert!(document.get_page(&missing_page_key).is_none());
}
