use crate::core::backlinks::group_backlinks_by_page;
use crate::core::config::BacklinksSortOrder;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::index::LinkIndex;

use super::ViewMode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NamespaceTagRow {
    NamespacePage {
        page_key: PageKey,
        display_name: String,
    },
    TagSource {
        source_page_key: PageKey,
        source_block_id: BlockId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SelectedNamespaceTagRowIdentity {
    NamespacePage(PageKey),
    TagSource {
        source_page_key: PageKey,
        source_block_id: BlockId,
    },
}

impl SelectedNamespaceTagRowIdentity {
    pub(crate) fn namespace_page_key(&self) -> Option<&PageKey> {
        match self {
            Self::NamespacePage(page_key) => Some(page_key),
            Self::TagSource { .. } => None,
        }
    }

    pub(crate) fn tag_source(&self) -> Option<(&PageKey, BlockId)> {
        match self {
            Self::TagSource {
                source_page_key,
                source_block_id,
            } => Some((source_page_key, *source_block_id)),
            Self::NamespacePage(_) => None,
        }
    }
}

pub fn collect_namespace_rows(
    document: &Document,
    link_index: &LinkIndex,
    namespace_key: &PageKey,
) -> Vec<NamespaceTagRow> {
    link_index
        .pages_in_namespace(namespace_key)
        .into_iter()
        .filter_map(|page_key| {
            document
                .get_page(&page_key)
                .map(|page| NamespaceTagRow::NamespacePage {
                    page_key,
                    display_name: page.display_name.clone(),
                })
        })
        .collect()
}

pub fn collect_tag_rows(
    document: &Document,
    link_index: &LinkIndex,
    tag_key: &str,
    sort_order: BacklinksSortOrder,
) -> Vec<NamespaceTagRow> {
    let block_ids = link_index.blocks_by_tag(tag_key);
    group_backlinks_by_page(document, sort_order, &block_ids)
        .into_iter()
        .flat_map(|(source_page_key, block_ids)| {
            block_ids
                .into_iter()
                .map(move |source_block_id| NamespaceTagRow::TagSource {
                    source_page_key: source_page_key.clone(),
                    source_block_id,
                })
        })
        .collect()
}

pub fn collect_namespace_tag_rows(
    view_mode: &ViewMode,
    document: &Document,
    link_index: &LinkIndex,
    sort_order: BacklinksSortOrder,
) -> Vec<NamespaceTagRow> {
    match view_mode {
        ViewMode::NamespaceTarget { namespace_key } => {
            collect_namespace_rows(document, link_index, namespace_key)
        }
        ViewMode::TagTarget { tag_key } => {
            collect_tag_rows(document, link_index, tag_key, sort_order)
        }
        _ => Vec::new(),
    }
}

pub fn remap_namespace_tag_row_position(
    row_count: usize,
    preferred_position: Option<usize>,
) -> Option<usize> {
    if row_count == 0 {
        None
    } else {
        Some(preferred_position.unwrap_or(0).min(row_count - 1))
    }
}

impl ViewMode {
    pub(crate) fn selected_namespace_tag_row_identity(
        &self,
        position: Option<usize>,
        document: &Document,
        link_index: &LinkIndex,
        sort_order: BacklinksSortOrder,
    ) -> Option<SelectedNamespaceTagRowIdentity> {
        let position = position?;
        let row = collect_namespace_tag_rows(self, document, link_index, sort_order)
            .into_iter()
            .nth(position)?;

        match row {
            NamespaceTagRow::NamespacePage { page_key, .. } => {
                Some(SelectedNamespaceTagRowIdentity::NamespacePage(page_key))
            }
            NamespaceTagRow::TagSource {
                source_page_key,
                source_block_id,
            } if document
                .find_page_of_block(&source_block_id)
                .is_some_and(|page| page.key == source_page_key) =>
            {
                Some(SelectedNamespaceTagRowIdentity::TagSource {
                    source_page_key,
                    source_block_id,
                })
            }
            NamespaceTagRow::TagSource { .. } => None,
        }
    }
}
