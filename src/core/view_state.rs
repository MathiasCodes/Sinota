// View state storage for per-view in-memory restore
//
// Responsibilities:
// - Define ViewTarget and ViewState
// - Provide helper conversion/apply methods for restoring state into CommandExecutor
//
// Primary spec: spec/20-editor-interaction.md (View Target State)

use std::collections::HashMap;

use crate::core::commands::types::EditorMode;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::view_mode::{DateRange, SinglePageCursorContext, StreamCursorContext};
use chrono::NaiveDate;

/// Target that can store a ViewState
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ViewTarget {
    SinglePage(PageKey),
    JournalStream,
    TasksOverview,
    NamespaceTarget(PageKey),
    TagTarget(String),
    PropertyKeyTarget(String),
    PropertyValueTarget {
        property_key: String,
        property_value: String,
    },
    /// Block excerpt view — transient, never persisted to disk.
    BlockExcerpt {
        source_page: PageKey,
        root_block_id: BlockId,
    },
}

impl ViewTarget {
    /// Give a target which shows the page `old_key`, or a block excerpt of it,
    /// the new key of the renamed page.
    pub(crate) fn remap_page(&mut self, old_key: &PageKey, new_key: &PageKey) {
        match self {
            ViewTarget::SinglePage(page_key)
            | ViewTarget::BlockExcerpt {
                source_page: page_key,
                ..
            } if page_key == old_key => *page_key = new_key.clone(),
            _ => {}
        }
    }

    /// Whether this is a block excerpt whose root block has been removed.
    pub(crate) fn is_excerpt_without_root(&self, document: &Document) -> bool {
        matches!(
            self,
            ViewTarget::BlockExcerpt { root_block_id, .. }
                if document.get_block(root_block_id).is_none()
        )
    }

    /// Let a block excerpt follow its root block whose ID changed.
    pub(crate) fn replace_block_id(&mut self, old: BlockId, new: BlockId) {
        if let ViewTarget::BlockExcerpt { root_block_id, .. } = self
            && *root_block_id == old
        {
            *root_block_id = new;
        }
    }
}

/// Stable runtime identity of one of Sinota's at-most-two pane slots.
///
/// The identity names the slot, not its active/reference role. Focus switching
/// in a later task changes the active slot without moving pane-local state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PaneId {
    Primary,
    Reference,
}

/// Runtime-only state for one pane's current target.
#[derive(Debug, Clone, PartialEq)]
pub struct PaneViewState {
    pub target: ViewTarget,
    pub state: ViewState,
    pub navigation_history: crate::core::navigation_history::NavigationHistory,
}

impl PaneViewState {
    pub fn new(target: ViewTarget, state: ViewState) -> Self {
        Self {
            target,
            state,
            navigation_history: crate::core::navigation_history::NavigationHistory::new(50),
        }
    }
}

/// Runtime-owned pane state.
///
/// Existing single-pane behavior is represented by a primary pane with no
/// reference pane. The inactive pane is normalized to unselected Select mode so
/// it cannot retain a cursor, selection, or input state.
#[derive(Debug, Clone, PartialEq)]
pub struct PaneState {
    active_pane: PaneId,
    primary: PaneViewState,
    reference: Option<PaneViewState>,
}

impl PaneState {
    pub fn new(primary: PaneViewState) -> Self {
        Self {
            active_pane: PaneId::Primary,
            primary,
            reference: None,
        }
    }

    pub fn with_reference(
        primary: PaneViewState,
        reference: PaneViewState,
        active_pane: PaneId,
    ) -> Self {
        let mut panes = Self {
            active_pane,
            primary,
            reference: Some(reference),
        };
        panes.normalize_inactive_pane();
        panes
    }

    pub fn active_pane(&self) -> PaneId {
        self.active_pane
    }

    pub fn primary(&self) -> &PaneViewState {
        &self.primary
    }

    pub fn reference(&self) -> Option<&PaneViewState> {
        self.reference.as_ref()
    }

