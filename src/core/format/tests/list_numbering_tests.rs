//! Recognition of numbering lines (`spec/194-numbered-lists.md` §2).

use super::*;
use crate::core::document::ListOwner;

#[test]
fn key_and_value_are_case_insensitive() {
    for line in [
        "list:: numbered",
        "List:: Numbered",
        "LIST:: NUMBERED",
        "  list::   numbered  ",
    ] {
        assert_eq!(list_property_line(line), Some(true), "{line:?}");
    }
    assert_eq!(list_property_line("list:: other"), Some(false));
    assert_eq!(list_property_line("list::"), Some(false));
    for line in [
        "list::numbered",
        "lists:: numbered",
        "my list:: numbered",
        "numbered",
    ] {
        assert_eq!(list_property_line(line), None, "{line:?}");
    }
}

#[test]
fn the_last_list_line_decides() {
    assert_eq!(effective_numbering_line("Title\nlist:: numbered"), Some(1));
    assert_eq!(
        effective_numbering_line("Title\nlist:: other\nnote\nlist:: numbered\ntail"),
        Some(3)
    );
    assert_eq!(
        effective_numbering_line("Title\nlist:: numbered\nlist:: other"),
        None
    );
}

#[test]
fn first_line_and_fenced_lines_do_not_count() {
    assert_eq!(effective_numbering_line("list:: numbered"), None);
    assert_eq!(
        effective_numbering_line("Title\n```\nlist:: numbered\n```"),
        None
    );
    assert_eq!(effective_numbering_line("```\nlist:: numbered\n```"), None);
    assert_eq!(
        effective_numbering_line("Title\n```\nlist:: numbered"),
        None
    );
    assert_eq!(
        effective_numbering_line("Title\n```\n```\nlist:: numbered"),
        Some(3)
    );
}

#[test]
fn the_last_frontmatter_list_line_numbers_the_root_blocks() {
    let mut doc = Document::new();
    let page = PageKey::from_name("Page");
    doc.get_or_create_page("Page".to_string());
    let content = doc.create_block_with_text("Item");
    doc.add_root_block_to_page(&page, content);
    let owner = ListOwner::Page(page.clone());

    assert_eq!(doc.numbered_list_items(&owner), None);
    let numbering = doc.add_property_block(&page, "List:: Numbered").unwrap();
    assert_eq!(doc.page_numbering_block(&page), Some(numbering));
    assert_eq!(doc.numbered_list_items(&owner), Some(&[content][..]));
    assert_eq!(doc.list_owner_of(&content), Some(owner.clone()));
    assert_eq!(doc.list_owner_of(&numbering), None);

    doc.add_property_block(&page, "list:: other").unwrap();
    assert_eq!(doc.page_numbering_block(&page), None);
    assert_eq!(doc.numbered_list_items(&owner), None);
}

#[test]
fn numbers_are_right_aligned_and_padded_to_the_collapsed_marker() {
    assert_eq!(number_prefix(9, 11, false, "▶ "), " 9. ");
    assert_eq!(number_prefix(10, 11, true, "▶ "), "10▶ ");
    assert_eq!(number_prefix(1, 1, false, ">>> "), "1.   ");
    assert_eq!(number_prefix(1, 1, true, ">"), "1> ");
}
