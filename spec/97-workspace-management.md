# Workspace Management & Switching

## Depends on
  - 15-configuration.md (global config loading)
  - 50-command-model.md (command execution)
  - 90-application-lifecycle.md (startup sequence)
  - 95-persistence.md (workspace directory layout)

---

## 1. Goals & Non-Goals

### Goals
- Provide a lightweight workspace switcher with recent workspaces
- Persist the last opened workspace and a recent list
- Set terminal title to "<workspace-name> - Sinota"
- Avoid creating a workspace or workspace directory before the user has
  explicitly chosen a target path on first run
- Support quick switching between recent workspaces
- Allow an opened workspace to load workspace-local Markdown directory mounts
  as additional content roots (see `spec/147-mountable-markdown-directories.md`)

### Non-Goals
- Workspace migration or auto-import from old configs
- Filtering/search over recent list
- Multiple active workspaces or tabs
- Per-workspace configuration (still future)
- Treating mounts as separate active workspaces; a mount has no workspace
  switcher identity, journals, recent targets, or terminal title

---

## 2. Workspace State File

### 2.1 Location
The workspace state file is stored next to the global config file.

- Linux/macOS: `$XDG_CONFIG_HOME/sinota/workspaces.toml`
- Fallback: `$HOME/.config/sinota/workspaces.toml`
- Windows: `%APPDATA%\sinota\workspaces.toml`
- Ultimate fallback: `./workspaces.toml`

### 2.2 Format (TOML)
```toml
version = 1
last_opened = "/home/user/notes"
recent = [
  "/home/user/notes",
  "/home/user/notes-archive",
  "/mnt/data/work"
]
```

### 2.3 Rules
- `last_opened` is the workspace opened on startup.
- `recent` stores unique workspace paths, most-recent first.
- No maximum length is enforced.
- Paths are stored as absolute paths.
- Environment variables are expanded when resolving paths.
- On Linux/macOS, a leading `~` in a manually entered workspace path resolves
  to the current user's home directory.
- Relative input paths are resolved against the current working directory.

> **Rationale:** Workspace selection is state-file driven (`workspaces.toml`) and workspace switching is a hard reload. Storing only the workspace path in global config was rejected (poor recent-workspace UX). Soft switching with partial reinitialisation was rejected (state consistency risks).

### 2.4 Write Behavior
- On successful startup into a concrete workspace, update the state file to
  ensure `last_opened` is set.
- On successful workspace switch, update `last_opened` and move the path to the
  front of `recent`.
- If the state file is missing or invalid, fall back to defaults and overwrite
  only after the user has successfully opened or created a workspace.

### 2.5 Boundary To Workspace-Local UI State
- The global `workspaces.toml` file tracks recent workspaces only.
- Workspace-local UI history, such as Quick Open recent targets, is stored
  inside the active workspace under `.sinota/`.
- Quick Open pinned pages are the same kind of workspace-local UI state and are
  also stored under `.sinota/`, currently in `.sinota/ui_state.toml`.
- Workspace-local UI state does not change workspace-switching semantics and is
  not shared across workspaces.
- Missing or unreadable workspace-local UI state falls back to feature-local
  empty defaults and must not block startup or switching into the workspace.

### 2.6 Workspace Format Marker

The workspace format marker states the data format of a workspace's own
files. Its version is independent of the application version in
`Cargo.toml`.

- Location: `<workspace>/.sinota/workspace.toml`. Mount roots carry no
  marker; the workspace marker covers them.
- Format: TOML with an integer `format_version`. Sinota supports exactly
  version `1`; there is no migration. Other keys are ignored.

  ```toml
  format_version = 1
  ```

- The marker is versioned with the workspace: it is not a Git-ignored
  internal file (`spec/85-git-integration.md` §2.4).

Classification when a workspace is opened:

| Marker state | Result |
|---|---|
| File missing | Existing v1 workspace (or a new one): opens; Sinota adds the marker |
| `format_version = 1` | Opens normally |
| Integer greater than `1` | **Newer:** refused |
| Unreadable: I/O error other than not-found, invalid TOML, key missing, not an integer, or less than `1` | **Unreadable:** refused |

Rules:
- The marker is checked after a workspace path has been selected and before
  anything is written to the workspace: before the directory is created,
  before the log file is reset, before workspace-local UI state, crash
  recovery, startup Git and the document load, and before `workspaces.toml`
  records the workspace as opened.
- A refused workspace is not opened and nothing in it is written. The message
  names the workspace path, the found value (or the read error) and the
  supported version `1`, and tells the user to open the workspace with a
  newer Sinota or to choose another workspace.
- A missing marker is added only after the startup Git batch, so that a
  marker arriving by Git pull is not blocked by an untracked local file. If
  the startup Git batch changed the marker, it is classified again before
  the document load; a refusal at that point stops the opening with the same
  message.
- Adding the marker changes no page and no other file. It is written with
  the normal staged-save write. If the write fails, the workspace still
  opens, the failure is logged as a warning, and the next opening tries
  again.