    pub fn pane(&self, pane_id: PaneId) -> Option<&PaneViewState> {
        match pane_id {
            PaneId::Primary => Some(&self.primary),
            PaneId::Reference => self.reference(),
        }
    }

    pub fn set_pane(&mut self, pane_id: PaneId, pane: PaneViewState) -> bool {
        match pane_id {
            PaneId::Primary => self.primary = pane,
            PaneId::Reference if self.reference.is_some() => self.reference = Some(pane),
            PaneId::Reference => return false,
        }
        self.normalize_inactive_pane();
        true
    }

    pub fn set_reference(&mut self, reference: PaneViewState) {
        self.reference = Some(reference);
        self.normalize_inactive_pane();
    }

    pub fn clear_reference(&mut self) {
        self.reference = None;
        self.active_pane = PaneId::Primary;
    }

    pub fn set_active_pane(&mut self, pane_id: PaneId) -> bool {
        if pane_id == PaneId::Reference && self.reference.is_none() {
            return false;
        }

        self.active_pane = pane_id;
        self.normalize_inactive_pane();
        true
    }

    /// Clear pane-local input references to blocks removed by an in-application
    /// structural mutation. Restored blocks are not implicitly reselected: a
    /// cleared reference stays cleared, which makes delete/undo deterministic.
    pub fn normalize_document_references(
        &mut self,
        document: &Document,
        link_index: &LinkIndex,
    ) -> bool {
        let mut changed = normalize_view_state_references(
            &mut self.primary.state,
            &self.primary.target,
            document,
            link_index,
        );
        changed |= self
            .primary
            .navigation_history
            .normalize_document_references(document, link_index);
        if let Some(reference) = &mut self.reference {
            changed |= normalize_view_state_references(
                &mut reference.state,
                &reference.target,
                document,
                link_index,
            );
            changed |= reference
                .navigation_history
                .normalize_document_references(document, link_index);
        }
        changed
    }

    /// Replace a block ID in both panes and their local histories.
    pub(crate) fn replace_block_id(&mut self, old: BlockId, new: BlockId) {
        for pane in std::iter::once(&mut self.primary).chain(&mut self.reference) {
            pane.target.replace_block_id(old, new);
            pane.state.replace_block_id(old, new);
            pane.navigation_history.replace_block_id(old, new);
        }
    }

    /// Keep both runtime pane slots and their local histories aligned with a
    /// page rename. Pane identity is deliberately independent of active role.
    pub fn remap_single_page_target(&mut self, old_key: &PageKey, new_key: &PageKey) {
        remap_pane_target(&mut self.primary, old_key, new_key);
        if let Some(reference) = &mut self.reference {
            remap_pane_target(reference, old_key, new_key);
        }
    }

    /// Replace panes that directly displayed a deleted page with the caller's
    /// valid fallback and remove deleted-page history entries in both slots.
    pub fn remove_single_page_target(&mut self, page_key: &PageKey, fallback: &ViewTarget) {
        remove_pane_target(&mut self.primary, page_key, fallback);
        if let Some(reference) = &mut self.reference {
            remove_pane_target(reference, page_key, fallback);
        }
        self.normalize_inactive_pane();
    }

    /// Drop stale block references after reload/external replacement without
    /// changing otherwise valid pane-local target or scroll state.
    pub fn reconcile_after_external_document_change(
        &mut self,
        document: &Document,
        link_index: &LinkIndex,
    ) -> bool {
        self.normalize_document_references(document, link_index)
    }

    fn normalize_inactive_pane(&mut self) {
        match self.active_pane {
            PaneId::Primary => {
                if let Some(reference) = &mut self.reference {
                    reference.state.clear_active_input_for_inactive_pane();
                }
            }
            PaneId::Reference => self.primary.state.clear_active_input_for_inactive_pane(),
        }
    }
}

fn remap_pane_target(pane: &mut PaneViewState, old_key: &PageKey, new_key: &PageKey) {
    pane.target.remap_page(old_key, new_key);
    pane.navigation_history
        .remap_single_page_target(old_key, new_key);
}

