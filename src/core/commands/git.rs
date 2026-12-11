// Git command implementations (Initiative 48)
//
// This module implements Git commands that can be executed from ordinary editor surfaces.
// All Git operations run in background threads to avoid blocking the UI.
//
// Note: Git commands return success for the runtime to start Git work.
// The actual Git operations are handled in main.rs where workspace_dir,
// config, and git_worker are available.

use super::{CommandExecutor, CommandResult, InvalidationSet};

impl CommandExecutor {
    /// Execute GitCommit command (GIT-8)
    ///
    /// The actual commit & push operation is handled in main.rs.
    pub(super) fn execute_git_commit(&mut self) -> CommandResult {
        // Return success - main.rs will handle the actual commit & push
        CommandResult::success(InvalidationSet::new())
    }

    /// Execute GitPullRebase command (GIT-10)
    ///
    /// The actual pull rebase operation is handled in main.rs.
    pub(super) fn execute_git_pull_rebase(&mut self) -> CommandResult {
        // Return success - main.rs will handle the actual pull rebase
        CommandResult::success(InvalidationSet::new())
    }

    /// Execute GitFetch command (GIT-11)
    ///
    /// The actual fetch operation is handled in main.rs.
    pub(super) fn execute_git_fetch(&mut self) -> CommandResult {
        // Return success - main.rs will handle the actual fetch
        CommandResult::success(InvalidationSet::new())
    }
}
