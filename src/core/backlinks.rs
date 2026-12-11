use crate::core::config::BacklinksSortOrder;
use crate::core::document::{BlockId, Document, PageKey};
use std::collections::HashMap;

/// Whether `block_id` is one of `backlink_ids` or a descendant of one,
/// including descendants hidden by a collapsed backlink block.
pub fn is_in_backlink_subtree(
    document: &Document,
    backlink_ids: &[BlockId],
    block_id: BlockId,
) -> bool {
    if backlink_ids.is_empty() {
        return false;
    }
    let mut current = Some(block_id);
    while let Some(id) = current {
        if backlink_ids.contains(&id) {
            return true;
        }
        current = document.get_block(&id).and_then(|block| block.parent);
    }
    false
}

/// Group backlinks by source page and sort according to config.
/// Returns a Vec of (PageKey, Vec<BlockId>) tuples sorted by page display name or recency.
pub fn group_backlinks_by_page(
    document: &Document,
    sort_order: BacklinksSortOrder,
    block_ids: &[BlockId],
) -> Vec<(PageKey, Vec<BlockId>)> {
    // Group blocks by their source page
    let mut groups: HashMap<PageKey, Vec<BlockId>> = HashMap::new();

    for block_id in block_ids {
        if let Some(page) = document.find_page_of_block(block_id) {
            groups.entry(page.key.clone()).or_default().push(*block_id);
        }
    }

    // Convert to Vec and sort according to configuration
    let mut sorted_groups: Vec<(PageKey, Vec<BlockId>)> = groups.into_iter().collect();

    // Sort blocks within each source page to match document order.
    for (page_key, blocks) in &mut sorted_groups {
        let order = page_block_order(document, page_key);
        blocks.sort_by_key(|id| order.get(id).copied().unwrap_or(usize::MAX));
    }

    match sort_order {
        BacklinksSortOrder::Alphabetical => {
            // Sort alphabetically by page display name
            sorted_groups.sort_by(|(key_a, _), (key_b, _)| {
                let name_a = document
                    .get_page(key_a)
                    .map(|p| p.display_name.as_str())
                    .unwrap_or(key_a.as_str());
                let name_b = document
                    .get_page(key_b)
                    .map(|p| p.display_name.as_str())
                    .unwrap_or(key_b.as_str());
                name_a.cmp(name_b)
            });
        }
        BacklinksSortOrder::MostRecent => {
            // Sort by most recent first (journal pages by date, others alphabetically)
            sorted_groups.sort_by(|(key_a, _), (key_b, _)| {
                let date_a = crate::core::journal::parse_journal_link_target(key_a.as_str());
                let date_b = crate::core::journal::parse_journal_link_target(key_b.as_str());

                match (date_a, date_b) {
                    (Some(a), Some(b)) => b.cmp(&a), // Most recent first (reverse order)
                    (Some(_), None) => std::cmp::Ordering::Less, // Journal pages before regular pages
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => {
                        let name_a = document
                            .get_page(key_a)
                            .map(|p| p.display_name.as_str())
                            .unwrap_or(key_a.as_str());
                        let name_b = document
                            .get_page(key_b)
                            .map(|p| p.display_name.as_str())
                            .unwrap_or(key_b.as_str());
                        name_a.cmp(name_b)
                    }
                }
            });
        }
    }

    sorted_groups
}

fn page_block_order(document: &Document, page_key: &PageKey) -> HashMap<BlockId, usize> {
    let mut order = HashMap::new();
    let mut seen = std::collections::HashSet::new();

    let Some(page) = document.get_page(page_key) else {
        return order;
    };

    let mut index = 0usize;
    for &root_id in &page.root_blocks {
        collect_block_order(document, root_id, &mut index, &mut order, &mut seen);
    }

    order
}

fn collect_block_order(
    document: &Document,
    block_id: BlockId,
    index: &mut usize,
    order: &mut HashMap<BlockId, usize>,
    seen: &mut std::collections::HashSet<BlockId>,
) {
    if !seen.insert(block_id) {
        return;
    }
    order.insert(block_id, *index);
    *index += 1;

    if let Some(block) = document.get_block(&block_id) {
        for &child_id in &block.children {
            collect_block_order(document, child_id, index, order, seen);
        }
    }
}
