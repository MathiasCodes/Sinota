# Clipboard Integration

## 1. Goals

- Provide clipboard **copy/cut** for selected text in **Edit mode**.
- Provide clipboard **copy/cut** for selected blocks in **Select mode**.
- Provide clipboard **paste**:
  - Edit mode: insert clipboard text into block.
  - Select mode: insert clipboard Markdown as new block(s).
- Use **GitHub-compatible Markdown** for clipboard serialization.
- **Extract tables and links from HTML clipboard** and convert to Markdown format.

## 2. Non-Goals

- Full rich-text or HTML clipboard rendering (only table and link extraction).
- Cross-application paste formatting beyond Markdown, table extraction, link extraction, and image paste.

## 3. Clipboard Format

- **Primary format:** GitHub-flavored Markdown text.
- **Block serialization (Select mode):** Always `- ` bullet Markdown (GitHub-compatible).
- **Indentation rules for nested blocks:** Use 4 spaces per level in clipboard text.
- **Clipboard image paste:** Images are saved as PNG with default alt-text `image`.

> **Rationale:** `PasteFromClipboard` inspects clipboard content and routes to image or text insertion automatically within one command. Separate explicit image/text paste commands were rejected (higher user and keymap complexity). Text-only paste with image loss was rejected (surprising data loss).
> **Rationale:** PNG is always used for clipboard image encoding. Preserving the original format (JPEG, BMP, etc.) was rejected (complex format detection, inconsistent file extensions). Empty alt-text was rejected (accessibility violation). Interactive alt-text prompts were rejected (friction for quick capture).

### 3.1 HTML Clipboard Format (Paste Only)

When pasting, Sinota checks for HTML content in the clipboard in addition to plain text.
If HTML is present and contains a usable table (`<table>` with rows and cells), the first
usable table is converted to a GitHub-compatible Markdown table before insertion. If no
usable table is present but the HTML contains links (`<a href="...">text</a>`), links are
converted to Markdown link syntax (`[text](url)`) before insertion.

**Rationale:** Many applications (Outlook, TFS, Jira, Confluence, browsers) copy both HTML
and plain text to the clipboard. The HTML format preserves table structure and link URLs
that are lost in plain text.

**Conversion rules:**
- Prefer HTML table conversion before HTML link extraction.
- Convert only the first usable HTML table.
- Parse table rows from `<tr>` and cells from `<th>` / `<td>`.
- If the table contains an explicit header row (`<th>`), use it as the Markdown header.
- If no explicit header exists, use the first row as the Markdown header.
- Ignore visual styling such as fonts, colors, borders, widths, and alignment.
- Normalize cell whitespace, decode HTML entities, and preserve links inside cells as
  Markdown links where possible. Whitespace normalisation (runs of whitespace become
  one space, cell ends are trimmed) applies to cell text and link labels only; a link
  target is written exactly as in `href`, so spaces or tabs inside a URL are kept.
- Complex table layout features such as `rowspan` and `colspan` are not required in v1.
- Extract `<a href="URL">TEXT</a>` patterns from HTML.
- Convert to `[TEXT](URL)` Markdown syntax. When URL contains a space, a tab
  or an unbalanced `(` or `)`, write `[TEXT](<URL>)` instead
  (`spec/60-content-formatting.md` §4.4.3), provided URL contains no `<`, `>`
  or line break; otherwise keep `[TEXT](URL)`. This applies to links in table
  cells as well.
- Preserve surrounding text (non-link content uses plain text fallback).
- If HTML contains no usable table or links, fall back to plain text clipboard content.
- If plain text contains at least two non-empty tab-separated rows with the same column
  count of two or more, convert it to a Markdown table using the first row as the header.

**Example:**
- HTML clipboard: `<a href="http://example.com/123">Issue 123</a>: Fix bug`
- Plain text clipboard: `Issue 123: Fix bug`
- Result after paste: `[Issue 123](http://example.com/123): Fix bug`
- HTML clipboard: `<a href="http://host/A Guide.html">Guide</a>`
- Result after paste: `[Guide](<http://host/A Guide.html>)`
- HTML clipboard: `<table><tr><td>Name</td><td>Status</td></tr><tr><td>Ada</td><td>Done</td></tr></table>`
- Result after paste:
  ```markdown
  | Name | Status |
  | ---  | ---    |
  | Ada  | Done   |
  ```

