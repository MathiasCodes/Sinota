use super::super::*;

#[test]
fn test_collapsed_property_round_trip_true() {
    let markdown = "- Parent\n  collapsed:: true\n  - Child\n";
    let page_file = persistence::PageFile::from_markdown(markdown, "page", "Page");

    let (page, blocks, _report) = page_file.to_page_and_blocks();
    let parent_id = page.root_blocks[0];
    let parent = blocks.get(&parent_id).expect("parent block");

    assert!(parent.collapsed);

    let output = page_file.to_markdown();
    assert!(output.contains("collapsed:: true"));
}

#[test]
fn test_collapsed_property_false_omitted_on_save() {
    let markdown = "- Parent\n  collapsed:: false\n  - Child\n";
    let page_file = persistence::PageFile::from_markdown(markdown, "page", "Page");

    let (page, blocks, _report) = page_file.to_page_and_blocks();
    let parent_id = page.root_blocks[0];
    let parent = blocks.get(&parent_id).expect("parent block");

    assert!(!parent.collapsed);

    let output = page_file.to_markdown();
    assert!(!output.contains("collapsed::"));
}
