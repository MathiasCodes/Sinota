use crate::core::document::{BlockId, Document, PageKey};
use crate::core::index::LinkIndex;
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecursiveLinkedPageNode {
    pub page_key: PageKey,
    pub display_name: String,
    pub children: Vec<RecursiveLinkedPageNode>,
}

pub fn build_recursive_linked_page_tree(
    document: &Document,
    link_index: &LinkIndex,
    root_page_key: &PageKey,
) -> Vec<RecursiveLinkedPageNode> {
    let Some(root_page) = document.get_page(root_page_key) else {
        return Vec::new();
    };

    let mut visited = HashSet::from([root_page_key.clone()]);
    build_children_for_page(
        document,
        link_index,
        root_page.root_blocks.as_slice(),
        root_page_key,
        &mut visited,
    )
}

fn build_children_for_page(
    document: &Document,
    link_index: &LinkIndex,
    root_blocks: &[BlockId],
    root_page_key: &PageKey,
    visited: &mut HashSet<PageKey>,
) -> Vec<RecursiveLinkedPageNode> {
    let mut children = Vec::new();

    for child_page_key in outgoing_link_targets_for_page(document, link_index, root_blocks) {
        if child_page_key == *root_page_key || !visited.insert(child_page_key.clone()) {
            continue;
        }

        let Some(page) = document.get_page(&child_page_key) else {
            continue;
        };

        if page.key.is_journal() {
            continue;
        }

        let descendants = build_children_for_page(
            document,
            link_index,
            page.root_blocks.as_slice(),
            root_page_key,
            visited,
        );

        children.push(RecursiveLinkedPageNode {
            page_key: page.key.clone(),
            display_name: page.display_name.clone(),
            children: descendants,
        });
    }

    children
}

fn outgoing_link_targets_for_page(
    document: &Document,
    link_index: &LinkIndex,
    root_blocks: &[BlockId],
) -> Vec<PageKey> {
    let mut ordered_targets = Vec::new();
    let mut seen_in_page = HashSet::new();

    for root_id in root_blocks {
        collect_outgoing_link_targets_for_block(
            document,
            link_index,
            *root_id,
            &mut seen_in_page,
            &mut ordered_targets,
        );
    }

    ordered_targets
}

fn collect_outgoing_link_targets_for_block(
    document: &Document,
    link_index: &LinkIndex,
    block_id: BlockId,
    seen_in_page: &mut HashSet<PageKey>,
    ordered_targets: &mut Vec<PageKey>,
) {
    if let Some(links) = link_index.get_block_links(&block_id) {
        for page_key in &links.pages {
            let Some(page) = document.get_page(page_key) else {
                continue;
            };

            if page.key.is_journal() {
                continue;
            }

            if seen_in_page.insert(page.key.clone()) {
                ordered_targets.push(page.key.clone());
            }
        }
    }

    let Some(block) = document.get_block(&block_id) else {
        return;
    };

    for child_id in &block.children {
        collect_outgoing_link_targets_for_block(
            document,
            link_index,
            *child_id,
            seen_in_page,
            ordered_targets,
        );
    }
}
