# Concept: Terminal-Mediated Paste On Windows (Deferred Option D)

**Status:** Non-canonical draft for a future initiative. It does not change
`spec/70-clipboard-integration.md`; delete it once the initiative is created.

## Context

Initiative 168 added terminal-mediated paste: `Event::Paste` is routed to
`RootInputEvent::Paste` and dispatched as `PasteFromClipboard` (Edit) or
`PasteBlocksFromClipboard` (Select), with an event-payload fallback for remote
sessions. See `spec/70-clipboard-integration.md` §5.5.

That capability is inert on Windows. Initiative 168 was closed with options A
and B: the specs now declare terminal-mediated paste POSIX-only, and
`EnableBracketedPaste` / `DisableBracketedPaste` are compiled out on Windows.
This note records the deferred option D, which would make it work on Windows.

## Why It Does Not Work On Windows

`crossterm` 0.28.1 selects `WindowsEventSource` on Windows
(`src/event/read.rs`). That source reads WinAPI `INPUT_RECORD` values and only
handles `InputRecord::KeyEvent` and `InputRecord::MouseEvent`. There is no ANSI
parser on the Windows input path, so nothing can assemble
`ESC[200~ ... ESC[201~` into an `Event::Paste`. `Event::Paste` is therefore
unreachable on Windows by construction, independent of the `bracketed-paste`
feature, which is enabled by default.

`EnableBracketedPaste::execute_winapi` returns `ErrorKind::Unsupported`
explicitly. Over an ANSI-capable stdout, however, the escape sequence is still
written, which causes the secondary defect below.

Upstream references:

- crossterm issue #737 "Bracketed paste doesn't work on windows" — open.
- crossterm issue #962 "Bracketed paste interference on Windows" — enabling the
  mode adds a spurious `CONTROL` modifier to the `Enter` key event.
- crossterm PR #1030 "feat: add ANSI parsing support on Windows (VT input
  hybrid)" — not merged. Adds `try_enable_vt_input()`, fixes
  `enable_mouse_capture()` to OR its flags instead of replacing them, and feeds
  unicode characters from key records into the ANSI parser. Reported as verified
  on Windows Terminal, with a legacy fallback when VT input is unavailable.
- microsoft/terminal issue #17656 — confirms the Windows side already produces
  the bracketed paste sequences once an application has set `?2004h`, but
  delivers them as VT encoded key press records rather than as a byte stream.
  This is exactly the input shape PR #1030 consumes.

## Observed Symptom Before A + B

In Select mode, a Windows Terminal `Ctrl+V` gesture appeared to do nothing, then
switched Sinota to Edit mode and inserted the clipboard content character by
character, visibly slowly.

Explanation: Windows Terminal consumes `Ctrl+V` as its own paste action and
types the clipboard into the console as synthetic key records. In Select mode
printable characters map to `KeyAction::None`
(`src/ui/tui/runtime.rs:unmatched_key_action` only inserts in Edit mode), so the
first line is discarded. The first newline then triggers the Select-mode `Enter`
binding, declared in `src/ui/command_registry_static.rs` for
`enter_edit_from_selection`, which switches to Edit mode with the cursor at the
end of the selected block. Every remaining character then runs as its own
`Command::InsertText` through pipeline, transaction recording, and render, which
accounts for the slowness.

## Option D

Adopt a `crossterm` version that carries PR #1030, or an equivalent VT input
implementation.

Required changes beyond the dependency itself:

1. Remove the `#[cfg(not(windows))]` guards around `EnableBracketedPaste` in
   `src/app/runtime/terminal.rs` and `DisableBracketedPaste` in
   `src/app/entry_helpers.rs`.
2. Revert the platform statements introduced by option A:
   `spec/70-clipboard-integration.md` §5.5 "Platform scope",
   `spec/90-application-lifecycle.md` §2.3 Windows prohibition, and the Windows
   sentence in `spec/50-command-model.md` §5.4.
3. No change to the application-side route. `Event::Paste` ->
   `RootInputEvent::Paste` -> `dispatch_terminal_paste` already carries the
   payload and the discard rules.

None of this happens automatically when upstream ships a fix. The guards from
option B suppress the enable sequence, so without step 1 the fix stays
ineffective.

## Limitation That Option D Does Not Remove

`Ctrl+V` still never reaches the application on Windows Terminal. The terminal
claims the key for its own paste action. What option D restores is the paste
*gesture*, because the terminal's own paste action then produces a bracketed
sequence that becomes `Event::Paste`. The in-application binding of `Ctrl+V` to
`paste_from_clipboard` remains unreachable on Windows Terminal, so a paste
command that the user triggers directly still needs a binding the terminal does
not claim, currently `Alt+V` in `%APPDATA%\sinota\keymap.toml`.

## Decision Needed Before Starting

Whether to depend on an unmerged upstream branch. The options are to wait for a
`crossterm` release containing #1030, to pin a fork or `[patch.crates-io]`
entry, or to implement the VT input path in Sinota's own input layer. The first
is the only one without a maintenance burden; the second is what several
downstream projects did in the interim.

## Verification Once Implemented

On Windows Terminal, a paste gesture in Edit mode must produce one undo
transaction, and in Select mode must insert blocks, in both cases without a mode
switch and without character-by-character insertion. On a console host without
VT input, startup must still succeed and paste must degrade to the printable
character route without an error.
