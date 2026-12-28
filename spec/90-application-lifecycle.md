# Application Lifecycle & Startup

## Depends on
  - 50-command-model.md (command execution pipeline)
  - 40-rendering-pipeline.md (viewport rendering)
  - 80-journal-model.md (default startup page)
  - 97-workspace-management.md (workspace state and switching)
## Related
  - 85-git-integration.md (Git repository detection and background worker)
  - 92-versioning-and-releases.md (initiative/quick-change version bump policy)

---

## 1. Goals & Non-Goals

### Goals
- Define how the application starts and initialises all components
- Specify the main event loop structure
- Define graceful shutdown behavior
- Ensure terminal state is always restored on exit

### Non-Goals
- Command-line argument parsing beyond minimal options
- Multiple windows or tabs
- Background services or async operations

---

## 2. Startup Sequence

### 2.1 Component Initialisation Order
The application MUST initialise components in this order:

1. **Configuration** — Load from file (or use default), then apply CLI overrides
2. **Workspace State** — Load `workspaces.toml` (or use defaults)
3. **Startup Routing** — Choose between normal workspace startup and first-run workspace selection UI; for a concrete workspace, check its format marker (`spec/97-workspace-management.md` §2.6) before anything is written, and route a refused workspace to the workspace switcher (§4 there)
4. **Workspace Directory** — Only after a workspace has been selected, determine and ensure the workspace directory exists
5. **Terminal Title** — Set terminal title to \"<workspace-name> - Sinota\" only after a concrete workspace has been selected
6. **Logging** — Initialize logging system with configured log level and path once the workspace is known
7. **Workspace-Local UI State** — Load `.sinota/ui_state.toml` for the active workspace using feature-local fallback rules
8. **Content Roots** — Validate mount configuration and discover participating Git roots
9. **Startup Git** — When Git integration is enabled, detect pre-existing retained auto-stashes, complete the full multi-root startup Git batch, and collect newly retained auto-stashes
10. **Document** — Re-check a format marker changed by startup Git and add a missing marker (`spec/97-workspace-management.md` §2.6); then load and validate once from the final post-Git disk state (or create empty if none exists)
11. **Crash Recovery** — Overlay recovered dirty-page state, if present, and mark recovered pages dirty
12. **Cursor** — Initialise cursor state
13. **LinkIndex** — Rebuild from loaded document (or create empty)
14. **FormatCache** — Create empty format cache
15. **WrapCache** — Create empty wrap cache
16. **CommandExecutor** — Create executor with document, cursor, and caches
17. **Keymap** — Load `keymap.toml` (if present) and initialise keymap overrides atop the built-in standard keymap
18. **Theme** — Resolve `theme.file`, load the selected theme file (if present), and apply color overrides on top of the effective visual configuration
    - If `theme.file` explicitly selects a valid non-default file name and that
      file is missing, print a non-fatal startup warning, surface the same
      warning through the Alert Box UX, and continue with defaults plus
      `config.toml` colors
19. **File Watcher** — Start workspace watching after the post-Git document exists; startup Git correctness does not depend on watcher events
20. **Terminal** — Enter raw mode and alternate screen
21. **EventLoop** — Start terminal event processing

The sequence from content-root validation through file-watcher replacement also
applies when switching workspaces at runtime. The target workspace does not
become interactive until its complete startup Git batch and single document
load have finished.

### 2.1.0 Startup Journal Initialisation

After the `CommandExecutor` is created and before file watching starts, startup
opens the current journal and enters Journal Stream mode.
This navigation MUST NOT mark an existing, successfully loaded current journal
page dirty when it does not create a page or root block.
If startup creates the current journal page or its required initial root block,
it MUST persist the page using the canonical `YYYY_MM_DD` key and mark it clean
only after the write succeeds.
If that write fails, the new page remains dirty for normal recovery or saving.
This treats a page as dirty only for actual unsaved local content and allows a
later external edit of an already-loaded current journal to enter automatic
reload.

### 2.1.1 Command-Line Arguments

