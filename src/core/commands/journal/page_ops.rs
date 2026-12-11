use chrono::TimeZone;

use crate::core::document::PageKey;
use crate::core::journal::format_journal_display_name;

use super::super::executor::CommandExecutor;
use super::super::types::{CommandResult, EditorMode, InvalidationSet};

impl CommandExecutor {
    pub(in crate::core::commands) fn execute_open_today_journal(&mut self) -> CommandResult {
        let utc_now = (self.now_fn)();
        let local = utc_now.with_timezone(&self.journal_tz);
        let date = local.date_naive();
        self.open_or_create_journal_page(date)
    }

    pub(in crate::core::commands) fn execute_open_journal_date(
        &mut self,
        date: chrono::NaiveDate,
    ) -> CommandResult {
        // Use configured timezone at midnight to align with naming rules
        let midnight = date.and_hms_opt(0, 0, 0).unwrap();
        let dt = self
            .journal_tz
            .from_local_datetime(&midnight)
            .single()
            .expect("FixedOffset is unambiguous");
        let date = dt.date_naive();
        self.open_or_create_journal_page(date)
    }

    /// Helper to open/create a journal page by name, ensure one empty root block,
    /// and place cursor at start of the first block.
    /// Also updates view_mode to SinglePage for the opened page.
    pub(in crate::core::commands) fn open_or_create_journal_page(
        &mut self,
        date: chrono::NaiveDate,
    ) -> CommandResult {
        use crate::core::view_mode::ViewMode;
        // Capture the source mode for carry-over per
        // spec/20-editor-interaction.md §2.3.1 (c). OpenJournalDate /
        // OpenTodayJournal are generic navigation, not write shortcuts.
        let source_mode = self.editor_mode.clone();
        let page_name = crate::core::journal::format_journal_filename(date);
        let page_key = PageKey::from_name(&page_name);
        let materialised_page = self.document.get_page(&page_key).is_none();
        let page_key = self.ensure_journal_page(date);

        // Ensure at least one root block
        let materialised_root_block = self
            .document
            .get_page(&page_key)
            .is_some_and(|page| page.root_blocks.is_empty());
        if materialised_root_block {
            let block_id = self.document.create_block();
            if !self.document.add_root_block_to_page(&page_key, block_id) {
                return CommandResult::failure();
            }
        }

        // Position on first root block
        let first_block_id = match self
            .document
            .get_page(&page_key)
            .and_then(|p| p.root_blocks.first())
        {
            Some(id) => *id,
            None => return CommandResult::failure(),
        };

        // Push current view state to navigation history before switching (NH-3)
        let new_view_mode = ViewMode::single_page(page_key.clone());
        if self.view_mode != new_view_mode {
            self.push_to_navigation_history();
        }

        self.editor_mode = source_mode.carry_over_to(first_block_id);
        // Update view_mode to SinglePage for the opened page
        self.view_mode = new_view_mode;

        let mut invalidations = InvalidationSet::new();
        invalidations.add_viewport();

        CommandResult::success(invalidations)
            .with_shared_document_mutation(materialised_page || materialised_root_block)
    }

    pub(in crate::core::commands) fn ensure_journal_page(
        &mut self,
        date: chrono::NaiveDate,
    ) -> PageKey {
        use crate::core::config::AppConfig;
        use crate::core::journal::format_journal_filename;

        let page_name = format_journal_filename(date);
        let page_key = PageKey::from_name(&page_name);
        let config = AppConfig::default();
        let display_name =
            format_journal_display_name(date, &config.persistence.journal_title_template);
        self.document
            .get_or_create_page_with_key(page_key.clone(), display_name);
        page_key
    }

    /// Determine the current journal date based on the active block's page, if it is a journal page.
    /// Works in Edit mode (cursor), Select mode (selected block), and Visual mode (anchor).
    pub(in crate::core::commands) fn current_journal_date(&self) -> Option<chrono::NaiveDate> {
        let block_id = match &self.editor_mode {
            EditorMode::Edit { cursor, .. } => cursor.block_id,
            EditorMode::Select { selected_block, .. } => (*selected_block)?,
            EditorMode::Visual { anchor, .. } => anchor.block_id,
        };
        let page = self.document.find_page_of_block(&block_id)?;
        crate::core::view_mode::parse_journal_date(page.key.as_str())
    }

    pub(in crate::core::commands) fn execute_open_previous_day(&mut self) -> CommandResult {
        let base_date = self
            .current_journal_date()
            .unwrap_or_else(|| self.today_date());
        let prev = base_date - chrono::Duration::days(1);
        self.execute_open_journal_date(prev)
    }

    pub(in crate::core::commands) fn execute_open_next_day(&mut self) -> CommandResult {
        let base_date = self
            .current_journal_date()
            .unwrap_or_else(|| self.today_date());
        let next = base_date + chrono::Duration::days(1);
        self.execute_open_journal_date(next)
    }
}