fn remove_pane_target(pane: &mut PaneViewState, page_key: &PageKey, fallback: &ViewTarget) {
    if pane.target == ViewTarget::SinglePage(page_key.clone()) {
        pane.target = fallback.clone();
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
    pane.navigation_history.remove_single_page_target(page_key);
}

pub(crate) fn normalize_view_state_references(
    state: &mut ViewState,
    target: &ViewTarget,
    document: &Document,
    link_index: &LinkIndex,
) -> bool {
    let valid = |block_id: BlockId| document.get_block(&block_id).is_some();
    let replacement = match &state.editor_mode {
        EditorMode::Edit { cursor, .. } if !valid(cursor.block_id) => Some(EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        }),
        EditorMode::Select {
            selected_block,
            multi_block_selection,
            ..
        } if selected_block.is_some_and(|block_id| !valid(block_id))
            || multi_block_selection.as_ref().is_some_and(|selection| {
                !valid(selection.anchor_block_id)
                    || selection
                        .selected_block_ids
                        .iter()
                        .any(|block_id| !valid(*block_id))
            }) =>
        {
            Some(EditorMode::Select {
                selected_block: None,
                multi_block_selection: None,
                table_row_selection: None,
            })
        }
        EditorMode::Visual { anchor, head } if !valid(anchor.block_id) || !valid(head.block_id) => {
            Some(EditorMode::Select {
                selected_block: None,
                multi_block_selection: None,
                table_row_selection: None,
            })
        }
        _ => None,
    };

    let mut changed = false;
    if let Some(replacement) = replacement {
        state.editor_mode = replacement;
        state.preferred_visual_x = None;
        changed = true;
    }
    // A selected query result row whose source block is gone keeps its
    // position. Without a source it can only be matched by row index.
    if let EditorMode::Select {
        table_row_selection: Some(selection),
        ..
    } = &mut state.editor_mode
        && selection
            .source_block_id
            .is_some_and(|block_id| !valid(block_id))
    {
        selection.source_page_key = None;
        selection.source_block_id = None;
        changed = true;
    }
    if state.single_page_cursor_context == SinglePageCursorContext::Backlinks {
        let focused_block = state
            .editor_mode
            .selected_block()
            .or_else(|| state.editor_mode.cursor().map(|cursor| cursor.block_id));
        let valid_backlink = match (target, focused_block) {
            (ViewTarget::SinglePage(page_key), Some(block_id)) => {
                crate::core::backlinks::is_in_backlink_subtree(
                    document,
                    &link_index.get_page_backlinks(page_key),
                    block_id,
                )
            }
            _ => false,
        };
        if !valid_backlink {
            state.editor_mode = EditorMode::Select {
                selected_block: None,
                multi_block_selection: None,
                table_row_selection: None,
            };
            state.preferred_visual_x = None;
            state.single_page_cursor_context = SinglePageCursorContext::MainContent;
            changed = true;
        }
    }
    if let (ViewTarget::JournalStream, Some(journal)) =
        (target, state.journal_stream_state.as_mut())
        && let StreamCursorContext::Backlinks { host_page_key } = &journal.stream_cursor_context
    {
        let in_select = matches!(state.editor_mode, EditorMode::Select { .. });
        let valid_backlink = in_select
            && state.editor_mode.selected_block().is_some_and(|block_id| {
                crate::core::backlinks::is_in_backlink_subtree(
                    document,
                    &link_index.get_page_backlinks(host_page_key),
                    block_id,
                )
            });
        if !valid_backlink {
            let edit_block = state.editor_mode.cursor().map(|cursor| cursor.block_id);
            let keep_edit = edit_block.is_some_and(|block_id| {
                document
                    .find_page_of_block(&block_id)
                    .is_some_and(|page| page.key.is_journal())
            });
            if !keep_edit {
                state.editor_mode = EditorMode::Select {
                    selected_block: None,
                    multi_block_selection: None,
                    table_row_selection: None,
                };
                state.preferred_visual_x = None;
            }
            journal.stream_cursor_context = StreamCursorContext::MainContent;
            changed = true;
        }
    }
    let namespace_tag_row_count = match target {
        ViewTarget::NamespaceTarget(namespace_key) => {
            crate::core::view_mode::collect_namespace_rows(document, link_index, namespace_key)
                .len()
        }
        ViewTarget::TagTarget(tag_key) => crate::core::view_mode::collect_tag_rows(
            document,
            link_index,
            tag_key,
            crate::core::config::BacklinksSortOrder::Alphabetical,
        )
        .len(),
        _ => 0,
    };
    let remapped_namespace_tag_position = crate::core::view_mode::remap_namespace_tag_row_position(
        namespace_tag_row_count,
        state.namespace_tag_row_position,
    );
    if state.namespace_tag_row_position != remapped_namespace_tag_position {
        state.namespace_tag_row_position = remapped_namespace_tag_position;
        changed = true;
    }
    if state
        .source_reveal_block
        .is_some_and(|block_id| !valid(block_id))
    {
        state.source_reveal_block = None;
        changed = true;
    }
    changed
}

