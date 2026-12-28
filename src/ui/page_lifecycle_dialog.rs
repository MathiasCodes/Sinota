use crate::core::document::{Document, PageKey};
use crate::core::move_to_workspace::RecursiveLinkedPageNode;
use crate::core::page_name_validation::{PageNameValidationError, validate_rename_target};
use crate::ui::text_input::SingleLineTextInputState;
use crate::ui::workspace_switcher::autocomplete_input_path;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenameDialogHint {
    EmptyName,
    ForbiddenCharacter { character: char },
    ReservedName { name: String },
    KeyCollision,
    RenameFailed,
}

#[derive(Debug, Clone, Default)]
pub struct RenamePageDialogState {
    open: bool,
    current_page_key: Option<PageKey>,
    pub current_display_name: String,
    input: SingleLineTextInputState,
    pub hint: Option<RenameDialogHint>,
    pub can_confirm: bool,
}

impl RenamePageDialogState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(
        &mut self,
        current_page_key: PageKey,
        current_display_name: String,
        document: &Document,
    ) {
        self.open = true;
        self.current_page_key = Some(current_page_key);
        self.current_display_name = current_display_name.clone();
        self.input.set_value(current_display_name);
        self.hint = None;
        self.can_confirm = false;
        self.revalidate(document);
    }

    pub fn close(&mut self) {
        self.open = false;
        self.current_page_key = None;
        self.current_display_name.clear();
        self.input.clear();
        self.hint = None;
        self.can_confirm = false;
    }

    pub fn insert_char(&mut self, c: char, document: &Document) {
        self.input.insert_char(c);
        self.revalidate(document);
    }

    pub fn backspace(&mut self, document: &Document) {
        self.input.backspace();
        self.revalidate(document);
    }

    pub fn delete(&mut self, document: &Document) {
        self.input.delete();
        self.revalidate(document);
    }

    pub fn move_input_left(&mut self) {
        self.input.move_left();
    }

    pub fn move_input_right(&mut self) {
        self.input.move_right();
    }

    pub fn move_input_home(&mut self) {
        self.input.move_home();
    }

    pub fn move_input_end(&mut self) {
        self.input.move_end();
    }

    pub fn input(&self) -> &str {
        self.input.value()
    }

    pub fn input_state(&self) -> &SingleLineTextInputState {
        &self.input
    }

    pub fn input_cursor(&self) -> usize {
        self.input.cursor()
    }

    pub fn set_input(&mut self, value: String, document: &Document) {
        self.input.set_value(value);
        self.revalidate(document);
    }

    pub fn mark_rename_failed(&mut self) {
        self.hint = Some(RenameDialogHint::RenameFailed);
    }

    pub fn current_key(&self) -> Option<&PageKey> {
        self.current_page_key.as_ref()
    }

    pub fn confirm_name(&self) -> Option<String> {
        if self.can_confirm {
            Some(self.input.value().to_string())
        } else {
            None
        }
    }

    fn revalidate(&mut self, document: &Document) {
        let Some(current_key) = self.current_page_key.as_ref() else {
            self.can_confirm = false;
            self.hint = Some(RenameDialogHint::RenameFailed);
            return;
        };

        match validate_rename_target(document, current_key, self.input.value()) {
            Ok(_) => {
                // Changing only the case keeps the key, but renames the page.
                self.can_confirm = self.input.value().trim() != self.current_display_name.trim();
                self.hint = None;
            }
            Err(PageNameValidationError::EmptyCanonicalName) => {
                self.can_confirm = false;
                self.hint = Some(RenameDialogHint::EmptyName);
            }
            Err(PageNameValidationError::ForbiddenCharacter { character }) => {
                self.can_confirm = false;
                self.hint = Some(RenameDialogHint::ForbiddenCharacter { character });
            }
            Err(PageNameValidationError::ReservedName { name }) => {
                self.can_confirm = false;
                self.hint = Some(RenameDialogHint::ReservedName { name });
            }
            Err(PageNameValidationError::CanonicalKeyCollision { .. }) => {
                self.can_confirm = false;
                self.hint = Some(RenameDialogHint::KeyCollision);
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DeletePageDialogState {
    open: bool,
    pub page_display_name: String,
    pub is_journal_page: bool,
    pub error: bool,
    /// Underlying cause of the failed delete, when known.
    pub error_cause: Option<String>,
    /// Whether the failure was a system-trash move (shows the `hard_delete` hint).
    pub error_trash_failed: bool,
}

impl DeletePageDialogState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self, page_display_name: String, is_journal_page: bool) {
        self.open = true;
        self.page_display_name = page_display_name;
        self.is_journal_page = is_journal_page;
        self.clear_error();
    }

    pub fn close(&mut self) {
        self.open = false;
        self.page_display_name.clear();
        self.is_journal_page = false;
        self.clear_error();
    }

    fn clear_error(&mut self) {
        self.error = false;
        self.error_cause = None;
        self.error_trash_failed = false;
    }

    pub fn mark_delete_failed(&mut self, cause: Option<String>, trash_failed: bool) {
        self.error = true;
        self.error_cause = cause;
        self.error_trash_failed = trash_failed;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MovePageToWorkspaceDialogHint {
    EmptyPath,
    SameWorkspace,
    DestinationExists,
    NewTargetNeedsCreationConfirmation,
    NewTargetCreationConfirmed,
    MoveFailed,
    /// The file of the named page was changed outside Sinota.
    SourceChanged(String),
    /// The target lies on a disconnected drive; the named folder is on it.
    TargetDisconnected(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MovePageToWorkspaceDialogFocus {
    #[default]
    PathInput,
    KeepPlaceholderToggle,
    LinkedPageTree,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovePageToWorkspaceDialogSubmission {
    pub target_workspace_path: PathBuf,
    pub target_workspace_creation_confirmed: bool,
    pub keep_placeholder_page: bool,
    pub linked_page_keys: Vec<PageKey>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovePageToWorkspaceLinkedPageRow {
    pub page_key: PageKey,
    pub display_name: String,
    pub depth: usize,
    pub selected: bool,
    pub available: bool,
    pub destination_collision: bool,
}

#[derive(Debug, Clone, Default)]
pub struct MovePageToWorkspaceDialogState {
    open: bool,
    pub page_display_name: String,
    current_workspace_dir: Option<PathBuf>,
    input: SingleLineTextInputState,
    pub keep_placeholder_page: bool,
    pub focus: MovePageToWorkspaceDialogFocus,
    pub hint: Option<MovePageToWorkspaceDialogHint>,
    pub can_confirm: bool,
    linked_page_rows: Vec<MovePageToWorkspaceLinkedPageRow>,
    active_linked_page_row: Option<usize>,
    linked_page_scroll_offset: usize,
    resolved_target_workspace: Option<PathBuf>,
    remembered_target_input: String,
    remembered_keep_placeholder_page: bool,
    replace_prefill_on_first_char: bool,
    creation_confirmed_target_workspace: Option<PathBuf>,
}

impl MovePageToWorkspaceDialogState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(
        &mut self,
        page_display_name: String,
        current_workspace_dir: PathBuf,
        pages_directory: &str,
        linked_page_tree: &[RecursiveLinkedPageNode],
    ) {
        self.open = true;
        self.page_display_name = page_display_name;
        self.current_workspace_dir = Some(current_workspace_dir);
        self.input.set_value(self.remembered_target_input.clone());
        self.keep_placeholder_page = self.remembered_keep_placeholder_page;
        self.focus = MovePageToWorkspaceDialogFocus::PathInput;
        self.linked_page_rows = flatten_recursive_linked_page_tree(linked_page_tree);
        self.active_linked_page_row = (!self.linked_page_rows.is_empty()).then_some(0);
        self.linked_page_scroll_offset = 0;
        self.replace_prefill_on_first_char = !self.input.is_empty();
        self.revalidate(pages_directory, &self.page_display_name.clone());
    }

    pub fn close(&mut self) {
        self.open = false;
        self.page_display_name.clear();
        self.current_workspace_dir = None;
        self.input.clear();
        self.keep_placeholder_page = false;
        self.focus = MovePageToWorkspaceDialogFocus::PathInput;
        self.hint = None;
        self.can_confirm = false;
        self.linked_page_rows.clear();
        self.active_linked_page_row = None;
        self.linked_page_scroll_offset = 0;
        self.resolved_target_workspace = None;
        self.replace_prefill_on_first_char = false;
        self.creation_confirmed_target_workspace = None;
    }

    pub fn insert_char(&mut self, c: char, pages_directory: &str, current_page_display_name: &str) {
        if self.replace_prefill_on_first_char {
            self.input.clear();
            self.replace_prefill_on_first_char = false;
        }
        self.input.insert_char(c);
        self.revalidate(pages_directory, current_page_display_name);
    }

    pub fn backspace(&mut self, pages_directory: &str, current_page_display_name: &str) {
        self.replace_prefill_on_first_char = false;
        self.input.backspace();
        self.revalidate(pages_directory, current_page_display_name);
    }

    pub fn delete(&mut self, pages_directory: &str, current_page_display_name: &str) {
        self.replace_prefill_on_first_char = false;
        self.input.delete();
        self.revalidate(pages_directory, current_page_display_name);
    }

    pub fn move_input_left(&mut self) {
        self.replace_prefill_on_first_char = false;
        self.input.move_left();
    }

    pub fn move_input_right(&mut self) {
        self.replace_prefill_on_first_char = false;
        self.input.move_right();
    }

    pub fn move_input_home(&mut self) {
        self.replace_prefill_on_first_char = false;
        self.input.move_home();
    }

    pub fn move_input_end(&mut self) {
        self.replace_prefill_on_first_char = false;
        self.input.move_end();
    }

    pub fn input(&self) -> &str {
        self.input.value()
    }

    pub fn input_state(&self) -> &SingleLineTextInputState {
        &self.input
    }

    pub fn input_cursor(&self) -> usize {
        self.input.cursor()
    }

    pub fn set_input(
        &mut self,
        value: String,
        pages_directory: &str,
        current_page_display_name: &str,
    ) {
        self.input.set_value(value);
        self.replace_prefill_on_first_char = false;
        self.revalidate(pages_directory, current_page_display_name);
    }

    pub fn toggle_keep_placeholder_page(&mut self) {
        self.keep_placeholder_page = !self.keep_placeholder_page;
        self.remembered_keep_placeholder_page = self.keep_placeholder_page;
    }

    pub fn move_focus_up(&mut self) {
        self.focus = match self.focus {
            MovePageToWorkspaceDialogFocus::PathInput => MovePageToWorkspaceDialogFocus::PathInput,
            MovePageToWorkspaceDialogFocus::KeepPlaceholderToggle => {
                MovePageToWorkspaceDialogFocus::PathInput
            }
            MovePageToWorkspaceDialogFocus::LinkedPageTree => {
                let active_row = self.active_linked_page_row.unwrap_or(0);
                if active_row == 0 {
                    MovePageToWorkspaceDialogFocus::KeepPlaceholderToggle
                } else {
                    self.active_linked_page_row = Some(active_row - 1);
                    MovePageToWorkspaceDialogFocus::LinkedPageTree
                }
            }
        };
    }

    pub fn move_focus_down(&mut self) {
        self.focus = match self.focus {
            MovePageToWorkspaceDialogFocus::PathInput => {
                MovePageToWorkspaceDialogFocus::KeepPlaceholderToggle
            }
            MovePageToWorkspaceDialogFocus::KeepPlaceholderToggle => {
                if self.linked_page_rows.is_empty() {
                    MovePageToWorkspaceDialogFocus::KeepPlaceholderToggle
                } else {
                    if self.active_linked_page_row.is_none() {
                        self.active_linked_page_row = Some(0);
                    }
                    MovePageToWorkspaceDialogFocus::LinkedPageTree
                }
            }
            MovePageToWorkspaceDialogFocus::LinkedPageTree => {
                if let Some(active_row) = self.active_linked_page_row
                    && active_row + 1 < self.linked_page_rows.len()
                {
                    self.active_linked_page_row = Some(active_row + 1);
                }
                MovePageToWorkspaceDialogFocus::LinkedPageTree
            }
        };
    }

    pub fn autocomplete_path(&mut self, pages_directory: &str, current_page_display_name: &str) {
        let Some(current_workspace_dir) = self.current_workspace_dir.as_ref() else {
            return;
        };
        let base_dir = current_workspace_dir
            .parent()
            .unwrap_or(current_workspace_dir.as_path());
        if let Some(updated) = autocomplete_input_path(self.input.value(), base_dir) {
            self.input.set_value(updated);
            self.replace_prefill_on_first_char = false;
            self.revalidate(pages_directory, current_page_display_name);
        }
    }

    /// Keep the dialog open after a failed move. `changed_page` is the page whose
    /// file was changed outside Sinota, if that was the cause.
    pub fn mark_move_failed(&mut self, changed_page: Option<String>) {
        self.hint = Some(match changed_page {
            Some(page) => MovePageToWorkspaceDialogHint::SourceChanged(page),
            None => MovePageToWorkspaceDialogHint::MoveFailed,
        });
    }

    /// Keep the dialog open after a move to a disconnected drive failed.
    pub fn mark_move_target_disconnected(&mut self, folder: String) {
        self.hint = Some(MovePageToWorkspaceDialogHint::TargetDisconnected(folder));
    }

    pub fn confirm_submission(&mut self) -> Option<MovePageToWorkspaceDialogSubmission> {
        if self.can_confirm {
            let target_workspace_path = self.resolved_target_workspace.clone()?;
            let target_workspace_exists = target_workspace_path.exists();
            let target_workspace_creation_confirmed = target_workspace_exists
                || self.creation_confirmed_target_workspace.as_ref()
                    == Some(&target_workspace_path);

            if !target_workspace_creation_confirmed {
                self.creation_confirmed_target_workspace = Some(target_workspace_path);
                self.hint = Some(MovePageToWorkspaceDialogHint::NewTargetCreationConfirmed);
                return None;
            }

            Some(MovePageToWorkspaceDialogSubmission {
                target_workspace_path,
                target_workspace_creation_confirmed,
                keep_placeholder_page: self.keep_placeholder_page,
                linked_page_keys: self.selected_linked_page_keys(),
            })
        } else {
            None
        }
    }

    pub fn remember_confirmed_target(&mut self) {
        self.remembered_target_input = self.input.value().to_string();
    }

    pub fn linked_page_rows(&self) -> &[MovePageToWorkspaceLinkedPageRow] {
        &self.linked_page_rows
    }

    pub fn active_linked_page_row(&self) -> Option<usize> {
        self.active_linked_page_row
    }

    pub fn linked_page_scroll_offset(&self) -> usize {
        self.linked_page_scroll_offset
    }

    pub fn move_active_linked_page_selection(&mut self, delta: isize) {
        let row_count = self.linked_page_rows.len();
        if row_count == 0 {
            self.active_linked_page_row = None;
            return;
        }

        let current = self.active_linked_page_row.unwrap_or(0);
        let new_index = current
            .saturating_add_signed(delta)
            .min(row_count.saturating_sub(1));
        self.active_linked_page_row = Some(new_index);
    }

    pub fn effective_linked_page_scroll_offset(&self, viewport_rows: usize) -> usize {
        effective_linked_page_scroll_offset(
            self.linked_page_rows.len(),
            self.active_linked_page_row,
            self.linked_page_scroll_offset,
            viewport_rows,
        )
    }

    pub fn toggle_active_linked_page_selection(&mut self) {
        let Some(active_row) = self.active_linked_page_row else {
            return;
        };

        let Some(row) = self.linked_page_rows.get_mut(active_row) else {
            return;
        };

        if row.available {
            row.selected = !row.selected;
        }
    }

    pub fn select_all_linked_pages(&mut self) {
        for row in &mut self.linked_page_rows {
            row.selected = row.available;
        }
    }

    pub fn deselect_all_linked_pages(&mut self) {
        for row in &mut self.linked_page_rows {
            row.selected = false;
        }
    }

    pub fn selected_linked_page_keys(&self) -> Vec<PageKey> {
        self.linked_page_rows
            .iter()
            .filter(|row| row.selected && row.available)
            .map(|row| row.page_key.clone())
            .collect()
    }

    fn revalidate(&mut self, pages_directory: &str, current_page_display_name: &str) {
        let Some(current_workspace_dir) = self.current_workspace_dir.as_ref() else {
            self.can_confirm = false;
            self.hint = Some(MovePageToWorkspaceDialogHint::MoveFailed);
            self.resolved_target_workspace = None;
            return;
        };

        let Some(target_workspace) =
            resolve_move_target_workspace_path(self.input.value(), current_workspace_dir)
        else {
            self.clear_linked_page_destination_collisions();
            self.can_confirm = false;
            self.hint = Some(MovePageToWorkspaceDialogHint::EmptyPath);
            self.resolved_target_workspace = None;
            self.creation_confirmed_target_workspace = None;
            return;
        };

        if self.creation_confirmed_target_workspace.as_ref() != Some(&target_workspace) {
            self.creation_confirmed_target_workspace = None;
        }

        if normalize_components(target_workspace.clone())
            == normalize_components(current_workspace_dir.clone())
        {
            self.clear_linked_page_destination_collisions();
            self.can_confirm = false;
            self.hint = Some(MovePageToWorkspaceDialogHint::SameWorkspace);
            self.resolved_target_workspace = None;
            self.creation_confirmed_target_workspace = None;
            return;
        }

        let destination_file =
            target_workspace
                .join(pages_directory)
                .join(crate::core::persistence::page_filename(
                    current_page_display_name,
                ));
        self.recompute_linked_page_destination_collisions(&target_workspace, pages_directory);
        if destination_file.exists() {
            self.can_confirm = false;
            self.hint = Some(MovePageToWorkspaceDialogHint::DestinationExists);
            self.resolved_target_workspace = None;
            self.creation_confirmed_target_workspace = None;
            return;
        }

        self.can_confirm = true;
        self.hint = if target_workspace.exists() {
            None
        } else if self.creation_confirmed_target_workspace.as_ref() == Some(&target_workspace) {
            Some(MovePageToWorkspaceDialogHint::NewTargetCreationConfirmed)
        } else {
            Some(MovePageToWorkspaceDialogHint::NewTargetNeedsCreationConfirmation)
        };
        self.resolved_target_workspace = Some(target_workspace);
    }

    fn clear_linked_page_destination_collisions(&mut self) {
        for row in &mut self.linked_page_rows {
            row.available = true;
            row.destination_collision = false;
        }
    }

    fn recompute_linked_page_destination_collisions(
        &mut self,
        target_workspace: &Path,
        pages_directory: &str,
    ) {
        for row in &mut self.linked_page_rows {
            let destination_file = target_workspace
                .join(pages_directory)
                .join(crate::core::persistence::page_filename(&row.display_name));
            row.destination_collision = destination_file.exists();
            row.available = !row.destination_collision;
            if row.destination_collision {
                row.selected = false;
            }
        }
    }
}

fn flatten_recursive_linked_page_tree(
    linked_page_tree: &[RecursiveLinkedPageNode],
) -> Vec<MovePageToWorkspaceLinkedPageRow> {
    let mut rows = Vec::new();
    for node in linked_page_tree {
        flatten_recursive_linked_page_node(node, 0, &mut rows);
    }
    rows
}

fn flatten_recursive_linked_page_node(
    node: &RecursiveLinkedPageNode,
    depth: usize,
    rows: &mut Vec<MovePageToWorkspaceLinkedPageRow>,
) {
    rows.push(MovePageToWorkspaceLinkedPageRow {
        page_key: node.page_key.clone(),
        display_name: node.display_name.clone(),
        depth,
        selected: true,
        available: true,
        destination_collision: false,
    });

    for child in &node.children {
        flatten_recursive_linked_page_node(child, depth + 1, rows);
    }
}

fn effective_linked_page_scroll_offset(
    total_rows: usize,
    active_row: Option<usize>,
    current_offset: usize,
    viewport_rows: usize,
) -> usize {
    if total_rows == 0 || viewport_rows == 0 {
        return 0;
    }

    let visible_rows = viewport_rows.min(total_rows);
    let max_offset = total_rows.saturating_sub(visible_rows);
    let mut offset = current_offset.min(max_offset);

    if let Some(active_row) = active_row {
        let clamped_active = active_row.min(total_rows.saturating_sub(1));
        if clamped_active < offset {
            offset = clamped_active;
        } else {
            let viewport_end = offset.saturating_add(visible_rows);
            if clamped_active >= viewport_end {
                offset = clamped_active + 1 - visible_rows;
            }
        }
    }

    offset.min(max_offset)
}

pub fn resolve_move_target_workspace_path(
    input: &str,
    current_workspace_dir: &Path,
) -> Option<PathBuf> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    let expanded = expand_env_vars_for_dialog(trimmed);
    let expanded = expand_home_shorthand(&expanded);
    let candidate = PathBuf::from(expanded);
    let base_dir = current_workspace_dir
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| current_workspace_dir.to_path_buf());

    let resolved = if candidate.is_relative() {
        base_dir.join(candidate)
    } else {
        candidate
    };

    Some(normalize_components(resolved))
}

fn expand_env_vars_for_dialog(path: &str) -> String {
    crate::core::config::expand_env_vars(path)
}

fn expand_home_shorthand(path: &str) -> String {
    #[cfg(not(target_os = "windows"))]
    {
        if path == "~" {
            if let Ok(home) = std::env::var("HOME") {
                return home;
            }
        } else if let Some(suffix) = path.strip_prefix("~/")
            && let Ok(home) = std::env::var("HOME")
        {
            return PathBuf::from(home)
                .join(suffix)
                .to_string_lossy()
                .into_owned();
        }
    }

    path.to_string()
}

fn normalize_components(path: PathBuf) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(_) => normalized.push(component.as_os_str()),
        }
    }
    normalized
}
