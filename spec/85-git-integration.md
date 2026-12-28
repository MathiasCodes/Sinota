# Git Integration

## Depends on
  - 15-configuration.md (configuration)
  - 40-rendering-pipeline.md (status bar rendering)
  - 50-command-model.md (command execution)
  - 97-workspace-management.md (workspace loading)
  - 147-mountable-markdown-directories.md (content roots and mount aliases)

---

## 1. Goals & Non-Goals

### Goals
- Detect Git repositories among the active workspace root and all configured
  mount roots.
- Treat Git integration as content-root-aware: each participating content root
  is handled independently.
- Display an aggregated Git status in the status bar.
- Update Git status automatically in background without blocking UI.
- Provide basic Git commands (Commit, Pull Rebase, Fetch) across all
  participating Git roots.
- Optionally commit and push all participating Git roots after successful
  autosaves.
- Surface root-specific Git errors and conflicts through alerts and logs.

### Non-Goals
- Branch management (create, delete, switch).
- Merge conflict resolution UI.
- Git history visualization.
- Stash management UI.
- Interactive rebase.
- Submodule support.
- Discovery of arbitrary nested Git repositories below a content root.
- Mount-specific Git configuration.
- Transactional guarantees across multiple Git repositories.
- Automatic `.gitignore` maintenance inside mount repositories.
- A dedicated Git detail view; root-specific details are exposed through
  alerts and logs in this version.

---

## 2. Content-Root Git Model

### 2.1 Content Root Candidates

Git integration considers these content roots:
- `local`: the active Sinota workspace root.
- Each configured mount root, identified by its mount alias.

For each candidate root, Sinota uses `git2::Repository::discover()` starting
from that root path.

Only candidates that resolve to Git repositories participate in Git status
polling and Git operations. Non-Git content roots are skipped silently and do
not produce alerts or status-bar text.

Sinota MUST NOT require the active workspace root to be a Git repository before
operating on mounted Git repositories. A workspace with no Git repository may
still show and operate on Git status for mounted roots that are repositories.

### 2.2 Participating Git Root Identity

Each participating root has:
- `alias`: `local` for the workspace root, or the configured mount alias.
- `content_root_path`: the workspace or mount directory.
- `repository_root_path`: the discovered Git repository root.

User-visible messages identify roots by alias. Logs SHOULD include both alias
and repository path.

If two candidate content roots discover the same repository root, Sinota MUST
deduplicate by canonical repository root path and keep the first candidate in
deterministic content-root order (`local`, then mounts sorted by alias). The
deduplicated repository is operated on once.

### 2.3 Nested Repository Boundary

Sinota only checks the content root itself as the discovery start path. It does
not recursively discover unrelated Git repositories below a content root.

Example:
- If mount `kb` points to `/notes/kb` and `/notes/kb/vendor/repo` is a Git
  repository, Sinota ignores `/notes/kb/vendor/repo` unless it is configured
  as its own mount root.

### 2.4 `.gitignore` Maintenance

Automatic Sinota `.gitignore` maintenance remains workspace-root-only:
- If `local` is a Git repository, Sinota may create or update
  `<workspace>/.gitignore` with Sinota internal-file entries.
- Required internal-file entries are `.sinota/recovery/`, `.sinota/log/`, and
  `.sinota/ui_state.toml`.
- Sinota MUST NOT create or update `.gitignore` files inside mount roots.

Git status and Git operations still rely on Git's own ignore handling for each
participating repository.

### 2.5 Path-Scoped Root Semantics

For each participating Git root, Sinota operations are scoped to the
`content_root_path` inside the discovered repository:
- Uncommitted-change counting for aggregate status includes only paths inside
  that content root subtree.
- Commit staging includes only paths inside that content root subtree.
- Auto-stash checks and stash creation for pull/rebase include only paths
  inside that content root subtree.
- The temporary files in which Sinota writes a page before it replaces the file
  (`.sinota-save-*.tmp`) are neither counted nor committed, and are no reason
  for an auto-stash. If one is already tracked, its changes and its deletion are
  committed like those of any other file.

