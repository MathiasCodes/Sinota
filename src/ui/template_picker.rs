use crate::core::document::Document;
use crate::core::templates::{TemplateReference, discover_templates};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplatePickerEntry {
    pub reference: TemplateReference,
    pub source_display_name: String,
    pub duplicate_name: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplatePickerState {
    entries: Vec<TemplatePickerEntry>,
    filter: crate::ui::text_input::SingleLineTextInputState,
    selected: usize,
}

impl TemplatePickerState {
    pub fn new(document: &Document) -> Self {
        let templates = discover_templates(document);
        let mut entries = templates
            .into_iter()
            .map(|template| {
                let page_name = document
                    .get_page(&template.reference.source_page)
                    .map(|page| page.display_name.clone())
                    .unwrap_or_else(|| template.reference.source_page.as_str().to_owned());
                TemplatePickerEntry {
                    reference: template.reference,
                    source_display_name: page_name,
                    duplicate_name: false,
                }
            })
            .collect::<Vec<_>>();
        for i in 0..entries.len() {
            entries[i].duplicate_name = entries.iter().enumerate().any(|(j, other)| {
                i != j
                    && entries[i]
                        .reference
                        .name
                        .eq_ignore_ascii_case(&other.reference.name)
            });
        }
        entries.sort_by(|a, b| {
            a.reference
                .name
                .to_lowercase()
                .cmp(&b.reference.name.to_lowercase())
                .then_with(|| {
                    a.source_display_name
                        .to_lowercase()
                        .cmp(&b.source_display_name.to_lowercase())
                })
                .then_with(|| a.reference.ordinal.cmp(&b.reference.ordinal))
        });
        Self {
            entries,
            filter: crate::ui::text_input::SingleLineTextInputState::new(),
            selected: 0,
        }
    }

    pub fn entries(&self) -> &[TemplatePickerEntry] {
        &self.entries
    }
    pub fn filter(&self) -> &str {
        self.filter.value()
    }
    pub fn filter_cursor(&self) -> usize {
        self.filter.cursor()
    }
    pub fn filter_input(&self) -> &crate::ui::text_input::SingleLineTextInputState {
        &self.filter
    }
    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn filtered_entries(&self) -> impl Iterator<Item = &TemplatePickerEntry> {
        self.entries.iter().filter(|entry| {
            entry
                .reference
                .name
                .to_lowercase()
                .contains(&self.filter.value().to_lowercase())
        })
    }

    pub fn set_filter(&mut self, filter: String) {
        self.filter.set_value(filter);
        self.selected = 0;
    }

    pub fn insert_filter_char(&mut self, ch: char) {
        self.filter.insert_char(ch);
        self.selected = 0;
    }

    pub fn backspace_filter_char(&mut self) {
        if self.filter.backspace() {
            self.selected = 0;
        }
    }

    pub fn delete_filter_char(&mut self) {
        if self.filter.delete() {
            self.selected = 0;
        }
    }

    pub fn move_filter_left(&mut self) {
        self.filter.move_left();
    }
    pub fn move_filter_right(&mut self) {
        self.filter.move_right();
    }
    pub fn move_filter_home(&mut self) {
        self.filter.move_home();
    }
    pub fn move_filter_end(&mut self) {
        self.filter.move_end();
    }

    pub fn escape(&mut self) -> bool {
        if self.filter.is_empty() {
            true
        } else {
            self.filter.clear();
            self.selected = 0;
            false
        }
    }

    pub fn move_selection(&mut self, delta: isize) {
        let count = self.filtered_entries().count();
        self.selected =
            (self.selected as isize + delta).clamp(0, count.saturating_sub(1) as isize) as usize;
    }

    pub fn page(&mut self, direction: isize) {
        self.move_selection(direction * 8);
    }

    pub fn select_page(&mut self, direction: isize, visible_rows: usize) {
        self.move_selection(direction * visible_rows.max(1) as isize);
    }

    pub fn selected_reference(&self) -> Option<&TemplateReference> {
        self.filtered_entries()
            .nth(self.selected)
            .map(|entry| &entry.reference)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::document::Page;

    #[test]
    fn picker_sorts_marks_duplicates_filters_and_escape_clears_first() {
        let mut document = Document::new();
        for page in ["Zulu", "Alpha"] {
            let key = crate::core::document::PageKey::from_name(page);
            document.insert_page(Page::new(page.to_owned()));
            let template = document.create_block_with_text("template:: Weekly");
            document.add_root_block_to_page(&key, template);
        }
        let mut picker = TemplatePickerState::new(&document);
        assert_eq!(picker.entries()[0].source_display_name, "Alpha");
        assert!(picker.entries().iter().all(|entry| entry.duplicate_name));
        picker.set_filter("week".to_owned());
        assert_eq!(picker.filtered_entries().count(), 2);
        picker.select_page(1, 1);
        assert_eq!(picker.selected(), 1);
        assert!(!picker.escape());
        assert!(picker.filter().is_empty());
        assert!(picker.escape());
    }
}
