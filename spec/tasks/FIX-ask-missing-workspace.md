# FIX-ask-missing-workspace — Ask before creating a known workspace anew

Initiative: none · Risk: risky: startup and switching decide here what is created on disk

## Goal

If the drive of a known workspace is not connected, Sinota asks instead of creating an empty
workspace in the folder left behind, whose files the drive would hide later.

## Context

- Specs: `spec/97-workspace-management.md` §4 step 5, §5.2 and §5.4
- Code: `prepare_startup_workspace_with_fallback` (`src/app/bootstrap.rs`) and the handling of
  its `refusal`; `submit`, `requires_directory_confirmation` and the pending confirmation
  (`src/ui/workspace_switcher.rs`); `src/app/runtime/input_dispatch/dialogs.rs`; the
  confirmation in `src/app/runtime/render_cycle/overlays.rs` and `statusbar.rs`; `locales/`
- Cause: `submit` switches to a recent item without a check, and a start opens `last_opened`
  the same way. `ensure_workspace_dir` then creates all folders.
- Reproduced for the switch: with the folder of a recent workspace missing or empty, Sinota
  opens a new workspace there without any message. For the start, found by reading.

## Acceptance Criteria

1. Choosing a recent item whose folder is missing or holds no page file opens the
   confirmation with a text of its own. Nothing is created or saved before the answer.
2. The same applies to such a path in the path input, if it is `last_opened` or in `recent`.
3. A start with such a `last_opened` opens the switcher in startup selection mode with the
   confirmation. Nothing is created on disk and `workspaces.toml` is unchanged.
4. `Enter` opens the workspace if it holds page files now, otherwise it creates a new one.
   `Esc` returns to the dialog and keeps the entry; from there, `Esc` quits as before in
   startup selection mode.
5. Empty `pages/`, `journals/` and `.sinota/` folders do not count as page files. A journal
   does, also in a folder of its year, and so does a page in the root of the workspace.
6. The search ends at the first page file, so a large workspace does not open more slowly.
7. A refused format marker still comes first. The first start without `last_opened`, unknown
   paths and folders which hold page files behave as before.
8. The text names the path and the drive which may be disconnected, in English and German.

## Tests

- Switcher: beside the present tests in `src/ui/workspace_switcher.rs` and the dialog tests in
  `dialogs.rs`.
- Startup: beside `startup_with_last_opened` in `src/app/bootstrap.rs`, with a look at the
  folder and at `workspaces.toml`.

## Out of Scope

- A folder left behind which holds page files of an earlier start.
- Moving a page into such a workspace (backlog).