This rule prevents Sinota operations from touching unrelated files when a
content root is a subdirectory of a larger repository.

---

## 3. Repository Detection And Startup

### 3.1 Detection on Workspace Load

On workspace load (startup or workspace switch):
1. Validate and load mount configuration.
2. Build the participating Git root set from `local` plus configured mounts.
3. If Git integration is disabled, skip all Git work.
4. If enabled, detect pre-existing retained Sinota auto-stashes.
5. Perform startup Git handling for all participating Git roots.
6. Wait for the complete multi-root startup Git batch to finish and collect any
   auto-stashes newly retained by failed restoration.
7. Only then load and validate the document from the resulting disk state,
   including mount and page-name uniqueness requirements.

If no participating Git root exists, Git features are inactive and the status
bar shows no Git information.

### 3.2 Auto-Pull on Load

When `git.auto_pull_on_load` is enabled, Sinota performs `pull --rebase` for
all participating Git roots.

Rules:
- Startup auto-pull applies to the workspace root and all mount roots that are
  Git repositories.
- Auto-pull does not depend on whether `local` is a Git repository.
- Roots are processed independently.
- A conflict or error in one root MUST NOT prevent other roots from attempting
  their startup pull.
- Startup may block while auto-pull is running, but per-root pull work SHOULD
  run in parallel so total startup time is bounded by the slowest root rather
  than the sum of all roots.
- If a root is already in merge/rebase/cherry-pick/revert state or has index
  conflicts, auto-pull for that root is skipped and reported as a conflict.

If any startup pull fails, Sinota continues with local disk state after the
startup Git batch finishes. Root-specific failures are logged and surfaced
through alerts after the UI is available.

### 3.3 Workspace-Open Consistency Boundary

The complete startup Git batch MUST reach its final working-tree state before
Sinota loads any content root into the interactive `Document`. This boundary
applies both to process startup and runtime workspace switching.

Rules:
- The document is loaded once from the final disk state after all participating
  roots have completed, failed, or been skipped.
- Successful pulls and auto-stash restoration MUST NOT leave the base in-memory
  snapshot different from the corresponding files on disk.
- Pull, rebase, auto-stash restoration, repository-state, or index-conflict
  failures do not block document loading or editing. Sinota loads the final
  observable disk state and surfaces persistent recovery/error information.
- Startup correctness MUST NOT depend on a file watcher observing filesystem
  changes made by startup Git handling.
- Crash recovery may subsequently overlay explicitly recovered dirty-page state
  as defined by `90-application-lifecycle.md` and `95-persistence.md`. Such a
  marked recovery overlay is not a startup Git divergence.
- This boundary governs changes initiated by Sinota's startup Git handling.
  Ordinary concurrent external file changes are outside this guarantee and use
  the existing file-watcher and reload semantics once watching is active.

### 3.4 Repository State

Application state maintains:
- the current participating Git root list;
- an aggregated `GitStatus` for status-bar display;
- root-specific status snapshots for aggregation and logging;
- root-specific operation errors and conflict states for alerts;
- a running flag that is true while any Git root operation is active.

---

## 4. Aggregated Status Bar Display

### 4.1 Display Format

Git status is displayed in the second line of the status bar. When the
application version is present, Git appears immediately to its left; when the
low-priority version is omitted, Git becomes the rightmost segment.

The status bar shows one aggregated Git state:
- All participating roots clean and synced: `Git: Clean`
- Any uncommitted/ahead/behind count: `Git: *3 ↑2 ↓1`
- Any root in conflict state: `Git: Conflict`
- Any root in non-conflict error/offline state and no conflict: `Git: Error`
- Git operation running in any root: `Git: Running...`

Uncommitted, ahead, and behind counts are summed across all participating
roots. Counts from roots in conflict or error state are omitted if they cannot
be computed.

Line-2 layout integration rules:
- Non-Git stats (`chars`, `backlinks`, `last modified`) keep ` · `
  separators.
- Boundaries from page metadata to Git status and from Git status to the
  application version use ` | `.
