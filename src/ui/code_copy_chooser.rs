use crate::core::code_block::{CodeOccurrence, CodeOccurrenceKind, code_occurrences};
use crate::core::document::BlockId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeCopyChooserEntry {
    pub label: String,
    pub preview: String,
    pub payload: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodeCopyChooserOutcome {
    Pending,
    Cancelled,
    Stale,
    Confirmed(String),
}

#[derive(Debug, Clone)]
pub struct CodeCopyChooserState {
    source_block: BlockId,
    source_snapshot: String,
    entries: Vec<CodeCopyChooserEntry>,
    selected: usize,
    scroll: usize,
    viewport_height: usize,
}

impl CodeCopyChooserState {
    pub fn new(source_block: BlockId, source: &str) -> Option<Self> {
        let occurrences = code_occurrences(source);
        if occurrences.len() < 2 {
            return None;
        }
        let entries = occurrences
            .iter()
            .map(|occurrence| chooser_entry(source, occurrence))
            .collect();
        Some(Self {
            source_block,
            source_snapshot: source.to_string(),
            entries,
            selected: 0,
            scroll: 0,
            viewport_height: 8,
        })
    }

    pub fn source_block(&self) -> BlockId {
        self.source_block
    }

    pub fn entries(&self) -> &[CodeCopyChooserEntry] {
        &self.entries
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn scroll(&self) -> usize {
        self.scroll
    }

    pub fn source_is_fresh(&self, current_source: Option<&str>) -> bool {
        current_source == Some(self.source_snapshot.as_str())
    }

    pub fn visible_range(&self, viewport_height: usize) -> std::ops::Range<usize> {
        let height = viewport_height.max(1);
        let start = if self.selected < self.scroll {
            self.selected
        } else if self.selected >= self.scroll.saturating_add(height) {
            self.selected + 1 - height
        } else {
            self.scroll
        };
        start..start.saturating_add(height).min(self.entries.len())
    }

    pub fn set_viewport_height(&mut self, height: usize) {
        self.viewport_height = height.max(1);
        self.keep_selection_visible();
    }

    pub fn move_selection(&mut self, delta: isize) {
        let last = self.entries.len().saturating_sub(1) as isize;
        self.selected = (self.selected as isize + delta).clamp(0, last) as usize;
        self.keep_selection_visible();
    }

    pub fn page(&mut self, direction: isize) {
        self.move_selection(direction * self.viewport_height as isize);
    }

    pub fn cancel(&self) -> CodeCopyChooserOutcome {
        CodeCopyChooserOutcome::Cancelled
    }

    pub fn confirm(&self, current_source: Option<&str>) -> CodeCopyChooserOutcome {
        if current_source != Some(self.source_snapshot.as_str()) {
            return CodeCopyChooserOutcome::Stale;
        }
        CodeCopyChooserOutcome::Confirmed(self.entries[self.selected].payload.clone())
    }

    fn keep_selection_visible(&mut self) {
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.selected >= self.scroll + self.viewport_height {
            self.scroll = self.selected + 1 - self.viewport_height;
        }
    }
}

fn chooser_entry(source: &str, occurrence: &CodeOccurrence) -> CodeCopyChooserEntry {
    let kind = match occurrence.kind {
        CodeOccurrenceKind::Inline => "Inline code",
        CodeOccurrenceKind::Fenced => "Fenced code",
    };
    let label = match occurrence.language.as_deref() {
        Some(language) => format!("{kind} ({language})"),
        None => kind.to_string(),
    };
    let payload = occurrence.payload(source).to_string();
    let preview = payload
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(48)
        .collect::<String>();
    CodeCopyChooserEntry {
        label,
        preview,
        payload,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooser_is_source_ordered_code_only_and_unbounded() {
        let source = format!(
            "`first`\n{}\n`last`",
            (0..20)
                .map(|i| format!("```lang{i}\ncode{i}\n```\ntext\n"))
                .collect::<String>()
        );
        let mut chooser = CodeCopyChooserState::new(BlockId::new(), &source).unwrap();
        assert_eq!(chooser.entries().len(), 22, "{:#?}", chooser.entries());
        assert_eq!(chooser.entries()[0].payload, "first");
        assert_eq!(chooser.entries()[1].label, "Fenced code (lang0)");
        assert_eq!(chooser.entries()[21].payload, "last");
        chooser.set_viewport_height(4);
        chooser.page(1);
        assert_eq!(chooser.selected(), 4);
        assert_eq!(chooser.scroll(), 1);
        assert_eq!(chooser.visible_range(2), 3..5);
        assert_eq!(chooser.selected(), 4, "render projection is read-only");
        assert_eq!(chooser.scroll(), 1, "resize projection is read-only");
        chooser.set_viewport_height(2);
        chooser.page(1);
        assert_eq!(chooser.selected(), 6);
        assert!(chooser.visible_range(2).contains(&chooser.selected()));
        chooser.page(-1);
        assert_eq!(chooser.selected(), 4);
        assert!(chooser.visible_range(2).contains(&chooser.selected()));
    }

    #[test]
    fn confirm_copies_only_fresh_source_and_escape_cancels() {
        let source = "`one` and `two`";
        let chooser = CodeCopyChooserState::new(BlockId::new(), source).unwrap();
        assert_eq!(
            chooser.confirm(Some(source)),
            CodeCopyChooserOutcome::Confirmed("one".into())
        );
        assert_eq!(
            chooser.confirm(Some("changed")),
            CodeCopyChooserOutcome::Stale
        );
        assert_eq!(chooser.cancel(), CodeCopyChooserOutcome::Cancelled);
    }
}