**Platform-specific behavior:**
- **Native Windows/Linux:** `arboard` crate reads HTML clipboard directly.
- **WSL2:** The WSL clipboard bridge only supports plain text. Sinota uses a PowerShell
  fallback to read HTML from the Windows clipboard via .NET `System.Windows.Forms.Clipboard`.
  This adds ~0.5-1s latency on first paste but enables full HTML link extraction.
- **Linux CLI priority/fallback (best-effort):** For plain-text paste on Linux,
  Sinota tries CLI tools for the explicit CLIPBOARD selection first (`wl-paste`,
  `xclip`, `xsel`) before the primary backend. This avoids stale backend reads on
  Wayland/KDE where the backend can return Sinota's last written text after another
  application updated the clipboard. If both explicit CLIPBOARD CLI access and the
  backend fail or return empty, Sinota may try PRIMARY before treating paste as empty.
- **Linux image fallback (best-effort):** For image paste, if backend image access fails or
  reports no image, Sinota may try `wl-paste` MIME reads (`image/png`, `image/jpeg`,
  `image/webp`, `image/bmp`) and decode bytes via the existing image pipeline.

## 4. Commands

Commands:

- `CopySelection` — Copy selected text in Edit mode to clipboard.
- `CutSelection` — Copy selected text in Edit mode, then delete selection.
- `PasteFromClipboard` — Paste clipboard text into current Edit-mode block; clipboard blocks are inserted as blocks (§5.4).
- `CopyCodeBlockToClipboard` — Copy inline or fenced code from the current block in Edit or Select mode; retain the stable command ID `copy_code_block_to_clipboard`.
- `CopyBlockSelection` — Copy selected blocks (including subtree) in Select mode.
- `CutBlockSelection` — Copy selected blocks (including subtree) then delete them.
- `PasteBlocksFromClipboard` — Paste Markdown as new block(s) in Select mode.

## 5. Behavior

### 5.1 Edit Mode
- If character selection exists:
  - **Copy** copies selected text to clipboard.
  - **Cut** copies selected text then deletes it (cursor moves to selection start).
- Without a character selection, ordinary Copy/Cut are no-ops, including when
  the cursor is inside code. They MUST NOT replace clipboard contents.
- **Copy Code (`CopyCodeBlockToClipboard`)** is separate from ordinary Copy,
  even when a character selection exists. It considers the cursor's block, not
  the selected characters or child blocks.
- If the cursor is inside a recognised inline-code span (including either
  backtick), or on the content or either fence line of a fenced snippet, copy
  that whole code occurrence immediately.
- Otherwise use the same block-local selection as in §5.2: copy the sole code
  occurrence immediately or offer a chooser when several exist. With no code
  occurrence, leave the clipboard untouched and show a short status warning.
- **Paste** inserts clipboard text at cursor:
  - If selection exists and the trimmed clipboard text is exactly one bare external link (`spec/60-content-formatting.md` §4.4.2, including `mailto:`, `tel:`, configured schemes and bare e-mail addresses), preserve the selected text as Markdown link alias and insert `[selected text](target URI)` instead of replacing the selection with the raw text. The target URI is the link text; a bare e-mail address becomes `mailto:` followed by the address.
  - If selection exists and clipboard text is not exactly one bare external link, replace selection (use existing replace logic).
  - Otherwise, if the clipboard content is blocks (§5.3), insert them as blocks (§5.4).
  - Otherwise insert at cursor.
  - **HTML link extraction:** If HTML clipboard contains links, convert to Markdown (see §3.1).
  - **Table extraction:** If HTML clipboard contains a usable table, convert it to Markdown
    before link-only extraction. If no usable HTML table exists, tab-separated plain text may
    be converted to a Markdown table before plain text fallback.
  - A successful paste MUST be visible in the very next render cycle without
    waiting for another input event, mouse event, or autosave tick.
- Clipboard failures should be handled gracefully (no crash) and surface a status-bar
  error alert to the user.