**Supported Arguments:**
- `--log-level <level>` — Set log level (error|warn|info|debug|trace), default: `warn`
- `--no-reload` — Disable automatic file reload
- `--help`, `-h` — Show help message and exit
- `--version`, `-V` — Print `sinota <version>` and exit

**Examples:**
```bash
sinota --log-level debug
sinota --log-level info --no-reload
```

**Behavior:**
- Unknown arguments: Print error message to stderr and exit with code 1
- `--help`: Print help message to stdout and exit with code 0
- `--version`: Print `sinota <version>` (the package version) to stdout and
  exit with code 0; the release workflow checks this line against the tag
- Log level is case-insensitive
- Missing value for `--log-level`: Print error and exit with code 1
- Interactive mode requires stdout to be a terminal. If stdout is redirected
  or piped (for example `sinota > file`), Sinota prints a short English error
  to stderr and exits with code 1, before reading configuration, touching the
  workspace or log, printing startup progress, or changing the terminal state
  (no raw mode, alternate screen or escape sequences are written). `--help`,
  `--version` and `--key-debug` are unaffected. Without this check the TUI would draw into
  the redirect target while still reading keys, and `Ctrl+C` is not an
  interrupt in raw mode.

### 2.1.2 Logging System

**Log File Location:**
- Path: `$WORKSPACE/.sinota/log/sinota.log`
- Where `$WORKSPACE` is the Sinota data directory (see section 2.1.3)
- Directory `.sinota/log/` is created when the workspace is opened. If it is gone later, for
  example with a disconnected drive (`96-file-reload.md` §4.2), it is not created again:
  entries are dropped without a message until it is back

**Log File Lifecycle:**
- On startup: Delete existing log file (fresh start for each session)
- During runtime: Append log entries with timestamps
- On shutdown: Log file remains for post-mortem analysis
- On a runtime workspace switch: Subsequent entries go to the target
  workspace's log file, which is deleted first (fresh start, as on startup);
  the previous workspace's log file is left untouched

**Log Levels:**
- `error` — Critical errors only (e.g., panics, data corruption)
- `warn` — Warnings and errors (e.g., failed auto-save, reload errors) [DEFAULT]
- `info` — Informational lifecycle events (e.g., configuration, keymap and
  theme loading, Git batch start and results, external file changes applied)
- `debug` — Detailed debugging (e.g., command execution start and end,
  clipboard details, suppressed or deferred file events)
- `trace` — Very verbose, at least one entry per frame (e.g., render cycles,
  neighbourhood and tree traversal)

A render cycle runs after every input event and every background change that
needs a repaint, so per-frame events MUST NOT be logged above `trace`, and
per-command events MUST NOT be logged above `debug`.

**Log Format:**
- Timestamp (ISO 8601) + Event type + Key-value pairs
- Example: `2026-01-08T14:23:45Z CMD_START command=MoveDown`
- Each event is exactly one line. Values follow logfmt conventions:
  - A value is written bare when it is non-empty and contains no space,
    `=`, `"`, `\` or control character.
  - Any other value is enclosed in double quotes; inside the quotes `"`,
    `\`, newline, carriage return and tab are written as `\"`, `\\`, `\n`,
    `\r` and `\t`, and other control characters as `\u{XX}` (hexadecimal).
    An empty value is written as `""`.
  - Event types and keys are fixed identifiers and are not escaped.
  - Example: `2026-01-08T14:23:45Z GIT_FETCH_FAILED root=kb
    message="Failed to fetch from origin"`
- The only multi-line entry is the panic backtrace
  (`spec/41-rendering-error-handling.md` Requirement 5): its continuation
  lines start with whitespace and belong to the preceding `PANIC` line.

**Implementation:**
- Use existing `src/core/logging.rs` infrastructure
- Add log level filtering: Only log events at or above configured level
- Existing log functions (`log_command_start`, `log_render_start`, etc.) respect log level
- Log level stored in global state (similar to `LOG_PATH`)

