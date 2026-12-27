//! Bringing the editor state along when a copy gets its former block ID back
//! (spec 95 §10.3). The text and the cursor stay where they are.

use super::executor::CommandExecutor;
use super::types::EditorMode;
use crate::core::document::BlockId;
use crate::core::navigation_history::HistoryEntry;
use crate::core::persistence::{ReturnedId, return_released_block_ids};
use crate::core::view_mode::ViewMode;
use crate::core::view_state::{PaneId, ViewState, ViewTarget, normalize_view_state_references};

impl CommandExecutor {
    /// Give the released IDs back and replace every reference to the temporary
    /// ones. The Undo history of the changed pages is cleared as on a reload.
    pub(crate) fn return_released_block_ids(&mut self) -> Vec<ReturnedId> {
        let Some(workspace_dir) = self.workspace_dir.clone() else {
            return Vec::new();
        };
        // While the IDs are missing, so that no reference moves to a copy.
        self.drop_references_to_removed_blocks();
        let returned =
            return_released_block_ids(&mut self.document, &workspace_dir, &self.persistence_config);
        for id in &returned {
            self.replace_block_references(id.copy, id.former);
            self.clear_history_for_page(&id.page_key);
        }
        if !returned.is_empty() {
            self.link_index
                .borrow_mut()
                .rebuild_from_document_with_schemes(&self.document, &self.link_schemes);
            self.wrap_cache.clear();
            self.page_stats_dirty = true;
        }
        returned
    }

    /// Forget what names a removed block: history entries, stored views,
    /// selections and the excerpts of both panes.
    fn drop_references_to_removed_blocks(&mut self) {
        self.drop_stored_references();
        // Closing an excerpt keeps it in the history.
        if self.check_excerpt_root_validity() {
            self.drop_stored_references();
        }
        self.close_inactive_excerpt_without_root();
        self.reconcile_panes_after_external_document_change();
    }

    fn drop_stored_references(&mut self) {
        let link_index = self.link_index.borrow();
        let document = &self.document;
        self.navigation_history
            .drop_removed_blocks(document, &link_index);
        self.view_state_store.inner.retain(|target, state| {
            normalize_view_state_references(state, target, document, &link_index);
            !target.is_excerpt_without_root(document)
        });
        if self.property_return_state.as_ref().is_some_and(|mode| {
            mode.cursor()
                .map(|cursor| cursor.block_id)
                .or_else(|| mode.selected_block())
                .is_some_and(|id| document.get_block(&id).is_none())
        }) {
            self.property_return_state = None;
        }
    }

    /// The inactive pane closes an excerpt like the active one does (spec 144
    /// §10.1): back in its history, else to the source page.
    fn close_inactive_excerpt_without_root(&mut self) {
        let inactive = match self.pane_state.active_pane() {
            PaneId::Primary => PaneId::Reference,
            PaneId::Reference => PaneId::Primary,
        };
        let Some(mut pane) = self.pane_state.pane(inactive).cloned() else {
            return;
        };
        {
            let link_index = self.link_index.borrow();
            pane.navigation_history
                .drop_removed_blocks(&self.document, &link_index);
        }
        if let ViewTarget::BlockExcerpt { source_page, .. } = &pane.target
            && pane.target.is_excerpt_without_root(&self.document)
        {
            let source = Some(source_page.clone())
                .filter(|key| self.document.get_page(key).is_some())
                .or_else(|| self.document.pages().next().map(|page| page.key.clone()));
            let current = HistoryEntry::new(pane.target.clone(), pane.state.clone());
            if let Some(previous) = pane.navigation_history.navigate_back(current) {
                pane.target = previous.target;
                pane.state = previous.state;
                let link_index = self.link_index.borrow();
                pane.navigation_history
                    .drop_removed_blocks(&self.document, &link_index);
            } else if let Some(source) = source {
                pane.target = ViewTarget::SinglePage(source);
                pane.state = ViewState::new(
                    EditorMode::Select {
                        selected_block: None,
                        multi_block_selection: None,
                        table_row_selection: None,
                    },
                    0,
                    None,
                );
            }
            self.set_status_warning(rust_i18n::t!("excerpt.alert.root_deleted").to_string());
        }
        self.pane_state.set_pane(inactive, pane);
    }

    fn replace_block_references(&mut self, old: BlockId, new: BlockId) {
        let swap = |id: &mut BlockId| {
            if *id == old {
                *id = new;
            }
        };
        self.editor_mode.replace_block_id(old, new);
        if let Some(mode) = &mut self.property_return_state {
            mode.replace_block_id(old, new);
        }
        if let ViewMode::BlockExcerpt { root_block_id, .. } = &mut self.view_mode {
            swap(root_block_id);
        }
        if let Some(state) = &mut self.page_link_autocomplete {
            swap(&mut state.block_id);
        }
        if let Some(state) = &mut self.tag_autocomplete {
            swap(&mut state.block_id);
        }
        if let Some(state) = &mut self.property_autocomplete {
            swap(&mut state.block_id);
        }
        if let Some(state) = &mut self.content_block_key_autocomplete {
            swap(&mut state.block_id);
        }
        for (id, _) in [
            &mut self.page_link_autocomplete_disabled,
            &mut self.page_link_autocomplete_allowed,
            &mut self.tag_autocomplete_disabled,
            &mut self.tag_autocomplete_allowed,
        ]
        .into_iter()
        .flatten()
        {
            swap(id);
        }
        for (id, _, _) in [
            &mut self.property_autocomplete_disabled,
            &mut self.property_autocomplete_allowed,
        ]
        .into_iter()
        .flatten()
        {
            swap(id);
        }
        self.pane_state.replace_block_id(old, new);
        self.view_state_store.replace_block_id(old, new);
        self.navigation_history.replace_block_id(old, new);
    }
}
