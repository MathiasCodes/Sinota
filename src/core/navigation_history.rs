// Public API for future features
#![allow(dead_code)]

// Navigation history for browser-like back/forward navigation
//
// Responsibilities:
// - Maintain back and forward history stacks
// - Push new entries when navigating to different view targets
// - Navigate back/forward through history
// - Enforce max history size limit
//
// Primary spec: spec/67-navigation-history.md

use chrono::{DateTime, Utc};
use std::collections::VecDeque;

use crate::core::document::Document;
use crate::core::index::LinkIndex;
use crate::core::view_state::{ViewState, ViewTarget, normalize_view_state_references};

/// A single entry in the navigation history
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryEntry {
    pub target: ViewTarget,
    pub state: ViewState,
    pub timestamp: DateTime<Utc>,
}

impl HistoryEntry {
    pub fn new(target: ViewTarget, state: ViewState) -> Self {
        HistoryEntry {
            target,
            state,
            timestamp: Utc::now(),
        }
    }
}

/// Navigation history with back and forward stacks
#[derive(Debug, Clone, PartialEq)]
pub struct NavigationHistory {
    back_stack: VecDeque<HistoryEntry>,
    forward_stack: VecDeque<HistoryEntry>,
    max_size: usize,
}

impl NavigationHistory {
    /// Create a new navigation history with the given max size
    pub fn new(max_size: usize) -> Self {
        NavigationHistory {
            back_stack: VecDeque::new(),
            forward_stack: VecDeque::new(),
            max_size,
        }
    }

    /// Push a new entry to the back stack and clear the forward stack
    ///
    /// This is called when the user navigates to a new view target.
    /// If the back stack exceeds max_size, the oldest entry is removed.
    pub fn push(&mut self, entry: HistoryEntry) {
        self.back_stack.push_back(entry);
        self.forward_stack.clear();

        // Enforce max size by removing oldest entries
        if self.back_stack.len() > self.max_size {
            self.back_stack.pop_front();
        }
    }

    /// Navigate back: pop from back stack, push current to forward stack
    ///
    /// Returns the previous entry if available, None if back stack is empty.
    pub fn navigate_back(&mut self, current: HistoryEntry) -> Option<HistoryEntry> {
        if let Some(previous) = self.back_stack.pop_back() {
            self.forward_stack.push_back(current);
            Some(previous)
        } else {
            None
        }
    }

    /// Navigate forward: pop from forward stack, push current to back stack
    ///
    /// Returns the next entry if available, None if forward stack is empty.
    pub fn navigate_forward(&mut self, current: HistoryEntry) -> Option<HistoryEntry> {
        if let Some(next) = self.forward_stack.pop_back() {
            self.back_stack.push_back(current);
            Some(next)
        } else {
            None
        }
    }

    /// Check if we can navigate back
    pub fn can_go_back(&self) -> bool {
        !self.back_stack.is_empty()
    }

    /// Check if we can navigate forward
    pub fn can_go_forward(&self) -> bool {
        !self.forward_stack.is_empty()
    }

    /// Return the most recently saved state for a target in this pane's local
    /// history without changing either history direction.
    pub fn most_recent_state_for(&self, target: &ViewTarget) -> Option<ViewState> {
        self.back_stack
            .iter()
            .chain(self.forward_stack.iter())
            .filter(|entry| &entry.target == target)
            .max_by_key(|entry| entry.timestamp)
            .map(|entry| entry.state.clone())
    }

    /// Clear both stacks
    pub fn clear(&mut self) {
        self.back_stack.clear();
        self.forward_stack.clear();
    }

    pub fn remap_single_page_target(
        &mut self,
        old_key: &crate::core::document::PageKey,
        new_key: &crate::core::document::PageKey,
    ) {
        if old_key == new_key {
            return;
        }

        for entry in self.back_stack.iter_mut().chain(&mut self.forward_stack) {
            entry.target.remap_page(old_key, new_key);
        }
    }

    /// Drop the excerpts whose root block is gone and the references of the
    /// other entries to removed blocks.
    pub(crate) fn drop_removed_blocks(&mut self, document: &Document, link_index: &LinkIndex) {
        let shown = |entry: &HistoryEntry| !entry.target.is_excerpt_without_root(document);
        self.back_stack.retain(shown);
        self.forward_stack.retain(shown);
        self.normalize_document_references(document, link_index);
    }

    pub(crate) fn replace_block_id(
        &mut self,
        old: crate::core::document::BlockId,
        new: crate::core::document::BlockId,
    ) {
        for entry in self.back_stack.iter_mut().chain(&mut self.forward_stack) {
            entry.target.replace_block_id(old, new);
            entry.state.replace_block_id(old, new);
        }
    }

    pub fn remove_single_page_target(&mut self, page_key: &crate::core::document::PageKey) {
        self.back_stack
            .retain(|entry| entry.target != ViewTarget::SinglePage(page_key.clone()));
        self.forward_stack
            .retain(|entry| entry.target != ViewTarget::SinglePage(page_key.clone()));
    }

    /// Normalize block-derived state in every retained history entry without
    /// changing valid targets, ordering, scroll positions, or search state.
    pub(crate) fn normalize_document_references(
        &mut self,
        document: &Document,
        link_index: &LinkIndex,
    ) -> bool {
        let mut changed = false;
        for entry in &mut self.back_stack {
            changed |= normalize_view_state_references(
                &mut entry.state,
                &entry.target,
                document,
                link_index,
            );
        }
        for entry in &mut self.forward_stack {
            changed |= normalize_view_state_references(
                &mut entry.state,
                &entry.target,
                document,
                link_index,
            );
        }
        changed
    }