### 2.1.3 Data Directory
The default data directory is `$HOME/sinota/`. The actual workspace directory
is resolved from the workspace state file (see `spec/97-workspace-management.md`)
after the user has selected or confirmed a startup workspace.
- Linux/macOS: The `HOME` environment variable
- Windows: The `USERPROFILE` environment variable

If neither environment variable is set, falls back to `./sinota/` relative to the working directory.

**File Format:**
- Pages are stored as Markdown files (`.md` extension)
- One file per page: `page-name.md`
- See `spec/95-persistence.md` for the storage format (block indentation and
  syntax)

### 2.1.4 Startup Progress In The Launching Terminal
On an ordinary process start, Sinota MUST print short, separate progress lines
to stdout while preparing the initial workspace, before raw mode or the
alternate screen is entered. The first line appears after the effective locale
is resolved and before potentially slow workspace preparation; each line is
flushed before the operation it describes. Show the current step, not a claim
that it has succeeded: workspace preparation, startup Git work when performed,
document loading, editor preparation, and entry into the TUI. Workspace
preparation includes validating mounts and discovering participating Git roots;
the Git line precedes the actual Git batch when a participating root exists.
Skip steps that do not occur, including Git work when disabled and document
loading before a first-run workspace has been selected. Progress is
informational only; no percentages, artificial delays, paths, or document
content are printed.

Progress lines MUST be localised to the effective startup language and MUST
appear only when stdout is an interactive terminal. Interactive mode does not
start with redirected stdout (§2.1.1), so no progress line is emitted then.
Utility and help modes do not emit startup progress. Do not print progress after raw mode
or the alternate screen starts, including during an in-TUI workspace switch.
The progress output does not replace existing stderr diagnostics, logging or
in-TUI alerts and must not change startup order or failure handling. Do not
clear the terminal or erase previous output; progress lines may remain visible
after Sinota exits.

### 2.1.5 Startup Timing Record
On an ordinary process start with a resolved startup workspace, Sinota MUST
record how long each startup stage took, so that slow starts can be analysed
over several sessions.

- **File:** `$WORKSPACE/.sinota/log/startup-timing.log`. Unlike `sinota.log`,
  it is not deleted on startup and it is written regardless of the log level.
- **Stages:** the stages of §2.1.4 (`workspace`, `git`, `document`, `editor`,
  `tui`). A stage lasts from the point where its progress line is (or would
  be) emitted to the start of the next stage; `tui` ends when the first frame
  has been drawn. Timing is measured whether or not stdout is a terminal.
- **Line:** after the first frame, append exactly one line:
  `<UTC timestamp, ISO 8601> version=<app version> workspace_ms=<n> git_ms=<n>
  document_ms=<n> editor_ms=<n> tui_ms=<n> total_ms=<n> pages=<n>`, all on one
  line. Durations are whole milliseconds; a stage that did not occur is written
  as `-`. `total_ms` runs from process start (as early as the entry point
  allows) to the first frame. `pages` is the number of pages in the loaded
  document. No paths or document content are written.
- **Size:** keep at most the last 200 lines; older lines are dropped when the
  new line is appended.
- **Failures:** a failure to read or write the file must not abort or delay
  startup beyond the attempt; it may be logged as a warning in `sinota.log`.
- First-run startup without a resolved workspace, utility and help modes, and
  runtime workspace switches do not write a timing line.

### 2.2 Initial View
On startup with a resolved workspace:
- Execute `OpenTodayJournal` command to ensure today's journal page exists
- Execute `OpenJournalStream` command to enter Journal Stream mode
- Cursor is placed in the first block of today's journal
- User sees the continuous journal stream with recent days visible
- Do not restore the previous session's active view mode, Journal Stream loaded
  range, scroll position, or Journal Stream cursor position; startup is always
  journal-centered on Today
- Quick Open and similar overlays use the workspace-local UI state restored for
  that workspace; missing or unreadable UI-state sections fall back to feature-
  local empty defaults without aborting startup

