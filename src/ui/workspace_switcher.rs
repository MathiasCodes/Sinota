use std::fs;
use std::path::{Path, PathBuf};

use crate::core::config::AppConfig;
use crate::core::persistence::holds_page_file;
use crate::core::workspace_format::check_marker;
use crate::core::workspace_state::normalize_workspace_path;
use crate::ui::text_input::SingleLineTextInputState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceSwitcherFocus {
    RecentList,
    PathInput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceSwitcherOpenMode {
    Standard,
    StartupSelection,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceSwitchSubmit {
    Switch(PathBuf),
    AwaitingConfirmation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceConfirmation {
    /// An unknown, non-empty directory which does not look like a workspace.
    NonEmptyDirectory,
    /// A known workspace without page files, probably on a disconnected drive.
    MissingWorkspace,
}

#[derive(Debug, Clone)]
struct PendingDirectoryConfirmation {
    path: PathBuf,
    kind: WorkspaceConfirmation,
}

#[derive(Debug, Clone)]
pub struct WorkspaceSwitcherState {
    open: bool,
    pub recent: Vec<PathBuf>,
    pub selected: usize,
    input: SingleLineTextInputState,
    pub focus: WorkspaceSwitcherFocus,
    pub error: Option<String>,
    open_mode: WorkspaceSwitcherOpenMode,
    pending_confirmation: Option<PendingDirectoryConfirmation>,
}

impl Default for WorkspaceSwitcherState {
    fn default() -> Self {
        Self {
            open: false,
            recent: Vec::new(),
            selected: 0,
            input: SingleLineTextInputState::new(),
            focus: WorkspaceSwitcherFocus::RecentList,
            error: None,
            open_mode: WorkspaceSwitcherOpenMode::Standard,
            pending_confirmation: None,
        }
    }
}

impl WorkspaceSwitcherState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self, recent: Vec<PathBuf>) {
        self.open_with_mode(recent, WorkspaceSwitcherOpenMode::Standard);
    }

    pub fn open_for_startup(&mut self, recent: Vec<PathBuf>) {
        self.open_with_mode(recent, WorkspaceSwitcherOpenMode::StartupSelection);
    }

    pub fn is_confirmation_open(&self) -> bool {
        self.pending_confirmation.is_some()
    }

    pub fn is_startup_selection(&self) -> bool {
        matches!(self.open_mode, WorkspaceSwitcherOpenMode::StartupSelection)
    }

    pub fn confirmation_path(&self) -> Option<&Path> {
        self.pending_confirmation
            .as_ref()
            .map(|state| state.path.as_path())
    }

    pub fn confirmation(&self) -> Option<WorkspaceConfirmation> {
        self.pending_confirmation.as_ref().map(|state| state.kind)
    }

    /// Ask before the known workspace at `path`, which holds no page file, is
    /// created anew.
    pub fn ask_for_missing_workspace(&mut self, path: PathBuf) {
        self.ask(path, WorkspaceConfirmation::MissingWorkspace);
    }

    fn ask(&mut self, path: PathBuf, kind: WorkspaceConfirmation) {
        self.pending_confirmation = Some(PendingDirectoryConfirmation { path, kind });
        self.error = None;
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn set_error(&mut self, error: String) {
        self.error = Some(error);
    }

    pub fn clear_error(&mut self) {
        self.error = None;
    }

    pub fn confirm_pending_switch(&mut self) -> Option<PathBuf> {
        self.pending_confirmation.take().map(|state| state.path)
    }

    pub fn cancel_confirmation(&mut self) {
        self.pending_confirmation = None;
    }

    fn open_with_mode(&mut self, recent: Vec<PathBuf>, open_mode: WorkspaceSwitcherOpenMode) {
        self.open = true;
        self.recent = recent;
        self.selected = 0;
        self.input.clear();
        self.focus = match open_mode {
            WorkspaceSwitcherOpenMode::Standard if !self.recent.is_empty() => {
                WorkspaceSwitcherFocus::RecentList
            }
            WorkspaceSwitcherOpenMode::Standard | WorkspaceSwitcherOpenMode::StartupSelection => {
                WorkspaceSwitcherFocus::PathInput
            }
        };
        self.error = None;
        self.open_mode = open_mode;
        self.pending_confirmation = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.error = None;
        self.pending_confirmation = None;
    }

    pub fn move_selection(&mut self, delta: isize) {
        if self.recent.is_empty() {
            return;
        }
        let len = self.recent.len() as isize;
        let next = (self.selected as isize + delta).clamp(0, len - 1);
        self.selected = next as usize;
    }

    pub fn selected_recent_path(&self) -> Option<&Path> {
        self.recent.get(self.selected).map(PathBuf::as_path)
    }

    pub fn sync_recent(&mut self, recent: Vec<PathBuf>) {
        self.recent = recent;
        if self.recent.is_empty() {
            self.selected = 0;
            if matches!(self.focus, WorkspaceSwitcherFocus::RecentList) {
                self.focus = WorkspaceSwitcherFocus::PathInput;
            }
        } else {
            self.selected = self.selected.min(self.recent.len() - 1);
        }
        self.error = None;
    }

    pub fn set_focus(&mut self, focus: WorkspaceSwitcherFocus) {
        self.focus = focus;
    }

    pub fn move_focus_up(&mut self) {
        match self.focus {
            WorkspaceSwitcherFocus::RecentList => self.move_selection(-1),
            WorkspaceSwitcherFocus::PathInput => {
                if !self.recent.is_empty() {
                    self.focus = WorkspaceSwitcherFocus::RecentList;
                }
            }
        }
    }

    pub fn move_focus_down(&mut self) {
        match self.focus {
            WorkspaceSwitcherFocus::RecentList => {
                if self.recent.is_empty() || self.selected + 1 >= self.recent.len() {
                    self.focus = WorkspaceSwitcherFocus::PathInput;
                } else {
                    self.move_selection(1);
                }
            }
            WorkspaceSwitcherFocus::PathInput => {}
        }
    }

    pub fn insert_char(&mut self, c: char) {
        self.input.insert_char(c);
        self.error = None;
        self.pending_confirmation = None;
    }

    pub fn backspace(&mut self) {
        if self.input.backspace() {
            self.error = None;
            self.pending_confirmation = None;
        }
    }

    pub fn delete(&mut self) {
        if self.input.delete() {
            self.error = None;
            self.pending_confirmation = None;
        }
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

    pub fn set_input(&mut self, input: String) {
        self.input.set_value(input);
        self.error = None;
        self.pending_confirmation = None;
    }

    pub fn autocomplete(&mut self) {
        if let Some(updated) = autocomplete_input_path(self.input.value(), Path::new(".")) {
            self.input.set_value(updated);
            self.error = None;
            self.pending_confirmation = None;
        }
    }

    pub fn submit(
        &mut self,
        config: &AppConfig,
        last_opened: Option<&Path>,
    ) -> Option<WorkspaceSwitchSubmit> {
        match self.focus {
            WorkspaceSwitcherFocus::RecentList => {
                let path = self.recent.get(self.selected).cloned()?;
                Some(if lacks_page_files(&path, config) {
                    self.ask_for_missing_workspace(path);
                    WorkspaceSwitchSubmit::AwaitingConfirmation
                } else {
                    WorkspaceSwitchSubmit::Switch(path)
                })
            }
            WorkspaceSwitcherFocus::PathInput => {
                let trimmed = self.input.value().trim();
                if trimmed.is_empty() {
                    self.error = Some(rust_i18n::t!("errors.path_required").to_string());
                    return None;
                }
                let normalized = normalize_workspace_path(Path::new(trimmed));
                let known = self
                    .recent
                    .iter()
                    .map(PathBuf::as_path)
                    .chain(last_opened)
                    .any(|path| normalize_workspace_path(path) == normalized);
                let question = if known && lacks_page_files(&normalized, config) {
                    Some(WorkspaceConfirmation::MissingWorkspace)
                } else if requires_directory_confirmation(&normalized, config) {
                    Some(WorkspaceConfirmation::NonEmptyDirectory)
                } else {
                    None
                };
                Some(match question {
                    Some(kind) => {
                        self.ask(normalized, kind);
                        WorkspaceSwitchSubmit::AwaitingConfirmation
                    }
                    None => {
                        self.pending_confirmation = None;
                        self.error = None;
                        WorkspaceSwitchSubmit::Switch(normalized)
                    }
                })
            }
        }
    }
}

/// Whether opening `path`, a known workspace, would create it anew. A refused
/// format marker comes first: the switch itself reports it.
fn lacks_page_files(path: &Path, config: &AppConfig) -> bool {
    check_marker(path).is_none() && !holds_page_file(path, &config.persistence)
}

pub fn requires_directory_confirmation(path: &Path, config: &AppConfig) -> bool {
    if !path.exists() || !path.is_dir() {
        return false;
    }

    let Ok(mut entries) = fs::read_dir(path) else {
        return false;
    };

    if entries.next().is_none() {
        return false;
    }

    !looks_like_sinota_workspace(path, config)
}

pub fn looks_like_sinota_workspace(path: &Path, config: &AppConfig) -> bool {
    path.join(".sinota").is_dir()
        || path.join(&config.persistence.journal_directory).is_dir()
        || path.join(&config.persistence.pages_directory).is_dir()
}

pub fn autocomplete_input_path(input: &str, base_dir: &Path) -> Option<String> {
    let trimmed = input.trim_end();
    if trimmed.is_empty() {
        return None;
    }

    let separators = ['/', '\\'];
    let (dir_part, prefix) = if let Some(index) = trimmed.rfind(|c| separators.contains(&c)) {
        trimmed.split_at(index + 1)
    } else {
        ("", trimmed)
    };

    let autocomplete_dir = resolve_autocomplete_dir(dir_part, base_dir)?;
    let entries = fs::read_dir(&autocomplete_dir).ok()?;

    let mut matches: Vec<String> = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            entry
                .file_name()
                .to_str()
                .map(|name| (entry.path(), name.to_string()))
        })
        .filter(|(_, name)| name.starts_with(prefix))
        .map(|(path, name)| {
            if path.is_dir() {
                format!("{}{}", name, std::path::MAIN_SEPARATOR)
            } else {
                name
            }
        })
        .collect();

    if matches.is_empty() {
        return None;
    }

    matches.sort();

    let next = if matches.len() == 1 {
        matches[0].clone()
    } else {
        let common = common_prefix(&matches);
        if common.len() > prefix.len() {
            common
        } else {
            return None;
        }
    };

    Some(format!("{}{}", dir_part, next))
}

fn resolve_autocomplete_dir(dir_part: &str, base_dir: &Path) -> Option<PathBuf> {
    if dir_part.is_empty() {
        return Some(base_dir.to_path_buf());
    }

    #[cfg(not(target_os = "windows"))]
    {
        if dir_part == "~/" {
            return std::env::var("HOME").ok().map(PathBuf::from);
        }

        if let Some(suffix) = dir_part.strip_prefix("~/") {
            return std::env::var("HOME")
                .ok()
                .map(PathBuf::from)
                .map(|home| home.join(suffix));
        }
    }

    let path = PathBuf::from(dir_part);
    if path.is_absolute() {
        Some(path)
    } else {
        Some(base_dir.join(path))
    }
}

fn common_prefix(items: &[String]) -> String {
    if items.is_empty() {
        return String::new();
    }
    let mut prefix = items[0].clone();
    for item in items.iter().skip(1) {
        while !item.starts_with(&prefix) {
            prefix.pop();
            if prefix.is_empty() {
                return String::new();
            }
        }
    }
    prefix
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(target_os = "windows"))]
    use crate::core::env_test_support::EnvGuard;
    use tempfile::tempdir;

    fn test_config() -> AppConfig {
        AppConfig::default()
    }

    #[test]
    fn standard_open_prefers_recent_list_when_recent_workspaces_exist() {
        let mut state = WorkspaceSwitcherState::new();
        state.open(vec![PathBuf::from("/tmp/workspace")]);
        assert_eq!(state.focus, WorkspaceSwitcherFocus::RecentList);
    }

    #[test]
    fn startup_open_prefers_path_input_even_when_recent_workspaces_exist() {
        let mut state = WorkspaceSwitcherState::new();
        state.open_for_startup(vec![PathBuf::from("/tmp/workspace")]);
        assert_eq!(state.focus, WorkspaceSwitcherFocus::PathInput);
    }

    #[test]
    fn submit_requests_confirmation_for_existing_non_empty_non_workspace_directory() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("notes.txt"), "hello").unwrap();

        let mut state = WorkspaceSwitcherState::new();
        state.open(Vec::new());
        state.set_input(dir.path().display().to_string());

        let submit = state.submit(&test_config(), None);

        assert_eq!(submit, Some(WorkspaceSwitchSubmit::AwaitingConfirmation));
        assert_eq!(
            state.confirmation(),
            Some(WorkspaceConfirmation::NonEmptyDirectory)
        );
    }

    fn submit_recent(path: &Path) -> WorkspaceSwitcherState {
        let mut state = WorkspaceSwitcherState::new();
        state.open(vec![path.to_path_buf()]);
        state.submit(&test_config(), None);
        state
    }

    fn assert_asks_for_missing(state: &WorkspaceSwitcherState, path: &Path) {
        assert_eq!(
            state.confirmation(),
            Some(WorkspaceConfirmation::MissingWorkspace)
        );
        assert_eq!(state.confirmation_path(), Some(path));
    }

    #[test]
    fn a_recent_item_without_page_files_asks_and_creates_nothing() {
        let dir = tempdir().unwrap();
        let missing = dir.path().join("missing");

        assert_asks_for_missing(&submit_recent(&missing), &missing);
        assert!(!missing.exists());

        // Empty folders of an earlier start, and files which loading skips.
        for folder in ["pages", "journals/2026", ".sinota"] {
            std::fs::create_dir_all(dir.path().join(folder)).unwrap();
        }
        std::fs::write(dir.path().join("journals/notes.md"), "- a\n").unwrap();
        std::fs::write(dir.path().join("pages/notes.txt"), "a").unwrap();
        std::fs::write(dir.path().join(".gitignore"), "ignored.md\n").unwrap();
        std::fs::write(dir.path().join("pages/ignored.md"), "- a\n").unwrap();

        assert_asks_for_missing(&submit_recent(dir.path()), dir.path());

        // The configured pages directory counts instead of `pages/`.
        let mut config = test_config();
        config.persistence.pages_directory = "notes".to_string();
        assert!(!holds_page_file(dir.path(), &config.persistence));
        std::fs::create_dir(dir.path().join("notes")).unwrap();
        std::fs::write(dir.path().join("notes/a.md"), "- a\n").unwrap();
        assert!(holds_page_file(dir.path(), &config.persistence));
        assert!(!holds_page_file(dir.path(), &test_config().persistence));
    }

    #[test]
    fn a_recent_item_with_a_page_file_opens_without_asking() {
        for file in [
            "pages/a.md",
            "a.md",
            "journals/2026_12_28.md",
            "journals/2026/2026_12_28.md",
        ] {
            let dir = tempdir().unwrap();
            let path = dir.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "- a\n").unwrap();

            assert!(!submit_recent(dir.path()).is_confirmation_open(), "{file}");
        }
    }

    #[test]
    fn a_refused_marker_comes_before_the_question() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".sinota")).unwrap();
        std::fs::write(
            crate::core::workspace_format::marker_path(dir.path()),
            "format_version = 2\n",
        )
        .unwrap();

        assert!(!submit_recent(dir.path()).is_confirmation_open());
    }

    #[test]
    fn a_known_path_in_the_input_without_page_files_asks() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("workspace");

        for (recent, last_opened) in [
            (vec![target.clone()], None),
            (Vec::new(), Some(target.as_path())),
        ] {
            let mut state = WorkspaceSwitcherState::new();
            state.open(recent);
            state.set_focus(WorkspaceSwitcherFocus::PathInput);
            state.set_input(target.display().to_string());

            let submit = state.submit(&test_config(), last_opened);

            assert_eq!(submit, Some(WorkspaceSwitchSubmit::AwaitingConfirmation));
            assert_asks_for_missing(&state, &target);
            state.cancel_confirmation();
            assert_eq!(state.input(), target.display().to_string());
        }
    }

    #[test]
    fn submit_skips_confirmation_for_existing_workspace_directory() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".sinota")).unwrap();
        std::fs::write(dir.path().join("notes.txt"), "hello").unwrap();

        let mut state = WorkspaceSwitcherState::new();
        state.open(Vec::new());
        state.set_input(dir.path().display().to_string());

        let submit = state.submit(&test_config(), None);

        assert_eq!(
            submit,
            Some(WorkspaceSwitchSubmit::Switch(dir.path().to_path_buf()))
        );
        assert!(!state.is_confirmation_open());
    }

    #[test]
    fn submit_skips_confirmation_for_missing_directory() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("new-workspace");

        let mut state = WorkspaceSwitcherState::new();
        state.open(Vec::new());
        state.set_input(target.display().to_string());

        let submit = state.submit(&test_config(), None);

        assert_eq!(submit, Some(WorkspaceSwitchSubmit::Switch(target)));
        assert!(!state.is_confirmation_open());
    }

    #[test]
    fn sync_recent_moves_focus_to_path_input_when_list_becomes_empty() {
        let mut state = WorkspaceSwitcherState::new();
        state.open(vec![PathBuf::from("/tmp/workspace")]);

        state.sync_recent(Vec::new());

        assert!(state.recent.is_empty());
        assert_eq!(state.selected, 0);
        assert_eq!(state.focus, WorkspaceSwitcherFocus::PathInput);
    }

    #[test]
    fn sync_recent_clamps_selection_when_last_entry_is_removed() {
        let mut state = WorkspaceSwitcherState::new();
        state.open(vec![
            PathBuf::from("/tmp/alpha"),
            PathBuf::from("/tmp/beta"),
        ]);
        state.selected = 1;

        state.sync_recent(vec![PathBuf::from("/tmp/alpha")]);

        assert_eq!(state.selected, 0);
        assert_eq!(state.focus, WorkspaceSwitcherFocus::RecentList);
        assert_eq!(state.selected_recent_path(), Some(Path::new("/tmp/alpha")));
    }

    #[test]
    fn move_focus_down_traverses_recent_list_before_path_input() {
        let mut state = WorkspaceSwitcherState::new();
        state.open(vec![
            PathBuf::from("/tmp/alpha"),
            PathBuf::from("/tmp/beta"),
        ]);

        state.move_focus_down();
        assert_eq!(state.focus, WorkspaceSwitcherFocus::RecentList);
        assert_eq!(state.selected, 1);

        state.move_focus_down();
        assert_eq!(state.focus, WorkspaceSwitcherFocus::PathInput);
        assert_eq!(state.selected, 1);
    }

    #[test]
    fn move_focus_up_returns_to_recent_list_when_available() {
        let mut state = WorkspaceSwitcherState::new();
        state.open(vec![PathBuf::from("/tmp/alpha")]);
        state.set_focus(WorkspaceSwitcherFocus::PathInput);

        state.move_focus_up();

        assert_eq!(state.focus, WorkspaceSwitcherFocus::RecentList);
        assert_eq!(state.selected, 0);
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn autocomplete_path_expands_home_shorthand() {
        let home_dir = tempdir().unwrap();
        let _env_guard = EnvGuard::set([("HOME", home_dir.path())]);

        let temp_dir = tempfile::tempdir_in(home_dir.path()).unwrap();
        let temp_name = temp_dir.path().file_name().unwrap().to_string_lossy();
        let workspace_dir = temp_dir.path().join("workspace-autocomplete-target");
        std::fs::create_dir_all(&workspace_dir).unwrap();

        let input = format!("~/{temp_name}/work");
        let completed = autocomplete_input_path(&input, Path::new("."))
            .expect("autocomplete should resolve ~/ path");

        assert_eq!(
            completed,
            format!("~/{temp_name}/workspace-autocomplete-target/")
        );
    }
}
