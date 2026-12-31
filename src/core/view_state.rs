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
        // The live states only clear what is lost. The histories are stored
        // views and fall back.
        let mut changed = normalize_references(
            &mut self.primary.state,
            &self.primary.target,
            document,
            link_index,
            LostSelection::Clear,
        );
        changed |= self
            .primary
            .navigation_history
            .normalize_document_references(document, link_index);
        if let Some(reference) = &mut self.reference {
            changed |= normalize_references(
                &mut reference.state,
                &reference.target,
                document,
                link_index,
                LostSelection::Clear,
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

/// What becomes of a cursor or selection which is no longer valid.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LostSelection {
    /// The live state of a pane: nothing is selected.
    Clear,
    /// A stored view: the first content block of its page, or of the anchor
    /// day in the Journal Stream (spec/20-editor-interaction.md §2.3.3).
    FirstContentBlock,
}

/// Block of the Journal Stream on which a lost cursor or selection lands
/// (§2.3.3): on the anchor day if that is loaded, else on the newest loaded day
/// with a content block. Never outside the loaded range.
pub(crate) fn stream_fallback_block(
    document: &Document,
    anchor_date: NaiveDate,
    loaded_range: &DateRange,
) -> Option<BlockId> {
    let key_of = |date| PageKey::from_name(&crate::core::journal::format_journal_filename(date));
    let anchor = key_of(anchor_date);
    if loaded_range.contains(anchor_date) && document.get_page(&anchor).is_some() {
        return document.first_content_block(&anchor);
    }
    loaded_range
        .iter_newest_first()
        .find_map(|date| document.first_content_block(&key_of(date)))
}

/// Make a stored view (history entry or view-state store) valid again.
pub(crate) fn normalize_view_state_references(
    state: &mut ViewState,
    target: &ViewTarget,
    document: &Document,
    link_index: &LinkIndex,
) -> bool {
    normalize_references(
        state,
        target,
        document,
        link_index,
        LostSelection::FirstContentBlock,
    )
}

fn normalize_references(
    state: &mut ViewState,
    target: &ViewTarget,
    document: &Document,
    link_index: &LinkIndex,
    on_loss: LostSelection,
) -> bool {
    let exists = |block_id: BlockId| document.get_block(&block_id).is_some();
    // Whether a stored view shows the main content, where a block which is now
    // on a page not shown there is lost too: typing would change that page
    // unseen. An excerpt entry is restored as its source page.
    let main_content = match target {
        ViewTarget::JournalStream => state.journal_stream_state.as_ref().is_none_or(|journal| {
            journal.stream_cursor_context == StreamCursorContext::MainContent
        }),
        ViewTarget::BlockExcerpt { .. } => true,
        _ => state.single_page_cursor_context == SinglePageCursorContext::MainContent,
    };
    let valid = |block_id: BlockId| {
        if !exists(block_id) {
            return false;
        }
        if on_loss == LostSelection::Clear || !main_content {
            return true;
        }
        let page = || document.find_page_of_block(&block_id);
        match target {
            ViewTarget::SinglePage(page_key)
            | ViewTarget::BlockExcerpt {
                source_page: page_key,
                ..
            } => page().is_some_and(|page| &page.key == page_key),
            ViewTarget::JournalStream => page().is_some_and(|page| page.key.is_journal()),
            _ => true,
        }
    };
    let mut changed = false;

    // A Backlinks context whose block is not listed there any more gives the
    // context up, and with it the cursor or selection. In the Journal Stream a
    // cursor on a journal page stays.
    let focused_block = state
        .editor_mode
        .selected_block()
        .or_else(|| state.editor_mode.cursor().map(|cursor| cursor.block_id));
    let listed_in_backlinks_of = |page_key: &PageKey, block_id: BlockId| {
        crate::core::backlinks::is_in_backlink_subtree(
            document,
            &link_index.get_page_backlinks(page_key),
            block_id,
        )
    };
    let mut lost_backlink = false;
    if state.single_page_cursor_context == SinglePageCursorContext::Backlinks {
        let valid_backlink = match (target, focused_block) {
            (ViewTarget::SinglePage(page_key), Some(block_id)) => {
                listed_in_backlinks_of(page_key, block_id)
            }
            _ => false,
        };
        if !valid_backlink {
            // A stored excerpt entry gives up the context of the section it was
            // opened from, and keeps its block.
            lost_backlink = on_loss == LostSelection::Clear
                || !matches!(target, ViewTarget::BlockExcerpt { .. });
            state.single_page_cursor_context = SinglePageCursorContext::MainContent;
            changed = true;
        }
    }
    if let (ViewTarget::JournalStream, Some(journal)) =
        (target, state.journal_stream_state.as_mut())
        && let StreamCursorContext::Backlinks { host_page_key } = &journal.stream_cursor_context
    {
        let valid_backlink = matches!(state.editor_mode, EditorMode::Select { .. })
            && state
                .editor_mode
                .selected_block()
                .is_some_and(|block_id| listed_in_backlinks_of(host_page_key, block_id));
        if !valid_backlink {
            let keep_edit = state.editor_mode.cursor().is_some_and(|cursor| {
                document
                    .find_page_of_block(&cursor.block_id)
                    .is_some_and(|page| page.key.is_journal())
            });
            lost_backlink |= !keep_edit;
            journal.stream_cursor_context = StreamCursorContext::MainContent;
            changed = true;
        }
    }

    let fallback_block = || {
        if on_loss == LostSelection::Clear {
            return None;
        }
        match target {
            ViewTarget::SinglePage(page_key)
            | ViewTarget::BlockExcerpt {
                source_page: page_key,
                ..
            } => document.first_content_block(page_key),
            ViewTarget::JournalStream => {
                let journal = state.journal_stream_state.as_ref()?;
                stream_fallback_block(document, journal.anchor_date, &journal.loaded_range)
            }
            _ => None,
        }
    };
    let select = |selected_block| EditorMode::Select {
        selected_block,
        multi_block_selection: None,
        table_row_selection: None,
    };
    let replacement = match &state.editor_mode {
        EditorMode::Edit { cursor, .. } if lost_backlink || !valid(cursor.block_id) => {
            Some(match fallback_block() {
                Some(block_id) => EditorMode::Edit {
                    cursor: crate::core::cursor::Cursor::new(block_id, 0),
                    char_selection: None,
                },
                None => select(None),
            })
        }
        EditorMode::Select {
            selected_block,
            multi_block_selection,
            table_row_selection,
        } => {
            let lost_block = selected_block.is_some_and(|block_id| !valid(block_id));
            let lost_of_several = multi_block_selection.as_ref().is_some_and(|selection| {
                !valid(selection.anchor_block_id)
                    || selection
                        .selected_block_ids
                        .iter()
                        .any(|block_id| !valid(*block_id))
            });
            let had_selection = selected_block.is_some() || multi_block_selection.is_some();
            if lost_backlink {
                Some(select(had_selection.then(fallback_block).flatten()))
            } else if !lost_block && !lost_of_several {
                None
            } else if on_loss == LostSelection::FirstContentBlock
                && !lost_block
                && selected_block.is_some()
            {
                Some(EditorMode::Select {
                    selected_block: *selected_block,
                    multi_block_selection: None,
                    table_row_selection: table_row_selection.clone(),
                })
            } else {
                Some(select(fallback_block()))
            }
        }
        EditorMode::Visual { anchor, head }
            if lost_backlink || !valid(anchor.block_id) || !valid(head.block_id) =>
        {
            Some(select(fallback_block()))
        }
        _ => None,
    };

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
            .is_some_and(|block_id| !exists(block_id))
    {
        selection.source_page_key = None;
        selection.source_block_id = None;
        changed = true;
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
        .is_some_and(|block_id| !exists(block_id))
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
            &reset.editor_mode,
            EditorMode::Edit { cursor, .. }
                if cursor.block_id == journal_block && cursor.byte_offset == 0
        ));
        assert_eq!(
            reset.journal_stream_state.unwrap().stream_cursor_context,
            StreamCursorContext::MainContent
        );
    }

    const DAY: &str = "2026_01_01";

    fn page_with(document: &mut Document, name: &str, texts: &[&str]) -> Vec<BlockId> {
        let key = PageKey::from_name(name);
        document.get_or_create_page(name.to_string());
        texts
            .iter()
            .map(|text| {
                if text.contains("::") {
                    document
                        .add_property_block(&key, text)
                        .expect("page exists")
                } else {
                    let block = document.create_block_with_text(text);
                    document.add_root_block_to_page(&key, block);
                    block
                }
            })
            .collect()
    }

    fn selected(block: Option<BlockId>) -> EditorMode {
        EditorMode::Select {
            selected_block: block,
            multi_block_selection: None,
            table_row_selection: None,
        }
    }

    fn several(selected_block: BlockId, blocks: &[BlockId]) -> EditorMode {
        EditorMode::Select {
            selected_block: Some(selected_block),
            multi_block_selection: Some(crate::core::commands::types::MultiBlockSelection {
                anchor_block_id: blocks[0],
                selected_block_ids: blocks.to_vec(),
            }),
            table_row_selection: None,
        }
    }

    fn normalised(mode: EditorMode, target: &ViewTarget, document: &Document) -> ViewState {
        let mut state = ViewState::new(mode, 0, None);
        if *target == ViewTarget::JournalStream {
            let date = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
            state = state.with_journal_stream_state(Some(JournalStreamViewState {
                anchor_date: date,
                loaded_range: DateRange::single(date),
                stream_cursor_context: StreamCursorContext::MainContent,
            }));
        }
        normalize_view_state_references(&mut state, target, document, &LinkIndex::new());
        state
    }

    fn single(name: &str) -> ViewTarget {
        ViewTarget::SinglePage(PageKey::from_name(name))
    }

    #[test]
    fn stale_backlink_selection_falls_back_to_the_first_content_block() {
        let mut document = Document::new();
        let host = page_with(&mut document, "Host", &["key:: value", "content"]);
        let other = page_with(&mut document, "Other", &["unrelated"]);
        let mut state = ViewState::new(selected(Some(other[0])), 0, None)
            .with_single_page_cursor_context(SinglePageCursorContext::Backlinks);

        assert!(normalize_view_state_references(
            &mut state,
            &single("Host"),
            &document,
            &LinkIndex::new()
        ));

        assert_eq!(state.editor_mode, selected(Some(host[1])));
        assert_eq!(
            state.single_page_cursor_context,
            SinglePageCursorContext::MainContent
        );
    }

    #[test]
    fn lost_selection_falls_back_only_where_there_is_a_content_block() {
        let mut document = Document::new();
        let day = page_with(&mut document, DAY, &["title:: Day", "content"]);
        let properties = page_with(&mut document, "Properties", &["a:: 1", "b:: 2"]);
        page_with(&mut document, "Empty", &[]);
        let gone = BlockId::new();
        let edit = |block| EditorMode::Edit {
            cursor: crate::core::cursor::Cursor::new(block, 3),
            char_selection: None,
        };
        let first_at_start = |block| EditorMode::Edit {
            cursor: crate::core::cursor::Cursor::new(block, 0),
            char_selection: None,
        };

        for (target, first) in [
            (single(DAY), day[1]),
            (ViewTarget::JournalStream, day[1]),
            (single("Properties"), properties[0]),
        ] {
            let state = normalised(selected(Some(gone)), &target, &document);
            assert_eq!(state.editor_mode, selected(Some(first)), "{target:?}");
            let state = normalised(edit(gone), &target, &document);
            assert_eq!(state.editor_mode, first_at_start(first), "{target:?}");
            let state = normalised(selected(None), &target, &document);
            assert_eq!(state.editor_mode, selected(None), "{target:?}");
        }

        let mut only_frontmatter = Document::new();
        page_with(&mut only_frontmatter, DAY, &["title:: Day"]);
        let generation = only_frontmatter.workspace_generation();
        for (target, document) in [
            (single("Empty"), &document),
            (single("Missing"), &document),
            (single(DAY), &only_frontmatter),
            (ViewTarget::JournalStream, &only_frontmatter),
        ] {
            let state = normalised(edit(gone), &target, document);
            assert_eq!(state.editor_mode, selected(None), "{target:?}");
        }
        assert_eq!(only_frontmatter.workspace_generation(), generation);
        assert!(document.get_page(&PageKey::from_name("Missing")).is_none());
    }

    #[test]
    fn valid_references_stay_and_a_partial_multi_selection_is_cleared() {
        let mut document = Document::new();
        let blocks = page_with(&mut document, "Page", &["one", "two", "three"]);
        let target = single("Page");

        for mode in [
            selected(Some(blocks[1])),
            several(blocks[1], &blocks[1..]),
            EditorMode::Edit {
                cursor: crate::core::cursor::Cursor::new(blocks[2], 1),
                char_selection: None,
            },
        ] {
            let state = normalised(mode.clone(), &target, &document);
            assert_eq!(state.editor_mode, mode);
        }

        let partly = [blocks[1], BlockId::new()];
        let state = normalised(several(blocks[1], &partly), &target, &document);
        assert_eq!(state.editor_mode, selected(Some(blocks[1])));
        let state = normalised(several(partly[1], &partly), &target, &document);
        assert_eq!(state.editor_mode, selected(Some(blocks[0])));
    }

    #[test]
    fn excerpt_entry_falls_back_on_its_source_page() {
        let mut document = Document::new();
        let blocks = page_with(&mut document, "Source", &["one", "two"]);
        let target = ViewTarget::BlockExcerpt {
            source_page: PageKey::from_name("Source"),
            root_block_id: blocks[0],
        };

        let state = normalised(selected(Some(BlockId::new())), &target, &document);
        assert_eq!(state.editor_mode, selected(Some(blocks[0])));

        // An excerpt opened from a Backlinks section keeps its valid block.
        let mut state = ViewState::new(selected(Some(blocks[1])), 0, None)
            .with_single_page_cursor_context(SinglePageCursorContext::Backlinks);
        normalize_view_state_references(&mut state, &target, &document, &LinkIndex::new());
        assert_eq!(state.editor_mode, selected(Some(blocks[1])));
        assert_eq!(
            state.single_page_cursor_context,
            SinglePageCursorContext::MainContent
        );
    }

    #[test]
    fn live_panes_clear_a_lost_selection_while_their_history_falls_back() {
        let mut document = Document::new();
        let blocks = page_with(&mut document, "Page", &["content"]);
        let gone = BlockId::new();
        let pane = || {
            let state = ViewState::new(selected(Some(gone)), 0, None);
            let mut pane = PaneViewState::new(single("Page"), state.clone());
            pane.navigation_history
                .push(crate::core::navigation_history::HistoryEntry::new(
                    single("Page"),
                    state,
                ));
            pane
        };
        let mut panes = PaneState::new(pane());

        assert!(panes.normalize_document_references(&document, &LinkIndex::new()));

        assert_eq!(panes.primary().state.editor_mode, selected(None));
        let mut history = panes.primary().navigation_history.clone();
        let current = crate::core::navigation_history::HistoryEntry::new(
            single("Page"),
            ViewState::new(selected(None), 0, None),
        );
        let entry = history.navigate_back(current).unwrap();
        assert_eq!(entry.state.editor_mode, selected(Some(blocks[0])));
    }
}