/// In-memory view state for a view target
#[derive(Debug, Clone, PartialEq)]
pub struct ViewState {
    pub editor_mode: EditorMode,
    /// Scroll top (UI-level, stored here for future UI restore)
    pub scroll_top: usize,
    /// Preferred visual X position for vertical movement (Edit mode only)
    pub preferred_visual_x: Option<usize>,
    /// Runtime-only occurrence identity for SinglePage content and backlinks.
    pub single_page_cursor_context: SinglePageCursorContext,
    /// Selectable task position for TasksOverview restore, counting only task rows.
    pub tasks_overview_task_position: Option<usize>,
    /// Selectable row position for property browse restore, counting only
    /// interactive value-group/page rows.
    pub property_browse_row_position: Option<usize>,
    /// Selectable row position for namespace and tag target restore.
    pub namespace_tag_row_position: Option<usize>,
    /// Stored JournalStream context for exact stream restoration.
    pub journal_stream_state: Option<JournalStreamViewState>,
    /// Source block to reveal in a read-only pane, independent from input state.
    pub source_reveal_block: Option<BlockId>,
}

/// Additional state required to restore JournalStream exactly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalStreamViewState {
    pub anchor_date: NaiveDate,
    pub loaded_range: DateRange,
    /// Runtime-only visual disambiguation for blocks also rendered in backlinks.
    pub stream_cursor_context: StreamCursorContext,
}

impl ViewState {
    pub fn new(
        editor_mode: EditorMode,
        scroll_top: usize,
        preferred_visual_x: Option<usize>,
    ) -> Self {
        ViewState {
            editor_mode,
            scroll_top,
            preferred_visual_x,
            single_page_cursor_context: SinglePageCursorContext::MainContent,
            tasks_overview_task_position: None,
            property_browse_row_position: None,
            namespace_tag_row_position: None,
            journal_stream_state: None,
            source_reveal_block: None,
        }
    }

    /// Replace a block ID in the input state and the block to reveal.
    pub(crate) fn replace_block_id(&mut self, old: BlockId, new: BlockId) {
        self.editor_mode.replace_block_id(old, new);
        if self.source_reveal_block == Some(old) {
            self.source_reveal_block = Some(new);
        }
    }

    pub fn with_tasks_overview_task_position(mut self, task_position: Option<usize>) -> Self {
        self.tasks_overview_task_position = task_position;
        self
    }

    pub fn with_property_browse_row_position(mut self, row_position: Option<usize>) -> Self {
        self.property_browse_row_position = row_position;
        self
    }

    pub fn with_namespace_tag_row_position(mut self, row_position: Option<usize>) -> Self {
        self.namespace_tag_row_position = row_position;
        self
    }

    pub fn with_journal_stream_state(
        mut self,
        journal_stream_state: Option<JournalStreamViewState>,
    ) -> Self {
        self.journal_stream_state = journal_stream_state;
        self
    }

    pub fn with_single_page_cursor_context(mut self, context: SinglePageCursorContext) -> Self {
        self.single_page_cursor_context = context;
        self
    }

