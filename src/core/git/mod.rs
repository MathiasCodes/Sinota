// Git integration module
//
// This module provides Git repository detection, status computation,
// and basic Git operations (commit, push, pull, fetch).

mod absent;
mod commands;
mod gitignore;
mod repository;
mod stash;
mod status;
mod worker;

#[cfg(test)]
mod gitignore_tests;
#[cfg(test)]
mod root_tests;
#[cfg(test)]
mod stash_tests;
#[cfg(all(test, unix))]
mod unreadable_tests;
#[cfg(test)]
mod worker_tests;

// This facade intentionally exposes command APIs for callers outside this module.
#[allow(unused_imports)]
pub use commands::{
    GitBatchStartOutcome, execute_commit, execute_commit_with_timeout,
    execute_commit_with_timeout_outcome, execute_fetch, execute_fetch_with_timeout,
    execute_fetch_with_timeout_outcome, execute_pull_rebase, execute_pull_rebase_with_timeout,
    execute_pull_rebase_with_timeout_outcome, startup_pull_rebase_batch,
    startup_pull_rebase_batch_for_roots_with_timeout, startup_pull_rebase_batch_with_timeout,
};
pub use gitignore::ensure_gitignore;
pub use repository::{
    GitRoot, detect_repository, discover_participating_git_roots,
    discover_participating_git_roots_from_mounts,
};
#[allow(unused_imports)]
pub use stash::{
    discover_retained_sinota_auto_stashes, discover_retained_sinota_auto_stashes_for_roots,
};
#[allow(unused_imports)]
pub use status::RetainedAutoStash;
pub use status::{
    GitBatchAggregate, GitError, GitOperation, GitOperationError, GitRootOperationResultKind,
    GitStatus, RepositoryConflictState, check_index_conflicts, check_repository_state,
    compute_status_for_content_root,
};
pub use worker::GitWorker;