- Git status text is left-aligned within its reserved 15-display-column
  minimum-width slot. Any padding required to preserve the slot follows the Git
  text rather than preceding it; longer text expands the slot without clipping.
- Whenever at least one content root participates, the complete Git segment is
  reserved before page metadata and the application version. Those
  low-priority segments are omitted before Git status is omitted or displaced.
- The page/view title uses the width remaining after the Git reservation and is
  ellipsized when necessary.

### 4.2 Color Coding

Git status text is colored based on the aggregated state:
- `Clean`: `git.colors.clean`
- Dirty/ahead/behind aggregate: `git.colors.dirty`
- `Conflict`: `git.colors.conflict`
- `Error`: `git.colors.error`
- `Running`: existing active/running status style

Configuration keys:

```toml
[git.colors]
clean = { r = 0, g = 255, b = 0 }
dirty = { r = 255, g = 255, b = 0 }
conflict = { r = 255, g = 0, b = 0 }
error = { r = 255, g = 0, b = 0 }
```

### 4.3 Display Rules

- Git status is displayed when at least one content root participates.
- Git status is not displayed when no content root is a Git repository or when
  Git integration is disabled.
- Root-specific details do not appear directly in the status bar in this
  version.

---

## 5. Background Status Polling

### 5.1 Polling Strategy

Git status is checked:
1. On workspace load, after startup Git handling.
2. On every successful save/autosave completion.
3. After every Git operation batch.
4. After a successful automatic reload of externally changed content.
5. Periodically every configured poll interval.

An external automatic reload MUST trigger an immediate background status check;
the status bar MUST NOT wait for the periodic poll interval to reflect the
corresponding repository change.

### 5.2 Background Worker

Status checks run in background work so the UI does not block.

The worker polls all participating Git roots and sends an aggregated update to
the main thread. Per-root polling SHOULD run in parallel or otherwise avoid
serially blocking the UI on slow repositories.

### 5.3 Status Check Operations

Each root status check performs:
1. Count uncommitted files via `git2::Repository::statuses()`. Tracked files in a folder
   which cannot be read do not count as deleted (§6.2).
2. Count commits ahead and behind the upstream branch.
3. Check repository state (`merge`, `rebase`, `cherry-pick`, `revert`).
4. Check index conflicts.

The aggregate status is derived from all root snapshots:
- any conflict state wins over all other states;
- otherwise any non-conflict error produces `Git: Error`;
- otherwise summed dirty/ahead/behind counts produce dirty display;
- otherwise all roots are clean.

---

## 6. Git Commands

### 6.1 Command Overview

Three Git commands are available in ordinary Edit, Select, and Visual surfaces,
consistent with `spec/50-command-model.md` §5.2:

| Command | Description |
|---------|-------------|
| `GitCommit` | Stage all changes, commit with configured message, then push |
| `GitPullRebase` | Pull with rebase and auto-stash if needed |
| `GitFetch` | Fetch from remote |

Each command runs as a Git operation batch over all participating Git roots.
Root operations inside a batch run in parallel.

If no participating Git root exists, the command is a no-op with no alert. This
no-op is a behavior of the executed command, not an availability condition; the
command stays available and offered in the current context.
For participating roots, command behavior is path-scoped to each root's
`content_root_path` as defined in §2.5.

Before any of the three commands starts Git work, the pending autosave request is
flushed and all dirty pages are saved. This ordering is independent of the editor
mode the command was invoked from.

### 6.2 Commit Command

Behavior per participating root:
1. Check for conflict/in-progress repository state.
2. If blocked, skip commit for that root and report conflict.
3. Stage all path-scoped changes under the root's `content_root_path`. A tracked file is
   staged as deleted only if it is certain that it is gone. If its folder, or one above it,
   cannot be read, for example for a missing permission, the committed version stays.
4. If there are no staged changes, mark the root as `skipped_clean`.
5. Commit with the configured message.
6. Push to the default remote.
7. Emit root-specific success, skip, or failure result.

If commit fails for a root, push for that root is not attempted. Other roots
continue independently.

### 6.3 Pull Rebase Command

