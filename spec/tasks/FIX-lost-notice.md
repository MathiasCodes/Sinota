# FIX-lost-notice — Keep notices which another alert replaces

Initiative: none · Risk: normal

## Goal

The user always sees where unsaved text went: a conflict notice is not lost if another alert
arises before the next frame.

## Context

- Specs: `spec/20-editor-interaction.md` §4.13 (last item), `spec/96-file-reload.md` §4.3
- Code: `show_notice`, `show`, `alert_frame_drawn` (`src/app/runtime/save_alert.rs`), its
  caller in `src/app/runtime/render_cycle/statusbar.rs`; `set_status_error` and
  `set_status_warning` (`src/core/commands/executor/core.rs`) are called directly in many
  places
- Cause: a direct call replaces the status alert. `alert_frame_drawn` then drops the notices
  which were not part of the drawn alert. Only failed saves are announced again.
- Reproduced: after a conflict notice, `set_status_error("git failed")` and a drawn frame,
  the notice never appears.

## Acceptance Criteria

1. In the reproduction, the next frame shows the Git error and the conflict notice together,
   whichever part of Sinota has set the other alert.
2. The level is an error if one of the shown alerts is one.
3. A notice which a frame has shown is not shown again. Dismissing the alert box or a hidden
   alert box behaves as before.
4. An alert without a waiting notice is shown unchanged.
5. The idle loop draws the frame without input.
6. If the alert box is too small for all alerts, only the notices drawn completely count as
   shown. The others appear once there is room, for example after the first was dismissed. So
   far, `alert_frame_drawn` counts all of them if the first alert is complete.
7. If a conflict ends before its error was drawn, `end_conflict` removes only its own flash
   message, not one which another part has set meanwhile, for example `[Theme Reloaded]`.

## Tests

- Criteria 1 to 4, 6 and 7 next to the existing tests of `save_alert.rs` and the status bar.

## Out of Scope

- Keeping other alerts, for example of commands, which replace each other.