    pub fn with_source_reveal_block(mut self, block_id: Option<BlockId>) -> Self {
        self.source_reveal_block = block_id;
        self
    }

    fn clear_active_input_for_inactive_pane(&mut self) {
        self.editor_mode = EditorMode::Select {
            selected_block: None,
            multi_block_selection: None,
            table_row_selection: None,
        };
        self.preferred_visual_x = None;
        self.single_page_cursor_context = SinglePageCursorContext::MainContent;
        self.tasks_overview_task_position = None;
        self.property_browse_row_position = None;
        self.namespace_tag_row_position = None;
    }
}

/// A simple in-memory store for view states keyed by ViewTarget
#[derive(Debug, Default)]
pub struct ViewStateStore {
    pub inner: HashMap<ViewTarget, ViewState>,
}

impl ViewStateStore {
    pub fn new() -> Self {
        ViewStateStore {
            inner: HashMap::new(),
        }
    }

    pub fn insert(&mut self, target: ViewTarget, state: ViewState) {
        self.inner.insert(target, state);
    }

    pub fn remove(&mut self, target: &ViewTarget) -> Option<ViewState> {
        self.inner.remove(target)
    }

    pub fn get(&self, target: &ViewTarget) -> Option<&ViewState> {
        self.inner.get(target)
    }

    pub fn remap_single_page_target(&mut self, old_key: &PageKey, new_key: &PageKey) {
        if old_key == new_key {
            return;
        }

        let moved: Vec<(ViewTarget, ViewTarget)> = self
            .inner
            .keys()
            .filter_map(|old_target| {
                let mut new_target = old_target.clone();
                new_target.remap_page(old_key, new_key);
                (new_target != *old_target).then(|| (old_target.clone(), new_target))
            })
            .collect();
        for (old_target, new_target) in moved {
            if let Some(state) = self.inner.remove(&old_target) {
                self.inner.insert(new_target, state);
            }
        }
    }

    pub fn remove_single_page_target(&mut self, page_key: &PageKey) {
        self.inner.remove(&ViewTarget::SinglePage(page_key.clone()));
    }