On startup without a resolved workspace:
- Open the workspace switcher dialog immediately
- Keep the path input focused when no usable startup workspace is available
- Do not create workspace directories before the user confirms a path
- Do not open the journal stream before workspace selection succeeds
- Let the user abort the startup selection flow and quit the application
  directly from the workspace dialog (default: `Esc`)

### 2.2.1 Workspace-Open Responsiveness Guardrails

- Opening or switching into a workspace may perform the normal startup sequence
  and hard reload, but must avoid unnecessary duplicate work inside that
  sequence when equivalent data can be reused within the same open operation.
- In particular, one successful workspace-open path must not deliberately load
  the same workspace-local UI-state file, rebuild the same document model, or
  rescan the same workspace directories multiple times unless a later step has
  invalidated the earlier result.
- Startup Git is not such a later invalidation: it MUST finish before the one
  document load rather than forcing a pre-Git load followed by a reload.
- Responsiveness improvements in this path are implementation details only:
  they must not change autosave behavior, watcher start/stop behavior, startup
  routing, terminal-title timing, or hard-reload semantics.
- If a responsiveness optimization cannot preserve those semantics, correctness
  and deterministic startup behavior take priority.

### 2.3 Terminal Setup
Before entering the main loop:
- Enable raw mode (disable line buffering, echo)
- Enter alternate screen (preserve user's terminal content)
- Hide cursor (application controls cursor rendering)
- Enable mouse capture (optional)
- Enable bracketed paste on POSIX platforms, so terminal paste gestures are
  delivered as paste events instead of a printable-character stream
  (`spec/70-clipboard-integration.md` §5.5)

Bracketed paste MUST NOT be enabled unless paste events are handled: a terminal
that brackets paste without an application-side handler loses the pasted content
entirely. Where the terminal does not support bracketed paste, setup continues
without it and paste degrades as described in
`spec/70-clipboard-integration.md` §5.5.

Bracketed paste MUST NOT be enabled on Windows. The console input backend
cannot deliver paste events there, so enabling the mode yields no benefit, while
the brackets themselves are injected into the input stream as key records and
change the reported modifiers of the `Enter` key. Setup therefore omits the mode
on Windows, and shutdown has nothing to restore (§4.1).

---

## 3. Main Event Loop

### 3.1 Loop Structure
The main loop SHALL follow this pattern:

```
loop {
  1. Poll for terminal event (with timeout)
  2. If event available:
     a. Process the event
     b. Optionally process a small bounded batch of already queued events
        immediately available without waiting
     c. Preserve terminal event order and equivalent command semantics
     d. If Quit command occurs: break loop
  3. Render current state via ratatui
  4. Flush terminal output
}
```

Batching rule:
- The runtime MAY consume a bounded number of already queued terminal events
  before the next draw to reduce backlog lag when input arrives faster than
  frames can be rendered
- The batch must preserve arrival order
- The batch must not wait for future input beyond the normal poll timeout
- The batch must use the same behavior in debug and release builds
- Processing a batch must produce the same end state as processing the same
  events sequentially with an intermediate draw allowed after each event

### 3.2 Event Polling
- Use crossterm's event polling with a reasonable timeout (e.g., 100ms)
- Timeout allows periodic refresh if needed (e.g., clock updates in future)

**File Reload Integration:**

The application uses OS-native file watching (via the `notify` crate) to detect external file changes in real-time, with background threading and debouncing for optimal performance.

**Architecture:**

1. **File Watcher (Background Thread):**
   - `FileWatcher` spawns a background thread that creates and holds the OS-native file watcher
   - Uses `notify` crate (v6.1) for cross-platform file system events (inotify/FSEvents/ReadDirectoryChangesW)
   - Thread parks itself after initialization, keeping watcher alive until shutdown
   - Watches the entire workspace directory and every mount recursively
   - Only emits events for files that would be loaded on startup
     (`95-persistence.md` §2.1), and for created, removed and renamed folders
     which may hold such files
   - Must ignore temporary non-`.md` staging files used by atomic page saves
   - Separately observes the resolved config directory for `config.toml` and
     theme-file changes
   - Non-blocking: Never blocks UI thread

2. **Event Detection & Debouncing:**
   - Background thread collects file system events in a `HashSet` within debounce window (default: 100ms)
   - Automatic deduplication: Multiple events for same file → single event
   - Batching: Multiple rapid changes → single reload operation
   - Configurable debounce time via `config.reload.debounce_ms`
   - Events sent to main thread via `mpsc::channel`

3. **Event Processing (Main Loop):**
   - Main loop calls `file_watcher.try_recv()` on every iteration (non-blocking)
   - Processes document file events, `config.toml` change events, and theme-file
     events
   - For modified pages:
      - First classify event as own-save vs. external using last local-save signature
        (must be stronger than mtime-only checks).
      - Final target-path create/rename events caused by atomic replace saves
        MUST be normalized to the same page-change handling as modify events for
        that page.
      - Only confirmed external changes call
        `reload_page(&mut document, &page_key, &data_dir, &config)`.
   - For deleted pages: Remove from document and indices
   - For `config.toml` changes:
     - Re-read only the fields needed to resolve `theme.file`
     - Do not reinterpret unrelated `config.toml` fields at runtime
     - If `theme.file` resolves to a different file name, switch the watched
       theme target and immediately reload the newly selected theme file
     - If `theme.file` is invalid, warn and fall back to `theme.toml`
     - Runtime warnings in this path MUST surface through the Alert Box UX and
       MAY also appear as short flash messages
   - For theme-file changes:
     - Reload the currently resolved theme file
     - If reload succeeds, apply the new color overlay to the effective visual
       configuration
     - Invalidate render-related caches so all visible rows repaint with the new
       colors
     - Do not reload or reinterpret unrelated `config.toml` fields
     - Do not reload or reinterpret `keymap.toml`
     - If reload fails, keep the previously active theme colors and surface a
       non-fatal warning
     - Runtime warnings in this path MUST surface through the Alert Box UX and
       MAY also appear as short flash messages

4. **Reload Process (for each modified page):**
   - First classify the file-watcher event:
     - If it matches a pending local save started by Sinota itself, suppress the
       event and do not reload.
     - If a save of the page is pending and the file does not match it, handle the
       event after the save has completed (4a).
     - If the page is dirty in memory, do not reload it as a clean page. A
       changed or deleted file of a dirty page is a conflict handled by
       `spec/96-file-reload.md` §4.3: the local version is saved as a conflict
       copy, the disk version is loaded (or the page is removed if the file
       was deleted) and nothing external is overwritten.
     - Only clean pages without a matching local-save record may enter the
       automatic reload path.
   - For automatic reload of a clean page, call
     `reload_page(&mut document, &page_key, &data_dir, &config)`
   - On success:
     - Clear undo/redo history with page isolation:
       `executor.clear_history_for_page(&page_key)` only removes transactions that
       touch that page.
     - Rebuild link index: `link_index.rebuild_for_page(&page_key, &document)`
     - Mark the reloaded page clean and update persisted file-signature metadata
     - Clear all caches (wrap and format) since structure may have changed
   - On error:
     - Log warning but continue (don't crash)
     - Old page version remains in memory

4a. **Own-Save Suppression For Background Writes:**
   - Before an asynchronous page save starts writing, the runtime MUST register
     a pending local-save record for that page.
   - The record MUST include:
     - page key
     - dirty generation
     - expected content hash of the prepared page payload
     - expected byte length of the prepared page payload
   - A subsequent file-watcher event for that page MUST be treated as Sinota's
     own save, and therefore ignored for reload purposes, if the on-disk file
     matches the pending local-save record.
   - Any other event for the file of that page MUST wait until the completion of the
     save has been applied, and is then judged against the base which the save has
     set. A page with a waiting event is not autosaved again before, so continuous
     editing cannot defer the event without end. Events of other pages do not wait.
   - When the save completion arrives successfully, the runtime MUST update the
     page's persisted file-signature metadata and clear the pending local-save
     record. If the page was reloaded or moved since the save was prepared, its
     newer metadata stays.
   - If the save fails, the page MUST remain dirty and the pending local-save
     record for that failed write MUST no longer suppress future external edits.
   - Only one autosave runs at a time. The next one is prepared after the
     completion of the one before has been applied, so it compares the file with
     the content written last. A completion for an older generation MUST NOT mark
     newer page changes clean; the next autosave saves them.
   - A synchronous flush (for example, for manual save or shutdown) waits for a
     running autosave and then saves the current dirty state.

4b. **Dirty-Page Conflicts:**
   - If a page is dirty in Sinota and the corresponding file changes
     externally (or is deleted), the conflict resolution of
     `spec/96-file-reload.md` §4.3 applies: Sinota writes the local version as
     a conflict copy page, loads the disk version into the original page (or
     removes the page if the file was deleted), and does not overwrite the
     external version. While the disk version cannot be loaded, no copy is
     written and the page stays dirty.
   - A save of a dirty page does not overwrite changed external file contents.
   - This path does not introduce an interactive conflict prompt in v1.

5. **User Notification:**
   - Single file: `[Reloaded] page_name.md (modified externally)`
   - Multiple files: `[Reloaded] N pages modified externally: page1, page2, page3`
   - Displayed in flash message area (footer)
   - Auto-dismisses after 3 seconds (standard flash message behavior)
   - A dirty-page conflict surfaces the warning defined in
     `spec/96-file-reload.md` §4.3
   - Theme reload success MAY surface `[Theme Reloaded] <theme-file>`
   - Theme target changes MAY surface `[Theme Switched] <theme-file>`
   - Theme reload failure SHOULD surface a warning without interrupting editing

6. **Configuration:**
   - `config.reload.enabled` — Enable/disable file watching (default: true)
   - `config.reload.auto_reload` — Auto-reload on detection (default: true)
   - `config.reload.debounce_ms` — Debounce time in milliseconds (default: 100)
   - Command-line flag: `--no-reload` disables file watching
   - `config.reload.*` controls document file watching, `config.toml`
     `theme.file` observation, and theme hot-reload together; there is no
     separate toggle for theme-only reload in v1

7. **Runtime Config Editing Command:**
   - `OpenConfigFile` resolves the target through `get_global_config_path()`
   - It ensures the parent config directory exists
   - It ensures `config.toml` exists, creating a comment-only stub with a link
     to the repository `config.example.toml` if needed
   - It launches the file through the platform-specific external-editor flow
     without blocking the TUI event loop
   - If preparation or launch fails, Sinota surfaces a persistent error alert
     and keeps running

**Performance Characteristics:**
- **Detection Latency:** Instant (OS events) vs 2-second polling
- **CPU Usage:** Minimal (idle when no changes)
- **UI Responsiveness:** Never blocked (background thread)
- **Batching:** Multiple rapid changes → single reload operation
- **Deduplication:** Duplicate events automatically filtered

**Scope Boundary:**
- Hot-reload applies to theme-file content and to `config.toml` only for
  reevaluating `theme.file`
- Other `config.toml` changes do not reload during runtime
- `keymap.toml` changes do not reload during runtime

## CLI Utility Mode

- `sinota --key-debug` MUST start a lightweight keyboard diagnosis mode instead
  of entering the normal workspace/bootstrap lifecycle.
- The utility MUST initialize terminal keyboard handling with the same raw-mode
  and keyboard-enhancement setup used by the runtime before reading keys.
- The utility MUST print, for each key press:
  - the raw terminal event
  - the Sinota-normalized key
  - a `keymap.toml` token string suitable for `keys = [...]`
- The utility MUST exit cleanly on `Esc` or `Ctrl+C`, restoring the terminal.

### 3.3 Render After Every Event
After processing any event (or on timeout):
- Redraw the viewport using cached data
- Cursor position is computed from current state

### 3.4 Resize Handling
- The UI layer MUST listen for terminal resize events (e.g., `Event::Resize { width, height }` from crossterm).
- On every resize:
  - Recompute the viewport area (width/height) from the UI backend (ratatui frame area).
  - Derive the effective wrap width in cells (viewport width minus gutters/indent/prefix as defined in `spec/40-rendering-pipeline.md` §4.2).
  - Propagate the wrap width to the headless core via `set_wrap_width(width_cells)` before the next render.
  - Issue a layout invalidation (`Invalidation::Layout`) so wrap/mapping caches rebuild at the new width.
- Wrap width MUST be clamped to at least 1 cell.

---

## 4. Shutdown Sequence

### 4.1 Graceful Shutdown
On receiving `Quit` command or interrupt signal:

1. **Save state** — If persistence enabled, save document (Phase J); log any save errors but continue shutdown. Pages that could not be saved, and only those, stay in the recovery artifact (§4.5)
2. **Restore terminal**:
   - Show cursor
   - Disable bracketed paste if it was enabled
   - Leave alternate screen
   - Disable raw mode
3. **Exit process** — Return success code

### 4.2 Panic Recovery
The application SHOULD use a panic hook to restore terminal state:
- Even on panic, terminal MUST be restored to usable state
- User should not be left with broken terminal

### 4.3 Signal Handling
Handle common signals gracefully:
- `SIGINT` (Ctrl+C): Trigger shutdown sequence
- `SIGTERM`: Trigger shutdown sequence

### 4.4 Auto-Save (Optional)
The application MAY auto-save after structural changes to reduce data-loss risk.
- During ordinary autosave, the runtime prepares save payloads on the event-loop
  thread and performs page-file writes on a background worker, keeping the
  ordinary write path off the render-critical event loop. This does not make
  manual or shutdown saves asynchronous: those paths flush/wait for pending
  autosaves and complete their required saves before returning or shutting down.
- Trigger commands: `SplitBlock`, `MergeWithPrevious` (DeleteBackward at block start), `Indent`, `Outdent`
- Debounce: At most one auto-save per 5 seconds since last save trigger
- Scope: Save only affected pages if supported; full-document save is acceptable
- Errors: Log auto-save errors at warning level and show the alert of
  `96-file-reload.md` §4.4; do not block user flow. The other pages are still saved
- Every dirty page is saved without a further edit, also one which was already dirty
  when the workspace was opened: a recovered page (§4.5) or a new journal page whose
  first save failed (§2.1.0). The idle time then starts when the workspace is opened
- Dirty tracking for auto-save eligibility MUST be command-based and mode-independent:
  Select-mode mutating commands are included.
- Optional Git follow-up: when `git.auto_commit_push_on_autosave` is enabled
  and the autosave succeeds, the runtime MUST schedule a background Git
  commit-and-push using the configured Git commit message.
- Autosave-triggered Git work MUST start only after the file save completes
  successfully and MUST NOT block the editor event loop. Pages that cannot be
  written do not hold it back if other pages were saved.
- If a Git operation is already running when autosave succeeds, the runtime
  MUST queue at most one follow-up autosave Git sync; additional autosaves
  while queued/running coalesce into that single pending run.
- The runtime MUST clear the pending autosave Git sync flag only after a new
  Git batch start is confirmed. If start is rejected because another batch is
  already running, pending sync remains queued for the next opportunity.

### 4.5 Durability Recovery (Abnormal Exit)
- Runtime MUST persist a recovery artifact for unsaved dirty-page mutations.
- On abnormal exit, that artifact is used on next startup to restore unsaved local mutations.
- Recovery load happens before normal editing/reload flow continues.
- On clean shutdown, recovery artifact is cleared, unless pages could not be saved.
- While the workspace cannot be written, for example because its drive is disconnected, the
  artifact is kept in the local state directory (`95-persistence.md` §10.4). If shutdown
  leaves unsaved text there, or can store it nowhere, Sinota prints a message with the
  place or the cause to stderr after the terminal is restored. The exit code stays 0.
- Recovery is durability-oriented and does not introduce block-level trash/safety-net behavior.

---

## 5. Error Handling

### 5.1 Terminal Errors
If terminal operations fail:
- Attempt to restore terminal state
- Print error message to stderr
- Exit with non-zero code

### 5.2 Document Errors
If document operations fail during startup:
- Log error
- Start with empty document
- Notify user (status line or message)

### 5.3 Startup Git And Retained Auto-Stashes

- Startup Git failures, repository conflicts, and index conflicts do not abort
  workspace opening and do not disable editing.
- Sinota loads the final observable disk state after the complete Git batch.
- A failed auto-stash restoration retains the stash for external recovery.
- When Git integration is enabled, retained Sinota auto-stashes are detected
  before and after startup Git handling on every process startup and workspace
  switch, before the document becomes interactive.
- One persistent, dismissible aggregate error lists every affected root,
  repository path, retained-stash condition, and external recovery instruction.
- External recovery is recognised the next time the workspace is opened; live
  recovery detection during the current session is not required.
- Editing, autosave, and all Git operations remain available while the alert is
  present.
- A later Git operation MUST NOT automatically apply or remove any pre-existing
  retained stash.

---

## 6. Acceptance Tests

### S1 – Clean Startup and Shutdown
Given:
- Application starts
When:
- User presses Ctrl+Q (Quit)
Then:
- Terminal is restored to original state
- No error messages
- Exit code 0

### S2 – Startup Opens Journal
Given:
- No persisted data
When:
- Application starts
Then:
- Today's journal page is created and displayed
- Cursor is in first block
- User can immediately type

### S3 – Panic Recovery
Given:
- Application is running
When:
- An unexpected panic occurs
Then:
- Terminal is restored to usable state
- Error information is printed

### S4 – Keyboard Input Works
Given:
- Application is running
When:
- User types "Hello"
Then:
- Text appears in current block
- No lag or dropped characters

### S5 – Resize Updates Wrap Width
Given:
- Terminal width changes from 120 → 80 columns
When:
- A resize event is delivered
Then:
- The next render uses wrap width derived from the new terminal width
- Navigation/mapping reflects the new width (no stale 120-column behavior)
- Wrap/mapping caches are invalidated and rebuilt for the new width

### S6 – Crash Recovery Restores Unsaved Dirty Pages
Given:
- Unsaved dirty-page mutations exist
- Process exits abnormally
When:
- Application starts again
Then:
- The post-Git base document is loaded before recovery is applied
- Recovery artifact is loaded before normal interaction
- Unsaved page state is restored
- Restored pages are marked dirty and saved by autosave without a further edit

### S7 – Startup Git Precedes The Document Snapshot

Given:
- Startup Git changes one or more workspace files
When:
- The workspace becomes interactive
Then:
- The complete Git batch finished before document loading
- The document was loaded once from the final post-Git disk state
- No bootstrap watcher event was required for consistency

### S8 – Failed Auto-Stash Restoration Remains Recoverable

Given:
- A dirty journal is placed in a startup auto-stash
- Stash restoration fails
When:
- Startup continues
Then:
- The retained stash is not dropped or modified
- The base document matches the final journal file on disk
- Editing remains available
- A persistent actionable recovery error identifies the affected root

### S9 – Workspace Switch Uses Startup Consistency

Given:
- The user switches to a workspace with startup Git enabled
When:
- The target workspace opens
Then:
- Its complete Git batch precedes its single document load
- The same retained-stash detection and alert rules as process startup apply

### S10 – Launching Terminal Shows Startup Progress

Given:
- Sinota starts with a configured workspace in an interactive terminal
When:
- Startup prepares the workspace, optionally runs startup Git, loads the
  document, and enters the TUI
Then:
- A separate, flushed progress line identifies each operation before it starts
- Disabled or inapplicable operations have no misleading progress line
- All progress precedes raw mode and alternate-screen entry
- The lines use the effective language and do not clear the terminal
- Redirected stdout, utility modes, and in-TUI workspace switches emit no
  startup progress; existing errors and alerts remain available

---

## 7. Open Questions (Deferred)
- Command-line arguments (--help, --version, --file)
- Configuration file location and format
- Session restoration (last cursor position)

---

## End of Spec
