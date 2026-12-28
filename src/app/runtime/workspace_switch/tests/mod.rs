use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::*;

pub(super) struct SwitchContext {
    pub(super) config: AppConfig,
    pub(super) workspace_state: WorkspaceState,
    pub(super) workspace_state_dir: tempfile::TempDir,
    pub(super) workspace_state_path: PathBuf,
    pub(super) workspace_dir: PathBuf,
    pub(super) git_worker: Option<GitWorker>,
    pub(super) link_index: Rc<RefCell<LinkIndex>>,
    pub(super) executor: CommandExecutor,
    pub(super) runtime_state: AppRuntimeState,
    pub(super) quick_open: QuickOpenState,
    pub(super) command_list: CommandListState,
    pub(super) workspace_switcher: WorkspaceSwitcherState,
    pub(super) rename_page_dialog: crate::ui::page_lifecycle_dialog::RenamePageDialogState,
    pub(super) delete_page_dialog: crate::ui::page_lifecycle_dialog::DeletePageDialogState,
    pub(super) move_page_dialog: crate::ui::page_lifecycle_dialog::MovePageToWorkspaceDialogState,
    pub(super) autocomplete_ui: PageLinkAutocompleteUiState,
}

impl SwitchContext {
    pub(super) fn new(workspace_dir: &Path, mut config: AppConfig) -> Self {
        config.reload.enabled = false;
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), workspace_dir, &executor);
        let workspace_state_dir = tempfile::tempdir().unwrap();
        let workspace_state_path = workspace_state_dir.path().join("workspaces.toml");
        Self {
            config,
            workspace_state: WorkspaceState::default(),
            workspace_state_dir,
            workspace_state_path,
            workspace_dir: workspace_dir.to_path_buf(),
            git_worker: None,
            link_index,
            executor,
            runtime_state,
            quick_open: QuickOpenState::default(),
            command_list: CommandListState::new(),
            workspace_switcher: WorkspaceSwitcherState::new(),
            rename_page_dialog: crate::ui::page_lifecycle_dialog::RenamePageDialogState::new(),
            delete_page_dialog: crate::ui::page_lifecycle_dialog::DeletePageDialogState::new(),
            move_page_dialog: crate::ui::page_lifecycle_dialog::MovePageToWorkspaceDialogState::new(
            ),
            autocomplete_ui: PageLinkAutocompleteUiState::new(),
        }
    }

    pub(super) fn switch_to(&mut self, target: &Path) {
        let mut pending_workspace_switch = Some(target.to_path_buf());
        process_pending_workspace_switch(
            &mut pending_workspace_switch,
            &self.config,
            &mut self.workspace_state,
            &self.workspace_state_path,
            &mut self.workspace_dir,
            &mut self.git_worker,
            80,
            &mut self.link_index,
            &mut self.executor,
            &mut self.runtime_state,
            WorkspaceUiState {
                quick_open: &mut self.quick_open,
                command_list: &mut self.command_list,
                workspace_switcher: &mut self.workspace_switcher,
                rename_page_dialog: &mut self.rename_page_dialog,
                delete_page_dialog: &mut self.delete_page_dialog,
                move_page_dialog: &mut self.move_page_dialog,
                autocomplete_ui: &mut self.autocomplete_ui,
            },
        );
    }
}

impl Drop for SwitchContext {
    fn drop(&mut self) {
        if let Some(worker) = self.git_worker.take() {
            worker.shutdown();
        }
    }
}

mod aborted_switch_conflict_tests;
mod disconnected_target_tests;
mod failed_page_tests;
mod format_marker_tests;
mod lifecycle_tests;
mod recovered_new_page_tests;
mod recovered_page_tests;
mod recovery_fallback_switch_tests;
mod unreadable_folder_switch_tests;
mod workspace_open_consistency_tests;