- **Undo/Redo**: Paste and Cut operations MUST be undoable via `Undo` command (Ctrl+Z) and redoable via `Redo` command (Ctrl+Y).
  - Copy operations do not modify document state and are not undoable.

### 5.2 Select Mode
- **Copy** serializes selected block(s) (including children) to Markdown.
  - A block whose text leaves a fenced snippet open gets a closing line ` ``` ` after its
    text, as in a saved page (`spec/95-persistence.md` §9.4). Otherwise pasting would read
    the blocks after it as code. The copied block itself stays unchanged.
- **Cut** copies then deletes selected block(s).
- If no block is selected: Copy/Cut/Paste are no-ops.
- **Copy Code** considers only the one selected real block's own stored text,
  not its children. It is unavailable for no block or a multi-block selection;
  neither condition changes the clipboard. Ordinary Copy still copies the
  selected block(s) with their children.
- With one code occurrence, Copy Code copies it immediately. With several,
  open a keyboard-operable, scrollable chooser of all code occurrences in
  stored source order, identified by type and a short source preview (and
  language where present). Confirm copies only the chosen occurrence; Esc
  cancels without writing the clipboard. Do not silently choose the first or
  impose a candidate-count limit.
- The chooser contains code only. Links do not change its ordering or the
  existing link slots/commands. With no code, leave the clipboard unchanged
  and show a short status warning.
- **Paste** parses clipboard text:
  - If clipboard content is **blocks** (see 5.3), insert as **siblings after** the selected block.
  - If clipboard content is **plain text**, insert as a **new child block** under the selected block.
  - If the paste would insert next to or under a **frontmatter line**, the new blocks become
    root blocks directly behind the last frontmatter line of the page, for blocks and for
    plain text. A frontmatter line has no child blocks, and no content block stands between
    frontmatter lines (`spec/20-editor-interaction.md` §2.5). An empty line or a selection
    which the paste replaces is removed as elsewhere.
- **Undo/Redo**: Paste and Cut operations MUST be undoable via `Undo` command (Ctrl+Z) and redoable via `Redo` command (Ctrl+Y).
  - Copy operations do not modify document state and are not undoable.

### 5.2.1 Code Copy Source and Chooser Safety

- Recognise fenced snippets using the block-local fence rules of
  `spec/60-content-formatting.md` §3.4 and inline code using §4.2.
  Backticks inside fenced snippet source are not separate inline-code
  occurrences. An unclosed fenced snippet follows the ordinary block-local
  fence rules.
- Copy stored code, not syntax highlighting, rendered diagrams, resolved block
  references, line numbers or visual borders. Strip inline backtick markers
  and fenced markers and language identifiers. For a fenced snippet, also omit
  exactly one line ending (`\n` or `\r\n`) immediately before a closing fence;
  preserve all other whitespace and line endings. An unclosed snippet has no
  closing-fence line ending to omit.
- Empty code is not copied; leave the clipboard unchanged and show a short
  warning. Opening or cancelling the chooser never writes the clipboard. If
  the source block changes or disappears while the chooser is open, close it
  without copying stale code and show a warning.

### 5.3 Clipboard Content Detection

- Before detection and insertion, normalise line endings of pasted text
  (plain clipboard text, Markdown converted from HTML, and the paste-event
  payload of §5.5): `\r\n` and a lone `\r` become `\n`. Pasted text therefore
  never adds `\r` to block text (`spec/95-persistence.md` §9.1.1).
- Treat clipboard content as **blocks** if the text (after trimming leading blank lines)
  begins with `- ` at column 0 (no leading whitespace).
- Otherwise treat as **plain text**.

### 5.4 Edit Mode + Block Paste

`PasteFromClipboard` in Edit mode applies the block detection of §5.3 to the
text it would insert (after image handling, HTML conversion and line-ending
normalisation; a terminal paste event follows the same path, §5.5).

- If **no character selection** exists and the clipboard content is **blocks**,
  insert them as siblings **after** the currently edited block (same position
  rule as Select mode, also for a frontmatter line, §5.2). The edited block
  keeps its text, whatever the cursor position is inside it.
- If the edited block is empty and has no children, the pasted blocks
  **replace** it (as in Select mode) instead of leaving an empty block before
  them.
- If a character selection exists, block detection does not apply: the
  selection is replaced by the text as in §5.1.
- If the cursor is on the content or either fence line of a fenced snippet
  (as for Copy Code, §5.1), block detection does not apply: the text is
  inserted raw so that lists inside code stay intact.
- Afterwards the editor stays in Edit mode with the cursor at the end of the
  last pasted block in document order (the last descendant when the last
  pasted root has children). Paste is one undo step; Undo restores the document, the
  mode and the previous cursor.
- Plain-text clipboard content is unchanged (§5.1).

### 5.5 Terminal-Mediated Paste

Terminals perform paste themselves for their own paste gestures, such as a
terminal-owned `Ctrl+V` action or a middle-click / right-click paste. Without
bracketed paste, that content reaches Sinota as a stream of printable characters
and bypasses clipboard application logic entirely (no HTML link or table
extraction, no image paste, no single undo transaction).

Sinota therefore enables bracketed paste (see `spec/90-application-lifecycle.md`
§2.3) and treats a terminal paste event as an **additional trigger** for the
existing paste commands:

- Ordinary Edit surface -> `PasteFromClipboard`.
- Ordinary Select surface -> `PasteBlocksFromClipboard`.
- Any other input owner (focused dialog, palette, autocomplete overlay, Table
  Editor) -> the event is discarded without mutation and without an alert.

**Content source (hybrid).** The paste event is a trigger, not the content of
record. The command reads the clipboard exactly as in §3.1 and §7 first, so
image paste, HTML table conversion, and HTML link extraction behave identically
to a keyboard-triggered paste. Only when the clipboard read fails or yields empty
content does the command insert the event payload as plain text. This preserves
paste in remote sessions (SSH, container) where the process cannot reach the
local clipboard.

**Semantics.** A paste event produces exactly the same document mutation, block
detection (§5.3, §5.4), selection handling (§5.1), and single undo transaction as
the corresponding command invocation. A mouse-mediated paste event does not move
the cursor; insertion happens at the current cursor or selection position.

**Availability.** A paste event is dispatched as its mapped registry command and
is subject to the single availability predicate of `spec/50-command-model.md`
§4.6, including its rejection feedback. It introduces no additional availability
consumer and no additional availability model.

**Degradation.** Where the terminal does not support bracketed paste, no paste
event is delivered and terminal paste continues to arrive as printable
characters through the `InsertText` route. This is a reduced but functional path,
not an error.

**Platform scope.** Terminal-mediated paste is a POSIX-only capability. On
Windows the console input backend reports paste as ordinary key records and
provides no path that can produce a paste event, so bracketed paste is not
enabled there at all (`spec/90-application-lifecycle.md` §2.3) and the
degradation above is the permanent Windows behavior. Consequently, a terminal
paste gesture in Select mode inserts nothing until the first newline, which the
Select-mode `Enter` binding resolves to `EnterEditFromSelection`; the remainder
then arrives as individual `InsertText` commands. On Windows, application paste
must therefore be triggered by a key binding that the terminal does not claim
for itself (§6).

> **Rationale:** Using the event payload as the primary content source was
> rejected (loses HTML table/link extraction and image paste in the main path,
> which is the reason application-mediated paste is wanted). A trigger-only rule
> without payload fallback was rejected (breaks paste in remote sessions, where the
> payload is the only available content). Enabling bracketed paste without handling
> the event was rejected (would disable terminal paste entirely). Restricting
> acceptance to keyboard-triggered paste events was rejected as unspecifiable: a
> bracketed paste event carries no origin information.

## 6. Keybindings

Built-in default bindings:

- **Edit mode:**
  - Copy selected text only: `Ctrl+C`, `Alt+C`, `Ctrl+Insert`
  - Cut selection: `Ctrl+X`, `Alt+X`
  - Paste: `Ctrl+V`, `Alt+V`
- **Select mode:**
  - Copy selected block(s): `Ctrl+C`, `Alt+C`
  - Cut selected block(s): `Ctrl+X`, `Alt+X`
  - Paste block content: `Ctrl+V`, `Alt+V`

Permanent terminal-neutral bindings:
- `Alt+C`, `Alt+X`, and `Alt+V` are permanent additional defaults that resolve
  to exactly the same contextual command as `Ctrl+C`, `Ctrl+X`, and `Ctrl+V` in
  the same context. They are not a distinct behavior and introduce no additional
  availability model.

Permanent compatibility alias:
- `Ctrl+Insert` performs the same contextual Copy action in Edit and Select
  modes.

A terminal paste event is an equivalent additional trigger for the contextual
paste commands (§5.5). It is not a key binding and is not configurable through
`keymap.toml`.

All clipboard command bindings are configurable through `keymap.toml` as defined
in `spec/15-configuration.md` and `spec/50-command-model.md`.

`CopyCodeBlockToClipboard` has the built-in `Ctrl+K k` binding in Edit and
Select modes. It remains a user-configurable command ID and an executable
Command List row whenever the eligible block has a code occurrence (§5.1–§5.2).
Its registry availability is shared by the Command List, Which-Key, status
hints and dispatch; a multi-block selection is not eligible. An empty code
occurrence remains available so the command can give the §5.2.1 warning.
`Ctrl+C`, `Alt+C` and `Ctrl+Insert` never dispatch Copy Code. In Edit mode
without a character selection they leave the clipboard unchanged; in Select
mode they retain ordinary block-copy behaviour.
- User overrides must satisfy the ordinary normalized conflict rules.

> **Rationale:** `Alt+C` / `Alt+X` / `Alt+V` are specified as permanent
> additional defaults because terminals claim the `Ctrl` variants for themselves.
> Windows Terminal consumes `Ctrl+V` as a terminal paste action, and terminal
> paste is not recoverable as a paste event on Windows (§5.5, platform scope), so
> without a terminal-neutral binding application paste has no reliable access
> path there. Relying on the terminal paste event alone was rejected (POSIX-only).
> Requiring users to add the bindings through `keymap.toml` was rejected (the gap
> affects the default configuration on a supported platform). Reusing the retired
> former `Alt+C/X/V` bindings rather than introducing new sequences was chosen
> because they are already free, terminal-neutral, and mnemonically identical to
> the `Ctrl` variants.

## 7. Error Handling

- Clipboard read/write failures must not crash.
- On clipboard failure, commands return success with no mutation.
- On Linux, prefer CLI tools for the explicit CLIPBOARD selection before backend text reads: `wl-paste` (CLIPBOARD), `xclip`, `xsel`. If CLIPBOARD CLI access is unavailable and the backend read fails or returns empty, PRIMARY may be used as the final fallback. Use CLIPBOARD selection before PRIMARY (PRIMARY can paste selection text unexpectedly).
- Surface clipboard failures as a visible status-bar error alert instead of silent no-op.
- For a terminal paste event (§5.5), a failed or empty clipboard read is not an
  error alert while the event payload provides usable text; the payload is
  inserted instead. Only a failed clipboard read with an empty payload surfaces
  the ordinary status-bar error.
- **Known limitation (X11/Wayland middle-click):** A middle-click paste transfers
  the PRIMARY selection, but §5.5 reads CLIPBOARD first and CLIPBOARD normally
  holds valid content, so the payload fallback does not engage. A middle-click
  paste therefore inserts CLIPBOARD content, not the PRIMARY selection. The
  CLIPBOARD-before-PRIMARY order is retained deliberately.
- For Linux image paste: if `arboard` returns no image, attempt `wl-paste` MIME reads (`image/png`, `image/jpeg`, `image/webp`, `image/bmp`) and decode to RGBA for the existing PNG-save workflow.

> **Rationale:** Silent no-op on read failure was rejected (poor diagnosability). PRIMARY-first fallback was rejected (can paste unexpected selection text). Backend-only without CLI fallback was rejected (known reliability gaps on Wayland).
> **Rationale:** Backend-only image access was rejected (known Linux/Wayland reliability gaps leave valid clipboard images inaccessible). Custom per-compositor APIs were rejected (higher complexity and maintenance burden).

## 8. Tests

- Unit tests for Markdown serialization/parsing.
- Command tests for copy/cut/paste in both modes.
- Acceptance tests for expected end-to-end behavior.
- Tests for terminal paste events (§5.5): Edit and Select mapping, discard for
  other input owners, clipboard-first content with payload fallback on failed or
  empty clipboard read, and one undo transaction per event.
