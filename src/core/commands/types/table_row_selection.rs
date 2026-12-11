use std::ops::RangeInclusive;

use crate::core::document::{BlockId, PageKey};

/// Active table-row target state (Select mode only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRowSelection {
    /// Byte offset of the active table segment start in the selected block text.
    ///
    /// `usize::MAX` is reserved for virtual query result rows, which are rendered
    /// from a query block without becoming stored markdown table text.
    pub table_start_offset: usize,
    /// Anchor body-row index in the active table segment.
    pub anchor_row_index: usize,
    /// Current head body-row index in the active table segment.
    pub head_row_index: usize,
    /// Stable source backing the active virtual query result row, when this
    /// selection targets a rendered query result rather than stored table text.
    pub source_page_key: Option<PageKey>,
    /// Stable source block backing the active virtual query result row, when the
    /// row came from a block query. Page-query rows keep this as `None`.
    pub source_block_id: Option<BlockId>,
}

impl TableRowSelection {
    pub const QUERY_RESULT_TABLE_START_OFFSET: usize = usize::MAX;

    pub fn active_row_index(&self) -> usize {
        self.head_row_index
    }

    pub fn is_query_result_row(&self) -> bool {
        self.table_start_offset == Self::QUERY_RESULT_TABLE_START_OFFSET
    }

    pub fn query_result_row(row_index: usize, source_page_key: PageKey) -> Self {
        Self::query_result_row_for_source(row_index, source_page_key, None)
    }

    pub fn query_result_row_for_source(
        row_index: usize,
        source_page_key: PageKey,
        source_block_id: Option<BlockId>,
    ) -> Self {
        Self {
            table_start_offset: Self::QUERY_RESULT_TABLE_START_OFFSET,
            anchor_row_index: row_index,
            head_row_index: row_index,
            source_page_key: Some(source_page_key),
            source_block_id,
        }
    }

    pub fn matches_query_result_source(
        &self,
        source_page_key: &PageKey,
        source_block_id: Option<BlockId>,
    ) -> bool {
        match self.source_block_id {
            Some(selected_block_id) => source_block_id == Some(selected_block_id),
            None => self.source_page_key.as_ref() == Some(source_page_key),
        }
    }

    pub fn selected_row_range(&self) -> RangeInclusive<usize> {
        self.anchor_row_index.min(self.head_row_index)
            ..=self.anchor_row_index.max(self.head_row_index)
    }
}
