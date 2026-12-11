use crate::core::document::{Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::move_to_workspace::{RecursiveLinkedPageNode, build_recursive_linked_page_tree};

#[test]
fn recursive_linked_page_tree_discovers_links_depth_first() {
    let mut document = Document::new();
    let root_key = add_page(&mut document, "Root", &["[[Alpha]]", "[[Beta]]"]);
    let _alpha_key = add_page(&mut document, "Alpha", &["[[Gamma]]"]);
    let _beta_key = add_page(&mut document, "Beta", &[]);
    let _gamma_key = add_page(&mut document, "Gamma", &[]);

    let tree = build_tree(&document, &root_key);

    assert_eq!(
        tree,
        vec![
            node("Alpha", vec![node("Gamma", vec![])]),
            node("Beta", vec![]),
        ]
    );
}

#[test]
fn recursive_linked_page_tree_skips_virtual_and_journal_targets() {
    let mut document = Document::new();
    let root_key = add_page(
        &mut document,
        "Root",
        &["[[Alpha]] [[Missing Target]] [[2026-04-09]]"],
    );
    let _alpha_key = add_page(&mut document, "Alpha", &[]);
    document.get_or_create_page_with_key(PageKey::from_name("2026_04_09"), "2026-04-09".into());

    let tree = build_tree(&document, &root_key);

    assert_eq!(tree, vec![node("Alpha", vec![])]);
}

#[test]
fn recursive_linked_page_tree_suppresses_cycles_and_duplicates() {
    let mut document = Document::new();
    let root_key = add_page(&mut document, "Root", &["[[Alpha]] [[Beta]]"]);
    let _alpha_key = add_page(&mut document, "Alpha", &["[[Root]] [[Gamma]]"]);
    let _beta_key = add_page(&mut document, "Beta", &["[[Gamma]]"]);
    let _gamma_key = add_page(&mut document, "Gamma", &["[[Alpha]]"]);

    let tree = build_tree(&document, &root_key);

    assert_eq!(
        tree,
        vec![
            node("Alpha", vec![node("Gamma", vec![])]),
            node("Beta", vec![]),
        ]
    );
}

#[test]
fn recursive_linked_page_tree_keeps_first_discovery_parent_attachment() {
    let mut document = Document::new();
    let root_key = add_page(&mut document, "Root", &["[[Alpha]]", "[[Beta]]"]);
    let _alpha_key = add_page(&mut document, "Alpha", &["[[Shared]]"]);
    let _beta_key = add_page(&mut document, "Beta", &["[[Shared]]"]);
    let _shared_key = add_page(&mut document, "Shared", &[]);

    let tree = build_tree(&document, &root_key);

    assert_eq!(
        tree,
        vec![
            node("Alpha", vec![node("Shared", vec![])]),
            node("Beta", vec![]),
        ]
    );
}

#[test]
fn recursive_linked_page_tree_uses_block_preorder_for_root_page_discovery_order() {
    let mut document = Document::new();
    let root_key = PageKey::from_name("Root");
    document.get_or_create_page("Root".to_string());

    let parent = document.create_block_with_text("[[Alpha]]");
    let child = document.create_block_with_text("[[Shared]]");
    document
        .get_block_mut(&parent)
        .expect("parent block")
        .children
        .push(child);
    document.get_block_mut(&child).expect("child block").parent = Some(parent);
    document.add_root_block_to_page(&root_key, parent);

    let later_root = document.create_block_with_text("[[Beta]] [[Shared]]");
    document.add_root_block_to_page(&root_key, later_root);

    let _alpha_key = add_page(&mut document, "Alpha", &[]);
    let _beta_key = add_page(&mut document, "Beta", &[]);
    let _shared_key = add_page(&mut document, "Shared", &[]);

    let tree = build_tree(&document, &root_key);

    assert_eq!(
        tree,
        vec![
            node("Alpha", vec![]),
            node("Shared", vec![]),
            node("Beta", vec![]),
        ]
    );
}

fn build_tree(document: &Document, root_key: &PageKey) -> Vec<RecursiveLinkedPageNode> {
    let mut index = LinkIndex::new();
    index.rebuild_from_document(document);
    build_recursive_linked_page_tree(document, &index, root_key)
}

fn add_page(document: &mut Document, name: &str, root_texts: &[&str]) -> PageKey {
    let key = PageKey::from_name(name);
    document.get_or_create_page(name.to_string());
    for text in root_texts {
        let block_id = document.create_block_with_text(text);
        document.add_root_block_to_page(&key, block_id);
    }
    key
}

fn node(name: &str, children: Vec<RecursiveLinkedPageNode>) -> RecursiveLinkedPageNode {
    RecursiveLinkedPageNode {
        page_key: PageKey::from_name(name),
        display_name: name.to_string(),
        children,
    }
}