- An existing marker is never rewritten.
- **Known limit (Alpha):** the marker is checked when a workspace is opened,
  not when a page is moved into another workspace. The move-to-workspace
  command (`95-persistence.md`, Move to Another Workspace) writes into a
  target with a newer or unreadable marker. This is documented in the README
  and not fixed before the Alpha.

---

## 3. Workspace Name

- The workspace name is derived from the last path element (basename).
- Path separators (`/` and `\`) are removed before display.
- If the derived name is empty, use `Sinota`.

---

## 4. Startup Behavior

1. Load global configuration (`config.toml`).
2. Load workspace state (`workspaces.toml`).
3. Determine startup path:
   - If `last_opened` is present, attempt normal startup into that workspace.
   - Else if the `recent` list contains selectable entries, open the workspace
     switcher dialog and keep the recent list available.
   - Else enter first-run workspace selection mode by opening the workspace
     switcher dialog with focus in the path input.
4. In first-run workspace selection mode:
   - Sinota MUST NOT create a workspace directory automatically.
   - Sinota MUST NOT create `journals/`, `pages/`, `.sinota/`, or any other
     workspace files or directories before the user confirms a path.
   - Sinota MUST NOT set a concrete workspace terminal title yet.
   - Normal document loading, journal opening, and file watcher startup are
     deferred until a workspace has been successfully opened or created.
   - The user MUST be able to abort startup selection and quit the application
     directly from the dialog.
5. After a workspace has been selected, check its format marker (§2.6).
   If the startup workspace from `last_opened` is refused:
   - Sinota opens the workspace switcher in startup selection mode (as in
     step 4, nothing is created or written in any workspace) and shows the
     refusal message inline.
   - `last_opened` and `recent` stay unchanged, so a newer Sinota opens the
     workspace again.

   If the folder of the startup workspace is missing or holds no page file,
   Sinota also opens the workspace switcher in startup selection mode and
   asks as described in §5.4. Nothing is created or written, and `last_opened`
   and `recent` stay unchanged, until the user has answered.
6. After a workspace has been selected and validated:
   - Set terminal title to "<workspace-name> - Sinota".
   - Ensure workspace directory exists (create if needed).
   - Load document from workspace, including any configured Markdown directory
     mounts from `<workspace>/.sinota/mounts.toml`.
   - Restore workspace-local UI state for that workspace using feature-local
     fallback rules before overlay features such as Quick Open are first used.
   - Start file watchers for the workspace and all configured mount roots.

---

## 5. Workspace Switching

### 5.1 Command and Keybinding
- Command: `SwitchWorkspace`
- Default keybinding: `Ctrl+K w`

### 5.2 Dialog UI
- Small modal dialog with two regions:
  1. **Recent list** (top) — focus by default
  2. **Path input** (bottom)
- Recent list shows paths in most-recent-first order.
- If the dialog is opened because no usable startup workspace is available,
  initial focus is the path input instead of the recent list.
- The workspace switcher is a workflow dialog and follows the shared workflow
  dialog conventions from `spec/20-editor-interaction.md` §11.4.
- `Up` / `Down` are the primary focus traversal keys.
- While the recent list has focus, `Up` / `Down` navigate inside the recent
  list.
- `Down` on the last recent item moves focus to the path input.
- `Up` in the path input moves focus back to the recent list.
- Enter on a recent item switches immediately, unless its folder is missing or
  holds no page file (§5.4).
- Delete on a selected recent item removes that path from the recent-workspace
  list only; it MUST NOT delete the workspace directory on disk.
- Removing a recent item updates `workspaces.toml` immediately.
- If the removed item matches `last_opened`, Sinota clears `last_opened`
  instead of silently promoting a different workspace to automatic startup.
- Path input is secondary and accepts manual entry.
- `Tab` has no focus-traversal meaning in this dialog.
- `Tab` in the path input triggers filesystem autocomplete for the next segment.
  - On Linux/macOS, autocomplete resolves a leading `~` against the current
    user's home directory before reading candidate entries.
- The path input uses the shared single-line text-input component from
  `spec/20-editor-interaction.md` §11.4.
- The user may move the text cursor within the path input via `Left` / `Right`
  and `Home` / `End`, insert text at the cursor position, and use
  `Backspace` / `Delete` with ordinary single-line input semantics.
- Enter in the path input switches to the entered path.
- In the normal in-app workspace switcher, `Esc` cancels and closes the dialog.
- In startup selection mode before any workspace is active, `Esc` aborts the
  startup selection flow and quits Sinota.
- While the workspace switcher is open, the global status bar shows the
  currently available keyboard actions for the active dialog state.
- A framed help box is rendered below the recent-list region.
  - When the recent list has focus, the help text explains the purpose of the
    recent-workspace list.
  - The help text is explanatory only and does not list keyboard shortcuts.
  - Suggested copy:
    - English: `Select a workspace from the recent list.`
    - German: `Wählen Sie einen Arbeitsbereich aus der Liste der zuletzt verwendeten Arbeitsbereiche.`
- A framed help box is rendered below the path-input region.
  - The help text explains that the user may enter the path to an existing
    workspace or to an empty or new directory that should become a workspace.
  - The help text is explanatory only and does not list keyboard shortcuts.
  - Suggested copy:
    - English:
      `Enter the path to an existing workspace, or to an empty or new directory that should be used as a workspace.`
    - German:
      `Geben Sie den Pfad zu einem bestehenden Arbeitsbereich oder zu einem leeren bzw. neu anzulegenden Verzeichnis ein, das als Arbeitsbereich verwendet werden soll.`
- All user-visible workspace-switcher texts, including help text, empty-state
  text, and confirmation copy, MUST be provided through i18n translation keys.
- German UI copy uses the established product term `Arbeitsbereich` for
  `workspace`.

### 5.3 Switch Execution (Hard Reload)
On successful selection:
1. Auto-save dirty pages.
2. Stop file watcher for current workspace.
3. Replace current application state with a fresh startup sequence using the
   new workspace (hard reload).
4. Update terminal title to the new workspace name.
5. Persist workspace state (`last_opened`, `recent`).

Restore guarantee after switch:
- After a successful hard reload into the new workspace, workspace-local UI
  state is re-read from the new workspace only.
- Quick Open pinned pages and recent-target history therefore follow the target
  workspace rather than the previously active workspace.
- Failures in workspace-local UI-state restoration must not roll back the
  successful workspace switch; they degrade only the affected UI-state feature
  to its empty default.

### 5.4 Error Handling
- If the selected path is empty, show an inline error and keep the dialog open.
- If creating or opening the workspace directory fails, show an error and
  abort the switch (remain in current workspace).
- If a page cannot be saved, save the other pages, show an error naming the page
  and abort the switch.
- If a page with a save conflict cannot be read or its conflict copy cannot be
  written, show an error and abort the switch. After any aborted switch the
  current workspace resolves open save conflicts as usual
  (`96-file-reload.md` §4.3).
- If the target workspace's format marker is refused (§2.6), show the
  refusal message inline and abort the switch before step 1 of §5.3; the
  current workspace stays active and `workspaces.toml` is unchanged. In
  startup selection mode the dialog stays open with the message.
- If the target lies on a disconnected drive of the current workspace or of one
  of its mounts, show an inline error which names the disconnected folder and
  abort the switch before step 1 of §5.3 (`96-file-reload.md` §4.2).
- If the selected path is a known workspace, that is `last_opened` or an entry
  of `recent`, and its folder is missing or holds no page file, its drive is
  probably disconnected. Sinota MUST ask before it creates anything there. This
  applies to a recent item, to the same path in the path input and at startup.
  - A page file is a Markdown file which loading would read as a local page or
    journal. Empty `pages/`, `journals/` and `.sinota/` directories alone, as an
    earlier start without the drive leaves them, are no page file. A subfolder of the
    journals directory which cannot be read counts as holding one, unless it belongs to
    the operating system (`95-persistence.md` §2.1).
  - The message names the path and says that its drive may be disconnected. It is
    shown like the confirmation for a non-empty directory below, with the same
    actions.
  - `Enter` checks the folder again. If it holds page files now, the workspace is
    opened as usual; otherwise Sinota creates a new workspace there.
  - `Esc` returns to the dialog. The entry stays in the recent list.
- If the selected path points to a directory that does not exist yet, Sinota
  MAY create it after the user confirms the switch.
- If the selected path points to an existing empty directory, Sinota MAY treat
  it as a new workspace without additional confirmation, unless it is a known
  one (see above).
- If the selected path points to an existing non-empty directory that already
  looks like a Sinota workspace, Sinota MAY open it directly.
- If the selected path points to an existing non-empty directory that does not
  appear to be a Sinota workspace, Sinota MUST ask for confirmation before
  proceeding.
  - The confirmation warns that the selected directory is not empty and does
    not appear to be a Sinota workspace.
  - The confirmation is rendered as part of the workspace dialog layout,
    replacing the normal help area instead of overlapping the recent/path
    boxes.
  - The confirmation message explains the risk/meaning only; the available
    `Enter` / `Esc` actions are shown in the global status bar, not inside the
    confirmation copy.
  - The confirmation area MUST size itself to the wrapped localized message so
    the full title and message remain visible in narrower terminals.
  - While the confirmation is active, the status bar MUST show the available
    actions for continuing and cancelling.
    - Default actions:
      - `Enter`: continue and use the directory
      - `Esc`: cancel and return to the path input with the path preserved
  - Confirming allows Sinota to initialize the directory as a workspace.
  - Cancelling returns to the workspace dialog with the entered path preserved.

### 5.5 Workspace Detection Heuristics
- A directory is considered to "look like a Sinota workspace" if at least one
  of the following is true:
  - it contains a `.sinota/` directory
  - it contains the configured `journals/` directory
  - it contains the configured `pages/` directory
- The heuristic is intentionally permissive and only gates whether a
  confirmation dialog is required.
- The heuristic does not validate workspace correctness exhaustively.

---

## 6. Compatibility Notes

- No migration from `workspace.path` is performed.
- The old config field is removed; the workspace state file is authoritative.
- This does not change the Markdown persistence format for pages.
