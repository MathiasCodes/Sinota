//! Giving a copy its former block ID back while Sinota runs (spec 95 §10.3).

use std::time::Instant;

use crate::core::commands::CommandExecutor;

use super::state::AppRuntimeState;

/// Give the IDs of removed or reloaded pages back to their copies and bring
/// the runtime state along. Returns whether a block changed.
pub(crate) fn return_released_block_ids(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) -> bool {
    if !executor.document.has_released_ids() {
        return false;
    }
    // Excerpts may have been closed, even if no copy takes an ID.
    let returned = executor.return_released_block_ids();

    for id in &returned {
        // A running save writes the page as it was, without the `id::` line.
        if runtime_state.pending_local_saves.contains_key(&id.page_key) {
            executor.document.mark_page_dirty(&id.page_key);
        }
        runtime_state.replace_block_id(id.copy, id.former);
        runtime_state.stream_cache.invalidate_page(&id.page_key);
    }
    if executor.document.dirty_page_count() > 0 {
        runtime_state
            .last_change_time
            .get_or_insert_with(Instant::now);
    }
    runtime_state.invalidate_pane_viewports_after_document_mutation();
    runtime_state.refresh_pane_searches_after_document_mutation(executor);
    runtime_state.wrap_cache.clear();
    runtime_state.format_cache.clear();
    true
}