    #[cfg(test)]
    pub(crate) fn contains_single_page_target(
        &self,
        page_key: &crate::core::document::PageKey,
    ) -> bool {
        self.back_stack
            .iter()
            .chain(self.forward_stack.iter())
            .any(|entry| entry.target == ViewTarget::SinglePage(page_key.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::commands::types::EditorMode;
    use crate::core::cursor::Cursor;
    use crate::core::document::{BlockId, PageKey};

    fn make_entry(page_name: &str) -> HistoryEntry {
        let cursor = Cursor::new(BlockId::new(), 0);
        HistoryEntry::new(
            ViewTarget::SinglePage(PageKey::from_name(page_name)),
            ViewState::new(
                EditorMode::Edit {
                    cursor,
                    char_selection: None,
                },
                0,
                None,
            ),
        )
    }

    #[test]
    fn test_new_history_is_empty() {
        let history = NavigationHistory::new(50);
        assert!(!history.can_go_back());
        assert!(!history.can_go_forward());
    }

    #[test]
    fn test_push_adds_to_back_stack() {
        let mut history = NavigationHistory::new(50);
        history.push(make_entry("page1"));
        assert!(history.can_go_back());
        assert!(!history.can_go_forward());
    }

    #[test]
    fn test_push_clears_forward_stack() {
        let mut history = NavigationHistory::new(50);
        history.push(make_entry("page1"));
        history.push(make_entry("page2"));

        // Navigate back to create forward stack
        let current = make_entry("page2");
        history.navigate_back(current);
        assert!(history.can_go_forward());

        // Push new entry should clear forward stack
        history.push(make_entry("page3"));
        assert!(!history.can_go_forward());
    }

    #[test]
    fn test_navigate_back_returns_previous_entry() {
        let mut history = NavigationHistory::new(50);
        let entry1 = make_entry("page1");
        let entry2 = make_entry("page2");

        history.push(entry1.clone());
        history.push(entry2.clone());

        let current = make_entry("page3");
        let previous = history.navigate_back(current.clone());

        assert_eq!(previous, Some(entry2));
        assert!(history.can_go_forward());
    }

    #[test]
    fn test_navigate_back_at_start_returns_none() {
        let history = NavigationHistory::new(50);
        let current = make_entry("page1");
        let mut history = history;
        let previous = history.navigate_back(current);
        assert_eq!(previous, None);
    }

    #[test]
    fn test_navigate_forward_returns_next_entry() {
        let mut history = NavigationHistory::new(50);
        let entry1 = make_entry("page1");
        let entry2 = make_entry("page2");

        history.push(entry1.clone());
        history.push(entry2.clone());

        // Navigate back to create forward stack
        let current = make_entry("page3");
        let back_entry = history.navigate_back(current.clone());
        assert!(back_entry.is_some());

        // Navigate forward
        let next = history.navigate_forward(make_entry("page2"));
        assert!(next.is_some());
        assert_eq!(
            next.unwrap().target,
            ViewTarget::SinglePage(PageKey::from_name("page3"))
        );
    }

    #[test]
    fn test_navigate_forward_at_end_returns_none() {
        let mut history = NavigationHistory::new(50);
        history.push(make_entry("page1"));

        let current = make_entry("page2");
        let next = history.navigate_forward(current);
        assert_eq!(next, None);
    }

    #[test]
    fn test_max_size_limit_enforced() {
        let mut history = NavigationHistory::new(3);

        history.push(make_entry("page1"));
        history.push(make_entry("page2"));
        history.push(make_entry("page3"));
        history.push(make_entry("page4")); // Should remove page1

        // Navigate back 3 times
        let current = make_entry("page5");
        let entry3 = history.navigate_back(current.clone());
        let entry2 = history.navigate_back(entry3.unwrap());
        let entry1 = history.navigate_back(entry2.unwrap());

        // Should get page2, not page1 (page1 was removed)
        assert_eq!(
            entry1.unwrap().target,
            ViewTarget::SinglePage(PageKey::from_name("page2"))
        );
    }

    #[test]
    fn test_clear_empties_both_stacks() {
        let mut history = NavigationHistory::new(50);
        history.push(make_entry("page1"));
        history.push(make_entry("page2"));

        // Navigate back to create forward stack
        let current = make_entry("page3");
        history.navigate_back(current);

        assert!(history.can_go_back());
        assert!(history.can_go_forward());

        history.clear();

        assert!(!history.can_go_back());
        assert!(!history.can_go_forward());
    }

    #[test]
    fn test_remap_single_page_target_updates_back_stack_entries() {
        let mut history = NavigationHistory::new(50);
        history.push(make_entry("alpha"));
        history.push(make_entry("beta"));

        history.remap_single_page_target(&PageKey::from_name("alpha"), &PageKey::from_name("new"));

        let previous = history.navigate_back(make_entry("current")).unwrap();
        assert_eq!(
            previous.target,
            ViewTarget::SinglePage(PageKey::from_name("beta"))
        );

        let previous = history.navigate_back(make_entry("current")).unwrap();
        assert_eq!(
            previous.target,
            ViewTarget::SinglePage(PageKey::from_name("new"))
        );
    }
}