    pub(crate) fn replace_block_id(&mut self, old: BlockId, new: BlockId) {
        self.inner = std::mem::take(&mut self.inner)
            .into_iter()
            .map(|(mut target, mut state)| {
                target.replace_block_id(old, new);
                state.replace_block_id(old, new);
                (target, state)
            })
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalisation_keeps_backlink_subtree_descendant_and_resets_unrelated_block() {
        let mut document = Document::new();
        let host = PageKey::from_name("Host");
        let source = PageKey::from_name("Source");
        document.get_or_create_page("Host".to_string());
        document.get_or_create_page("Source".to_string());
        let backlink = document.create_block_with_text("See [[Host]]");
        document.add_root_block_to_page(&source, backlink);
        let child = document.create_block_with_text("child");
        document.set_parent(&child, Some(backlink));
        let unrelated = document.create_block_with_text("unrelated");
        document.add_root_block_to_page(&source, unrelated);
        let mut index = LinkIndex::new();
        index.rebuild_from_document(&document);
        let target = ViewTarget::SinglePage(host);
        let state_for = |block| {
            ViewState::new(
                EditorMode::Select {
                    selected_block: Some(block),
                    multi_block_selection: None,
                    table_row_selection: None,
                },
                0,
                None,
            )
            .with_single_page_cursor_context(SinglePageCursorContext::Backlinks)
        };

        let mut kept = state_for(child);
        assert!(!normalize_view_state_references(
            &mut kept, &target, &document, &index
        ));
        assert_eq!(kept.editor_mode.selected_block(), Some(child));
        assert_eq!(
            kept.single_page_cursor_context,
            SinglePageCursorContext::Backlinks
        );

        let mut reset = state_for(unrelated);
        assert!(normalize_view_state_references(
            &mut reset, &target, &document, &index
        ));
        assert_eq!(reset.editor_mode.selected_block(), None);
        assert_eq!(
            reset.single_page_cursor_context,
            SinglePageCursorContext::MainContent
        );
    }

    #[test]
    fn normalisation_keeps_stream_backlink_descendant_and_resets_stale() {
        let mut document = Document::new();
        let host = PageKey::from_name("Host");
        let source = PageKey::from_name("Source");
        document.get_or_create_page("Host".to_string());
        document.get_or_create_page("Source".to_string());
        let backlink = document.create_block_with_text("See [[Host]]");
        document.add_root_block_to_page(&source, backlink);
        let child = document.create_block_with_text("child");
        document.set_parent(&child, Some(backlink));
        let unrelated = document.create_block_with_text("unrelated");
        document.add_root_block_to_page(&source, unrelated);
        let mut index = LinkIndex::new();
        index.rebuild_from_document(&document);
        let date = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let state_for = |block| {
            ViewState::new(
                EditorMode::Select {
                    selected_block: Some(block),
                    multi_block_selection: None,
                    table_row_selection: None,
                },
                0,
                None,
            )
            .with_journal_stream_state(Some(JournalStreamViewState {
                anchor_date: date,
                loaded_range: DateRange::single(date),
                stream_cursor_context: StreamCursorContext::Backlinks {
                    host_page_key: host.clone(),
                },
            }))
        };

        let mut kept = state_for(child);
        assert!(!normalize_view_state_references(
            &mut kept,
            &ViewTarget::JournalStream,
            &document,
            &index
        ));
        assert_eq!(kept.editor_mode.selected_block(), Some(child));

        let mut reset = state_for(unrelated);
        assert!(normalize_view_state_references(
            &mut reset,
            &ViewTarget::JournalStream,
            &document,
            &index
        ));
        assert_eq!(reset.editor_mode.selected_block(), None);
        assert_eq!(
            reset.journal_stream_state.unwrap().stream_cursor_context,
            StreamCursorContext::MainContent
        );
    }

    #[test]
    fn normalisation_stream_backlinks_edit_mode_keeps_journal_cursor_only() {
        let mut document = Document::new();
        let host = PageKey::from_name("Host");
        let journal_name = crate::core::journal::format_journal_filename(
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
        );
        let journal = PageKey::from_name(&journal_name);
        let other = PageKey::from_name("Other");
        document.get_or_create_page("Host".to_string());
        document.get_or_create_page(journal_name);
        document.get_or_create_page("Other".to_string());
        let journal_block = document.create_block_with_text("journal");
        document.add_root_block_to_page(&journal, journal_block);
        let other_block = document.create_block_with_text("other");
        document.add_root_block_to_page(&other, other_block);
        let index = LinkIndex::new();
        let date = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let state_for = |block| {
            ViewState::new(
                EditorMode::Edit {
                    cursor: crate::core::cursor::Cursor::new(block, 0),
                    char_selection: None,
                },
                0,
                None,
            )
            .with_journal_stream_state(Some(JournalStreamViewState {
                anchor_date: date,
                loaded_range: DateRange::single(date),
                stream_cursor_context: StreamCursorContext::Backlinks {
                    host_page_key: host.clone(),
                },
            }))
        };

        let mut kept = state_for(journal_block);
        assert!(normalize_view_state_references(
            &mut kept,
            &ViewTarget::JournalStream,
            &document,
            &index
        ));
        assert!(matches!(kept.editor_mode, EditorMode::Edit { .. }));
        assert_eq!(
            kept.journal_stream_state.unwrap().stream_cursor_context,
            StreamCursorContext::MainContent
        );

        let mut reset = state_for(other_block);
        assert!(normalize_view_state_references(
            &mut reset,
            &ViewTarget::JournalStream,
            &document,
            &index
        ));
        assert!(matches!(
            reset.editor_mode,
            EditorMode::Select {
                selected_block: None,
                ..
            }
        ));
        assert_eq!(
            reset.journal_stream_state.unwrap().stream_cursor_context,
            StreamCursorContext::MainContent
        );
    }
}