Behavior per participating root:
1. Check for conflict/in-progress repository state.
2. If blocked, skip pull for that root and report conflict.
3. If path-scoped uncommitted changes exist, create a path-scoped Sinota
   auto-stash for that root.
4. Fetch and rebase against the currently configured upstream tracking branch
   for the active local branch on that root.
5. If a stash was created, pop it.
6. Check index conflicts after stash pop.
7. Emit root-specific success or failure result.

Auto-stash safety rules:
- Every Sinota-created auto-stash MUST carry the stable
  `sinota-auto-stash` marker so retained entries can be detected on later
  workspace opens; an implementation may add a unique operation suffix.
- An operation MUST capture the identity of the auto-stash it creates.
- It may restore or remove only that newly created stash.
- Pre-existing or previously retained Sinota auto-stashes MUST NOT be applied,
  dropped, or otherwise modified automatically.
- If restoration fails, the newly created stash remains retained and the root
  result explicitly identifies that manual recovery is required.
- Later Git operations remain available for that root, but they remain subject
  to the same stash-identity isolation rules.

For runtime pull commands, file watchers detect resulting file changes and no
manual document reload is part of the command. Workspace-open pulls instead use
the consistency boundary in §3.3 and do not rely on watcher events.

### 6.4 Fetch Command

Behavior per participating root:
1. Fetch from the remote configured by the active branch upstream. If no
   upstream is configured, fall back to `origin`.
2. Emit root-specific success or failure result.
3. Refresh aggregated Git status after the batch completes.

### 6.5 Autosave-Triggered Commit And Push

When `git.auto_commit_push_on_autosave` is enabled, each successful autosave
schedules one multi-root commit/push batch.

Rules:
- The autosave-triggered batch covers all participating Git roots.
- Autosave success is independent from Git success.
- Git work starts only after the autosave write has succeeded.
- It waits while a page has unsaved text. A page which cannot be saved does not hold it
  back, unless a change of its file outside Sinota has not been handled yet, for example
  an open conflict (`96-file-reload.md` §4.3).
- Git operation batches are not allowed to overlap.
- Multiple autosaves while a batch is queued or running coalesce into one
  follow-up batch covering the latest saved state.
- The same configured `commit_message` is used for every root.

---

## 7. Batch Results, Errors, And Alerts

### 7.1 Batch Result Semantics

Each root operation result is one of:
- `success`
- `skipped_clean`
- `skipped_not_repository`
- `blocked_conflict`
- `failed`

Aggregated batch result:
- `success`: every participating root succeeded or was skipped clean.
- `partial_failure`: at least one root failed or was blocked, and at least one
  root succeeded or was skipped clean.
- `failure`: every participating root failed or was blocked.
- `no_repositories`: no content root participated.

`skipped_not_repository` is used internally during root discovery or tests, but
non-Git roots are not user-visible.

### 7.2 Error Display

Git operation failures and conflict blocks are shown through the existing
persistent Alert system.

Alerts MUST include:
- operation (`commit`, `push`, `pull`, `fetch`, or startup pull);
- root alias (`local` or mount alias);
- concise error or conflict message.

If one or more retained Sinota auto-stashes are detected during workspace open,
Sinota MUST show one persistent, dismissible aggregate error with a separate
entry for every affected root. Each entry MUST include:
- root alias;
- repository path;
- an explicit statement that local changes remain in a retained auto-stash;
- an instruction to inspect and recover the stash with external Git tooling.

Retained auto-stashes are checked before and after startup Git handling whenever
the workspace is opened or switched to. The aggregate recovery error reappears
on each open until external recovery removes the retained Sinota auto-stash.
Sinota does not need to detect recovery during the already-running session.
Retained stashes do not disable editing, autosave, or other Git operations.

Example English alert text:
- `Git pull failed for kb: Failed to fetch from origin`
- `Git commit skipped for local: Rebase in progress`

Example German alert text:
- `Git-Pull für kb fehlgeschlagen: Failed to fetch from origin`
- `Git-Commit für local übersprungen: Rebase-Vorgang aktiv`

