# Rendering Error Handling & User Notification

## Purpose
Prevent rendering-related panics from crashing the TUI by detecting invalid wrap/mapping states, recovering gracefully, and informing the user while logging enough detail for debugging.

## Scope
- Wrap/mapping layer (`render::wrap`) and viewport renderer (`ui::renderer`).
- TUI user-facing messaging and crash logging.
- Applies to focused and non-focused render modes.

## Requirements
1. **No panics in render pipeline:** Functions that transform offsets or wrap text must not panic on malformed data (e.g., out-of-range offsets, inverted ranges, empty rows). They must clamp/skip and return a recoverable error.
2. **Result-based API:** `WrappedBlock` creation and mapping helpers return `Result<WrappedBlock, RenderError>` where `RenderError` carries a concise reason and block id.
3. **Renderer fallback:** When a block render returns `RenderError`, the viewport shows a single placeholder row: `"⚠ render error — block hidden (see log)"` without bullet/indent styling. Rendering continues for other blocks; cursor skips the placeholder.
4. **Logging:** Each `RenderError` is appended to the application log `sinota.log` (location and lifecycle: `spec/90-application-lifecycle.md` §2.1.2) with timestamp, block id, reason, and revision. File is created if missing; failures to write are non-fatal but surfaced to stderr once per session.
5. **Panic hook integration:** The existing panic hook also logs to `sinota.log` before delegating to the original hook, at `error` level. The entry consists of one `PANIC` line with the panic message and source location (`file:line:column`, when available), followed by a backtrace that is always captured, independent of `RUST_BACKTRACE`. Each backtrace line is written as an indented continuation line (starting with whitespace) directly below the `PANIC` line, so it is not mistaken for a separate event. Frames may lack file and line information in release builds.
6. **Alert box signal:** When a render error occurs, set/replace the active warning
   in the Alert Box with: `"Render issue logged; block hidden"`. The alert persists
   until dismissed (`DismissAlerts`) or application exit.

## Non-Goals
- Persistence of error state between sessions.
- UI for viewing the log inside the TUI.

## Acceptance Criteria
- R1: Rendering a block with malformed wrap/mapping data does not panic; UI shows the placeholder row and other blocks render normally.
- R2: Log file contains an entry with timestamp, block id, reason, revision after R1 scenario.
- R3: Panic triggered anywhere in the app appends a log entry then restores the terminal (existing behavior), and the panic message appears on stderr.
- R4: Alert Box warning appears for render errors and remains visible until
  explicit dismiss or application exit.
- R5: Unit/acceptance tests cover clamp behavior for newline-boundary offsets and out-of-range visual positions without crashing.

---