### 7.3 Logging

Every Git batch logs:
- operation name;
- participating root count;
- per-root alias and repository path;
- per-root result;
- per-root error message where applicable;
- aggregate result.

Logs are the primary place for full per-root detail in this version.

### 7.4 Offline/Error State

The previous single-repository `Offline` display is replaced by aggregated
`Git: Error` for non-conflict operation failures. Root-specific startup
auto-pull failures are reported via alerts/logs and reflected in the aggregate
error state until a later status check or successful operation clears it.

---

## 8. Configuration

Git settings live under `[git]`.

```toml
[git]
enabled = true
poll_interval_seconds = 60
auto_pull_on_load = true
commit_message = "Update from Sinota"
auto_commit_push_on_autosave = false
network_timeout_seconds = 30
```

Configuration semantics:
- `enabled = false` disables all Git detection, status display, auto-pull,
  manual commands, and autosave-triggered Git sync.
- `auto_pull_on_load = true` runs startup pull for every participating Git
  root.
- `auto_commit_push_on_autosave = true` runs autosave-triggered commit/push for
  every participating Git root.
- `network_timeout_seconds` (default: `30`) caps each network Git command
  invocation (libgit2 network call or external `git` CLI network call) per
  root. On timeout, the root operation fails with a timeout error and other
  roots continue.
- There is no per-mount opt-out in this version.

---

## 9. Implementation Notes

### 9.1 Git Library

Use `git2-rs` (Rust bindings for libgit2) for repository discovery, status,
local repository inspection, commits, and as the default network path for
HTTP(S) remotes.

For SSH remotes (`ssh://...` or scp-style `git@host:path`), Sinota MUST route
network operations (`fetch`, `push`, and pull's fetch phase) directly through
the external `git` CLI instead of attempting libgit2 first.

Rationale:
- In real user environments, SSH auth frequently depends on OpenSSH features
  (agent state, `~/.ssh/config`, host-specific key selection, enterprise setup)
  that libgit2/libssh2 cannot always reproduce reliably.
- A failed libgit2-first SSH attempt can block startup for long auth/network
  timeouts before CLI fallback succeeds.
- Direct CLI routing for SSH keeps startup and command latency predictable while
  preserving compatibility with established user Git setups.

CLI operations MUST run in the target repository directory. This SSH policy
MUST NOT replace git2-based status, discovery, conflict detection, or commit
creation.

The choice of Git CLI, libgit2, or a combination for local auto-stash creation
and restoration is an implementation detail. Every implementation MUST satisfy
the stash identity, retention, and recovery semantics in §6.3.

All network operations MUST enforce `git.network_timeout_seconds` as a hard
timeout per root operation. Timeout failures must be surfaced as root-specific
 operation failures via existing alert/log pipelines.

### 9.2 Suggested Core Types

Implementers SHOULD introduce small root-oriented types rather than threading
parallel vectors through the runtime:

```rust
pub struct GitRoot {
    pub alias: String,
    pub content_root_path: PathBuf,
    pub repository_root_path: PathBuf,
}

pub struct GitRootStatus {
    pub root: GitRoot,
    pub status: GitStatus,
}

pub struct GitBatchResult {
    pub operation: GitOperation,
    pub root_results: Vec<GitRootOperationResult>,
    pub aggregate: GitBatchAggregate,
}
```

The exact names may vary, but the implementation must preserve root identity
through status, operations, alerts, and logs.

### 9.3 Concurrency

Parallelism is per Git operation batch:
- one batch may run at a time;
- roots inside the batch may run concurrently;
- a shared running flag remains true while any root operation is active;
- the main runtime receives one aggregate completion/update event per batch,
  plus status polling updates as needed.
- autosave-triggered scheduling MUST clear a pending sync request only after a
  batch start is confirmed; if start is rejected because another batch is
  already running, the pending autosave sync remains queued.

### 9.4 Compatibility

Existing single-repository behavior remains a special case of the multi-root
model with one participating root named `local`.

---

## 10. Acceptance Tests

### G1 - Root Discovery

Given a workspace with:
- `local` as a Git repository;
- mount `kb` as a Git repository;
- mount `plain` as a non-Git directory;

When Git roots are discovered, then `local` and `kb` participate, `plain` is
skipped silently, and the root aliases are preserved.

### G2 - Workspace Need Not Be Git

Given a non-Git workspace with mount `kb` as a Git repository, when Git status
polling runs, then the status bar displays Git status for `kb`.

### G3 - Aggregated Status

Given multiple participating roots with dirty, ahead, and behind counts, when
status is aggregated, then the status bar shows summed counts.

### G4 - Conflict Wins Aggregation

Given any participating root in merge/rebase/index-conflict state, when status
is aggregated, then the status bar shows `Git: Conflict`.

### G5 - Parallel Fetch Batch

Given two participating Git roots, when `GitFetch` runs, then fetch is started
for both roots in the same batch and one root failure does not stop the other
root from completing.

### G6 - Parallel Pull Rebase Batch

Given multiple participating Git roots, when `GitPullRebase` runs, then each
root performs pull/rebase independently, conflict roots are reported by alias,
and successful roots still complete.

### G7 - Parallel Commit Push Batch

Given dirty changes in `local` and mount `kb`, when `GitCommit` runs, then both
roots stage, commit, and push independently using the configured commit
message.

### G8 - Autosave Multi-Root Sync

Given `auto_commit_push_on_autosave = true`, when autosave succeeds for local
or mounted pages, then Sinota schedules one multi-root commit/push batch and
coalesces later autosaves while the batch is queued or running.

### G9 - Mount Gitignore Is Not Mutated

Given `local` and mount `kb` are Git repositories, when workspace startup
runs, then Sinota may maintain `<workspace>/.gitignore` but does not create or
modify `<kb>/.gitignore`.

### G10 - Root-Specific Alerts

Given a Git operation fails only for mount `kb`, when the batch result reaches
the runtime, then the user sees an alert that includes operation and `kb`, and
the status bar shows aggregated `Git: Error`.

### G11 - Path-Scoped Commit Boundary

Given a participating root whose `content_root_path` is a subdirectory inside a
larger Git repository, when `GitCommit` runs, then only changes under that
content root are staged/committed.

### G12 - Upstream-Aware Pull

Given an active branch tracking `upstream/main` (not `origin/main`), when
`GitPullRebase` runs, then Sinota fetches/rebases against the configured
upstream tracking reference.

### G13 - Network Timeout Failure

Given a stalled Git network operation, when elapsed time exceeds
`git.network_timeout_seconds`, then the root operation fails with a timeout
error, is surfaced via alert/log, and other roots still proceed.

### G14 - Autosave Pending Race Safety

Given autosave sync is pending and another Git batch starts before autosave
starts its own batch, when autosave attempts to start the batch and start is
rejected due to running state, then pending autosave sync remains queued for
the next idle opportunity.

### G15 - Startup Git Completes Before Document Load

Given multiple participating roots, when a workspace is opened, then every root
finishes, fails, or is skipped before the document is loaded once from their
final disk states.

### G16 - Failed Auto-Stash Restoration Preserves Consistency

Given a dirty journal, startup auto-stash, and failed stash restoration, when
the startup Git batch ends, then the stash remains available for manual
recovery, the loaded base document matches the final file on disk, editing
remains available, and correctness does not depend on a watcher event.

### G17 - Retained Auto-Stash Recovery Alert

Given retained Sinota auto-stashes in more than one participating root, when the
workspace is opened, then one persistent dismissible error lists each root,
repository path, retained-stash condition, and external recovery instruction.

### G18 - Auto-Stash Identity Isolation

Given a retained Sinota auto-stash already exists, when a later pull creates
another auto-stash, then the operation may restore or remove only its newly
created stash and leaves every pre-existing stash unchanged.

### G19 - Workspace Switch Uses The Same Consistency Boundary

Given a runtime switch to another workspace with startup Git enabled, when the
switch completes, then its full startup Git batch precedes the single document
load exactly as during process startup.

---

## End of Spec
