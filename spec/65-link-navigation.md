# Link Navigation

## Depends on
  - 20-editor-interaction.md (view-state restore)
  - 50-command-model.md (command execution, keybindings)
  - 60-content-formatting.md (link parsing and rendering)
  - 61-indexing-links-backlinks.md (index resolution)
  - 90-application-lifecycle.md (view mode management)

---

## 1. Goals & Non-Goals

### Goals
- Enable keyboard-driven navigation to link targets
- Support all link types: page links, block references, external links
- Provide consistent navigation experience across all modes
- Open external links with the application the operating system has
  registered for their scheme
- Clear and predictable behavior for undo/redo on navigation

### Non-Goals
- Mouse-based link navigation (Ctrl+Click) — deferred to future
- Back/forward navigation commands — see `spec/67-navigation-history.md`
- Link preview on hover — not needed
- Auto-complete for link typing — see `spec/66-page-link-autocomplete.md`

---

## 2. Link Types & Navigation Behavior

In this spec, "HTTP link" means any external link as defined in
`spec/60-content-formatting.md` §4.4.2 (any `<scheme>://` URI, `mailto:`,
`tel:`, configured schemes, and bare e-mail addresses).

### 2.1 Page Links (`[[Page Name]]`)

**Syntax:** `[[Page Name]]`

**Navigation behavior:**
1. Resolve page target using page-name + page-alias lookup (canonical form)
   - Alias source: `alias::` page properties on normal pages
   - Match priority: exact name = exact alias > prefix name = prefix alias > substring name = substring alias
   - Tie-break in same tier: alphabetical display name
   - Ambiguous alias/name collisions show a warning in the Alert Box, but navigation continues
2. Get or create page with that key
3. Switch to SinglePage view mode for that page
4. Restore the page's view state if present; otherwise enter Select mode with no selection
   (see `spec/20-editor-interaction.md` for view-state rules)
5. Clear undo/redo stacks (new page = fresh history)

These destination rules apply equally to `FollowLink`, `OpenActionableTarget`,
`OpenFirstLink`, and `OpenLinkAtIndex`. Source Edit/Select mode never overrides the
stored destination state or the Select-with-no-selection default.

**If lookup has no match:**
- Fallback stays unchanged: create page from query target (e.g. `[[Unknown]]` creates/opens page "Unknown")
- If the source page is mounted, create the missing target in the same mount with
  the canonical relative page filename; otherwise create it as a local normal page.
- Materialization creates a root block, marks the target page dirty, synchronizes
  the link index, invalidates affected caches, reconciles both panes against the
  shared document, and clears the global undo/redo stacks.

**Special case: Journal pages**
- Journal pages (canonical key: `YYYY_MM_DD`; input accepts `YYYY-MM-DD` and `YYYY_MM_DD`) are opened as SinglePage view
- A link whose target is a valid date in one of these forms means the journal day, as in
  the link index (`spec/80-journal-model.md` §3.3). Steps 1 and 2 above are replaced:
  - If a page with the canonical key exists, it is opened. Aliases, prefix and substring
    matches, and a normal page named `YYYY-MM-DD` are not considered.
  - If it does not exist, the journal day is created. No page named `YYYY-MM-DD` is created.
  - If it does not exist and the source page is mounted, the date is a plain page name, as
    a mount has no journals (`spec/147-mountable-markdown-directories.md` §4.2): the
    ordinary lookup and creation rules above apply.
- NOT opened in JournalStream mode
- The isolated SinglePage view MUST render the normal page header using the journal display name from `journal_title_template` (default: `YYYY-MM-DD`)
- Rationale: User explicitly navigated to this page, wants to see it in isolation; the date title preserves the day context that JournalStream would otherwise provide via date headers
- Journal page properties are not used as alias sources

**Example:**
```
Block text: "See [[2026-01-15]] for meeting notes"
User presses `Ctrl+O` on the link
→ Opens journal page "2026_01_15" in SinglePage mode
→ Shows page header "2026-01-15" (or the configured journal display template)
→ Restores stored view state if present; otherwise Select mode with no selection
→ Undo/redo stacks cleared
```

### 2.2 Block References (`((block-id))`)

**Syntax:** `((block-id))`

**Navigation behavior:**
1. Resolve block-id to Block
2. Find the page containing that block
3. Switch to SinglePage view mode for that page
4. Position cursor at the referenced block (byte offset 0), overriding any stored view state
5. Clear undo/redo stacks

**Block not found:**
- If block-id does not exist: No navigation, show warning in Alert Box: "Block not found"
- No error, just user feedback
- Active and reference-pane actionable execution use the same warning and leave
  both pane targets, histories, modes, reveal state, undo, and redo unchanged.

**Example:**
```
Block text: "See ((550e8400-e29b-41d4-a716-446655440000)) for details"
User presses `Ctrl+O` on the link
→ Finds block with that ID
→ Opens containing page in SinglePage mode
→ Cursor positioned at that block
```

### 2.3 External Links (HTTP Links)

**Syntax:** An external link as detected by `spec/60-content-formatting.md`
§4.4.2: any `<scheme>://` URI, `mailto:` and `tel:` URIs, URIs with a scheme
configured under `[links.schemes]`, and bare e-mail addresses.

**Navigation behavior:**
1. Detect the link in block text (`spec/60-content-formatting.md` §4.4.2)
2. Determine the target URI: the link text as detected (trailing punctuation
   and unmatched brackets excluded); for a bare e-mail address, `mailto:`
   followed by the address
3. Hand the target URI to the operating system, which opens the application
   registered for its scheme (browser, mail client, OneNote, ...). Launchers
   are tried in order until one succeeds:
   - **Web URIs (`http`, `https`):** `$BROWSER` when set (all platforms), then
     - **Linux:** `sensible-browser`, `gio open`, `xdg-open`
     - **WSL:** `wslview`, `powershell.exe Start-Process` (URL as a
       single-quoted, escaped literal), then the Linux launchers
     - **macOS:** `open`
     - **Windows:** the Windows shell API (`ShellExecuteW` with the `open`
       verb)
   - **All other schemes** (`mailto`, `tel`, configured schemes, other
     `<scheme>://` URIs): `$BROWSER` and `sensible-browser` are never used,
     because they open a web browser, not the scheme's handler.
     - **Linux:** `xdg-open`, then `gio open`
     - **WSL:** `wslview`, `powershell.exe Start-Process`, then `xdg-open`,
       `gio open`
     - **macOS:** `open`
     - **Windows:** `ShellExecuteW`
   - **Success check for other schemes** (Linux, WSL, macOS): Sinota waits
     for the launcher process for at most 1 second. Exit status 0, or a
     process still running after 1 second, is success. A non-zero exit
     status (for example `xdg-open` exit 3 or 4 when no application handles
     the scheme) is a failure of that launcher; the next one is tried, and
     when none succeeds the error handling below applies. On Windows the
     `ShellExecuteW` result decides (`> 32` is success).
   - Web URIs keep the immediate, non-blocking spawn check.
3a. The URL MUST reach the launcher verbatim as one argument. It MUST NOT pass
   through a command interpreter that treats URL characters as syntax; in
   particular, `cmd.exe` MUST NOT be used, because it splits at `&`, `|`, `<`,
   `>` and `^`. Example: `https://example.com/?a=1&b=2` opens with both query
   parameters and runs no further command.
3b. Before launching, every space in the target URI is replaced by `%20` and
   every tab by `%09`, for all schemes. No other character is changed (no
   further percent-encoding, no decoding; `\` and existing `%` sequences stay
   as they are). Displayed targets (Link-Target Box, empty-label fallback)
   keep the URI as written. Example: `http://host/A Guide.html` is launched
   as `http://host/A%20Guide.html`.
4. No page navigation in Sinota (stays on current page)
5. No undo/redo impact

**URL Detection (Implementation):**
- Uses `linkify` crate (v0.10+) for robust URL detection
- Correctly handles edge cases:
  - Trailing punctuation: `https://example.com.` → URL is `https://example.com` (without period)
  - URLs in parentheses: `(https://example.com)` → URL is `https://example.com` (without closing paren)
  - Multiple punctuation: `https://example.com,` → URL is `https://example.com` (without comma)
  - Query parameters: `https://example.com?q=test` → Full URL including query string

**Scheme handling:**
- Sinota treats every recognised scheme alike; there is no scheme-specific
  handling. In particular, a `onenote:https://…` link is handed to the
  operating system unchanged on every platform; where no handler is
  registered (typically Linux), the error handling below applies.

**Security:**
- No URL validation or sanitization beyond scheme recognition
- Rationale: User typed the URL themselves, trust their input; schemes without
  `//` other than `mailto` and `tel` are only links when the user configured
  them
- The handling application is responsible for security (sandboxing, HTTPS
  warnings, etc.)

**Error handling:**
- If launcher/open operation fails, including when the launcher reports that
  no application is registered for the scheme: Show error in Alert Box:
  "Failed to open URL"
- Log error for debugging
- No crash, graceful degradation

Video embeds resolve as a distinct typed actionable outcome even though active
execution launches their URL through the same platform path as other external
targets. Reference-pane execution for either external or video targets is a
successful silent no-op and never launches a process.

**Example:**
```
Block text: "Check https://example.com for more info"
User presses `Ctrl+O` on the link
→ Opens https://example.com in default browser
→ Sinota stays on current page
```

### 2.4 Markdown Links

**Syntax:**
- `[Display Text](URI)` — external link with custom display text
- `[Display Text](<URI>)` — external link with an angle-bracket target; the
  URI may contain spaces
- `[Alias]([[Page Name]])` — Page link with alias
- `[Alias](((block-id)))` — Block reference with alias

**Navigation behavior:**
1. Detect Markdown link syntax in block text
2. Extract target from `(...)` portion:
   - External link: target is an external URI
     (`spec/60-content-formatting.md` §4.4.3); for `(<URI>)` the target is
     the URI without the angle brackets; spaces and tabs are encoded when
     launching (§2.3 step 3b), backslashes are kept
   - Page link: Target is `[[Page Name]]` (nested brackets)
   - Block reference: Target is `((block-id))` (nested parentheses)
3. Navigate according to link type (§2.1, §2.2, §2.3)

**Examples:**
```
Block text: "Check [the docs](https://example.com/guide) for help"
User presses `Ctrl+O` on the link
→ Opens https://example.com/guide in default browser

Block text: "See [my notes]([[Project Notes]]) for context"
User presses `Ctrl+O` on the link
→ Opens page "Project Notes" in SinglePage mode

Block text: "Reference [important]((550e8400-e29b-41d4-a716-446655440000)) here"
User presses `Ctrl+O` on the link
→ Opens containing page, cursor at that block
```

---

## 3. Link Detection & Cursor Positioning

### 3.1 Detecting Link Under Cursor

**Algorithm:**
1. Get cursor position (block_id, byte_offset)
2. Parse block text for links (reuse existing format parser)
3. Check if cursor byte_offset falls within any link span
4. If yes: Extract link target (page name, block-id, or URL)
5. If no: Command does nothing (no alert message)

**Link span boundaries:**
- Page link: From `[[` to `]]` (inclusive)
- Block ref: From `((` to `))` (inclusive)
- External link: Detected by `spec/60-content-formatting.md` §4.4.2 (handles
  trailing punctuation correctly)
- Markdown link: From `[` to final `)` (inclusive, entire `[Text](Target)` span)

**Example:**
```
Text: "See [[My Page]] and ((block-id)) or https://example.com"
      ^   ^          ^     ^          ^    ^
      0   4          14    20         32   37

Cursor at offset 8:  Inside [[My Page]]  → Page link detected
Cursor at offset 25: Inside ((block-id)) → Block ref detected
Cursor at offset 40: Inside https://...  → HTTP link detected
Cursor at offset 0:  Not in any link     → No link detected

Text: "Check [the docs](https://example.com) for help"
      ^     ^         ^                     ^
      0     6         16                    38

Cursor at offset 10: Inside [the docs](...)  → Markdown link detected (HTTP)
Cursor at offset 30: Inside [the docs](...)  → Markdown link detected (HTTP)
```

### 3.2 Link Type Priority

If cursor is at a position where multiple link types overlap (edge case):
1. Markdown link (highest priority - most specific)
2. Block reference
3. Page link
4. HTTP link (lowest priority)

Rationale: More specific link types take precedence.

### 3.3 Detecting First Link in Block (Explicit Command Only)

**Algorithm:**
1. Get selected block ID
2. Parse block text for all links (reuse existing format parser)
3. Find first link span (lowest start byte offset)
4. Extract link target (page name, block-id, URL, or Markdown link target)
5. If no link found: Command does nothing (no alert message)

**Link type priority (same as §3.2):**
1. Markdown link (if multiple links start at same offset)
2. Block reference
3. Page link
4. HTTP link

**Example:**
```
Block text: "See [[Page A]] and [docs](https://example.com) or ((block-id))"
            ^   ^         ^    ^                          ^
            0   4         14   19                         51

First link: [[Page A]] (starts at offset 4)
→ Executing `OpenFirstLink` explicitly opens "Page A"

Block text: "Check [link](https://a.com) and https://b.com"
            ^     ^                     ^
            0     6                     32

First link: [link](https://a.com) (starts at offset 6)
→ Executing `OpenFirstLink` explicitly opens https://a.com
```

---

## 4. Command Definition

### 4.1 Command: `FollowLink`

**Default trigger:** none. The command remains configurable and executable from
the Command List when its precondition is met.

**Preconditions:**
- Editor is in Edit mode and the cursor is positioned within a link span.

**Behavior:**
1. Resolve the link under the Edit cursor (§3.1).
2. If no link is resolved: do nothing and return success.
3. Navigate according to link type (§2.1, §2.2, §2.3, §2.4).
4. `{{video URL}}` macros count as HTTP links and open the contained URL.

**Invalidations, undo/redo, and Alert messages:**
- Use the same link-type-specific rules as `OpenActionableTarget` below.

`FollowLink` has no Select-mode behavior and no backlinks-row exception. A
selected row, whether an ordinary block or a rendered backlinks row, is followed
with `OpenFirstLink` or `OpenLinkAtIndex`, which choose the link explicitly.
`FollowLink` is distinct from `OpenActionableTarget`, which opens a row's source
block and never guesses the first link of ordinary selected content.

### 4.2 Command: `OpenActionableTarget`

**Default trigger:** `Ctrl+O`

**Preconditions:**
- Either:
  - Editor is in Edit mode and cursor is positioned within a link span, or
  - the active selection is an explicitly actionable virtual/source-backed row
    such as a backlink, Tasks Overview row, query result, property/tag/namespace
    result.
- An ordinary selected content block is not an actionable target merely because
  it contains one or more links.

**Behavior:**
1. Resolve link target from the active context:
  - Edit mode: link under cursor (§3.1)
  - Virtual/source-backed row: the same source or target resolved by that row's
    ordinary activation path
2. If no target is resolved: Do nothing, return success.
3. A virtual/source-backed row uses its existing ordinary active-target opening
   semantics, including mode and source-reveal behavior.
4. If page link: Navigate to page (§2.1).
5. If block reference: Navigate to block (§2.2).
6. If HTTP link: Open in browser (§2.3).
7. `{{video URL}}` macros count as HTTP links and open the contained URL.

The shared actionable-target resolver returns a typed outcome rather than
collapsing every unsuccessful case into no target. Outcomes distinguish no
actionable target, a pane-capable target, a deterministically selected ambiguous
page target plus warning, a missing block plus warning, a missing page with its
existing materialization behavior, an external target, and source-reveal
metadata where applicable. Destination execution preserves each surface's
ordinary activation semantics:

- no actionable target is a silent successful no-op;
- ambiguous page/alias lookup navigates to the deterministic winner and warns;
- a missing block does not navigate and shows `Block not found`;
- a missing page retains the existing create-and-open behavior;
- document materialization retains required shared-document reconciliation.

**Invalidations:**
- Page/block navigation: `Invalidation::Viewport` (full viewport redraw)
- HTTP link: No invalidations (no UI change in Sinota)

**Undo/Redo:**
- Page/block navigation: Clear undo/redo stacks
- HTTP link: No undo/redo impact

**Alert box messages:**
- Block not found: "Block not found"
- URL open failed: "Failed to open URL"
- No message for successful navigation

### 4.3 Command: `OpenFirstLink` (Select Mode)

**Default trigger:** none. The command remains configurable and executable from
the Command List when its precondition is met.

**Preconditions:**
- Editor must be in Select mode (block selected)
- Selected block must contain at least one link

**Behavior:**
1. Detect first link in selected block (§3.3)
2. If no link detected: Do nothing, return success
3. If link found: Navigate according to link type (§2.1, §2.2, §2.3, §2.4)
4. `{{video URL}}` macros count as HTTP links and open the contained URL

**Invalidations:**
- Page/block navigation: `Invalidation::Viewport` (full viewport redraw)
- HTTP link: No invalidations (no UI change in Sinota)

**Undo/Redo:**
- Page/block navigation: Clear undo/redo stacks
- HTTP link: No undo/redo impact

**Alert box messages:**
- Block not found: "Block not found"
- URL open failed: "Failed to open URL"
- No message for successful navigation or no link found

**Overlay integration:**
- Link target visibility is handled by the Link-Target Box (see §6).
- Warning/error feedback is handled by the Alert Box (see §6).

---

## 5. Keybinding

### 5.1 Active Actionable Target: `Ctrl+O`

**Command:** `OpenActionableTarget`

**Rationale:**
- `Ctrl+O` is a mnemonic, legacy-representable direct Open command.
- It opens only the one actionable target exposed by the cursor or virtual row
  and never guesses the first link of an ordinary selected content block.
- A page name/alias collision discovered while resolving that one exposed target
  retains the deterministic winner-plus-warning behavior from §2.1; it does not
  make the actionable context unavailable.

**Mode availability:**
- Edit mode: Yes (cursor must be on link)
- Select mode: Yes only on an explicitly actionable virtual/source-backed row
- JournalStream mode: Yes (if in Edit mode within stream)

### 5.2 Select Mode Indexed Links: `Ctrl+K 1 ... Ctrl+K 0`

**Command:** `OpenLinkAtIndex(index)`

**Rationale:**
- Deterministic direct access to specific links in multi-link blocks.
- Avoids ambiguity when Select-mode block contains multiple link targets.

**Mode availability:**
- Edit mode: No (use `Ctrl+O` for the link under the cursor)
- Select mode: Yes (opens indexed link in selected block)
- JournalStream mode: No (only in Select mode)

**Slot mapping:**
- `Ctrl+K 1` -> index `0` (first link)
- `Ctrl+K 2` -> index `1`
- ...
- `Ctrl+K 9` -> index `8`
- `Ctrl+K 0` -> index `9` (tenth link)

`Alt+1` through `Alt+0` remain permanent secondary aliases with the same slot
mapping.

If selected block has fewer links than requested slot, command is a no-op success.

**Overlay integration:**
- Link preview/target visibility is provided by the Link-Target Box (see §6).

---

## 6. Overlay Box Integration

### 6.1 Link-Target Box

**Purpose:** Show the current link target context without replacing status-bar page
statistics.

**Edit Mode (cursor on link):**
- Show Link-Target Box when cursor is within a link span (§3.1).
- Content format:
  - Page link: `Link: Page Name`
  - Block reference: `Link: ((block-id))`
  - External link: `Link: <target URI>`, e.g. `Link: https://example.com/path`;
    a bare e-mail address shows `Link: mailto:max@example.com`
  - Markdown link: `Link: <target>` (from `(...)`; for `(<URI>)` without the
    angle brackets)

**Select Mode (block contains link):**
- Show Link-Target Box when selected block contains at least one link (§3.3).
- Show links in ascending byte-offset order, one link per line.
- Each line MUST show the actionable navigation/open target for the corresponding
  slot:
  - page links and block references MAY use the rendered Markdown label when one
    exists, otherwise show the raw target
  - HTTP/video links MUST show the resolved URL, even when the rendered Markdown
    label differs
- Prefix the first ten links with keyboard slot numbers:
  - `1. ...` through `9. ...`, and `0. ...` for the tenth link.
- Links after the first ten are shown without numeric prefix and have no keyboard
  shortcut assignment.
- Box title is localized (i18n), using the localized equivalent of `Link`.

**Hide behavior:**
- If no link context is present, Link-Target Box hides immediately.
- No time-based persistence.

### 6.2 Alert Box for Link Feedback

**Purpose:** Show warnings/errors for link actions in a persistent, dismissible UI area.

**Messages emitted by link navigation:**
- Block reference not found: warning `"Block not found"`
- HTTP launcher/open failure: error `"Failed to open URL"`

**Persistence:**
- Alert remains visible until user executes `DismissAlerts` (default `Ctrl+K a`) or
  application exits.

### 6.3 Box Collision Rule

If Alert Box and Link-Target Box resolve to the same configured corner and both
would be visible:
- Alert Box is rendered.
- Link-Target Box is suppressed.

### 6.4 Status Bar Relation

- Status bar no longer shows link targets.
- Normal page statistics remain visible regardless of current link context.

---

## 7. Undo/Redo Behavior

### 7.1 Stack Clearing on Navigation

**Current implementation:**
- One global undo/redo stack for all pages
- Stack persists across page switches (current behavior)

**Behavior:**
- Clear undo/redo stacks when navigating to a different page via link
- Rationale: New page = fresh editing context, old undo history not relevant

**Implementation:**
```rust
// In execute_follow_link() and execute_open_first_link():
if navigating_to_different_page {
    self.undo_stack.clear();
    self.redo_stack.clear();
}
```

**Scope decision:**
- Undo/redo remains a global stack model.
- Per-page undo/redo stacks are out of scope.

---

## 8. Acceptance Tests

### N1 – Follow Page Link
Given:
- Block text: `See [[My Page]] for details`
- Cursor at byte offset 8 (inside link)
- No stored ViewState exists for "My Page"
When:
- User presses `Ctrl+O`
Then:
- Page "My Page" opened in SinglePage mode
- Editor is in Select mode with no selection and no cursor
- Undo/redo stacks cleared

### N1a – Follow Page Link Restores Stored ViewState
Given:
- Block text: `See [[My Page]] for details`
- Cursor is inside the page link
- "My Page" has a valid stored ViewState
When:
- User presses `Ctrl+O`
Then:
- Page "My Page" opens in SinglePage mode with that stored ViewState restored
- Undo/redo stacks are cleared

### N2 – Follow Block Reference
Given:
- Block A text: `See ((block-b-id)) for details`
- Block B exists with id "block-b-id" on page "Other Page"
- Cursor at byte offset 8 (inside block ref)
When:
- User presses `Ctrl+O`
Then:
- Page "Other Page" opened in SinglePage mode
- Cursor positioned at Block B (offset 0)
- Undo/redo stacks cleared

### N3 – Follow HTTP Link
Given:
- Block text: `Check https://example.com for info`
- Cursor at byte offset 10 (inside URL)
When:
- User presses `Ctrl+O`
Then:
- URL opened in system default browser
- Sinota remains on current page
- No undo/redo impact

### N4 – Block Reference Not Found
Given:
- Block text: `See ((invalid-id)) for details`
- Block with id "invalid-id" does not exist
- Cursor at byte offset 8 (inside block ref)
When:
- User presses `Ctrl+O`
Then:
- Alert Box warning: "Block not found"
- No navigation occurs
- Cursor remains at current position

### N5 – No Link Under Cursor
Given:
- Block text: `This is plain text`
- Cursor at byte offset 5 (not in any link)
When:
- User presses `Ctrl+O`
Then:
- No action taken
- No alert message
- Cursor remains at current position

### N6 – Journal Page Opens as SinglePage
Given:
- Block text: `See [[2026-01-15]] for meeting notes`
- Cursor at byte offset 8 (inside journal page link)
- No stored ViewState exists for the journal page
When:
- User presses `Ctrl+O`
Then:
- Page "2026-01-15" opened in SinglePage mode (NOT JournalStream)
- Editor is in Select mode with no selection and no cursor
- Undo/redo stacks cleared

### N7 – Follow Markdown HTTP Link
Given:
- Block text: `Check [the docs](https://example.com/guide) for help`
- Cursor at byte offset 10 (inside Markdown link)
When:
- User presses `Ctrl+O`
Then:
- URL `https://example.com/guide` opened in system default browser
- Sinota remains on current page
- No undo/redo impact

### N7a – Follow mailto and Bare E-Mail Links
Given:
- Block text: `Write to max@example.com or mailto:team@example.com?subject=Hi`
When:
- User presses `Ctrl+O` with the cursor inside `max@example.com`, then inside
  the `mailto:` link
Then:
- `mailto:max@example.com`, then `mailto:team@example.com?subject=Hi` is
  handed to the operating system (default mail client)
- Sinota remains on current page

### N7b – Follow Configured Scheme Link
Given:
- `config.toml` contains `[links.schemes]` with `onenote = "📓"`
- Block text: `[Meeting](onenote:https://d.docs.live.net/x/Notes.one#Meeting&section-id={A}&end)`
When:
- User presses `Ctrl+O` on the link
Then:
- The complete `onenote:https://…&end` URI is handed to the operating system
  verbatim
- Without the `onenote` entry, the Markdown link is not an external link and
  only the embedded `https://…` part is a bare link

### N8 – Follow Markdown Page Link
Given:
- Block text: `See [my notes]([[Project Notes]]) for context`
- Cursor at byte offset 8 (inside Markdown link)
- No stored ViewState exists for "Project Notes"
When:
- User presses `Ctrl+O`
Then:
- Page "Project Notes" opened in SinglePage mode
- Editor is in Select mode with no selection and no cursor
- Undo/redo stacks cleared

### N9 – Follow Markdown Block Reference
Given:
- Block text: `Reference [important]((block-b-id)) here`
- Block B exists with id "block-b-id" on page "Other Page"
- Cursor at byte offset 15 (inside Markdown link)
When:
- User presses `Ctrl+O`
Then:
- Page "Other Page" opened in SinglePage mode
- Cursor positioned at Block B (offset 0)
- Undo/redo stacks cleared

### N10 – Open First Link in Select Mode
Given:
- Editor in Select mode
- Selected block text: `See [[Page A]] and https://example.com`
- No stored ViewState exists for "Page A"
When:
- User executes `OpenFirstLink` through the Command List or a custom binding
Then:
- Page "Page A" opened in SinglePage mode (first link)
- Editor is in Select mode with no selection and no cursor
- Undo/redo stacks cleared

### N11 – Select Mode with No Link
Given:
- Editor in Select mode
- Selected block text: `This is plain text`
When:
- User presses `Ctrl+K 1`
Then:
- No action taken
- No alert message
- Selection remains on current block

### N12 – Link-Target Box in Edit Mode
Given:
- Block text: `Check https://example.com/very/long/path for info`
- Cursor at byte offset 10 (inside URL)
When:
- Rendering overlays
Then:
- Link-Target Box is visible
- Box content includes `Link: https://example.com/very/long/path`
- Status bar keeps normal page statistics

### N13 – Link-Target Box in Select Mode
Given:
- Editor in Select mode
- Selected block text: `See [[Page A]] and ((block-id)) and https://example.com`
When:
- Rendering overlays
Then:
- Link-Target Box is visible
- Box content includes multiple lines
- First lines include numeric prefixes for assigned slots (for example `1. Page A`,
  `2. ((block-id))`, `3. https://example.com`)

### N14 – Link-Target Box Hides Without Link Context
Given:
- Editor in Select mode
- Selected block text: `This is plain text`
When:
- Rendering overlays
Then:
- Link-Target Box is not visible
- Status bar still shows normal page statistics

### N15 – Alert Box Has Priority Over Link-Target Box
Given:
- Alert Box and Link-Target Box are configured to the same corner
- A URL-open failure is active (Alert Box visible)
- Current selection/cursor also has link context
When:
- Rendering overlays
Then:
- Alert Box is visible
- Link-Target Box is suppressed

---

## 9. Implementation Notes

### 9.1 Platform-Specific Opening

The launchers per platform and scheme kind, their order, the success check
and the verbatim-argument rule are specified in §2.3 steps 3 and 3a.

**Error handling:**
- Treat launcher success as a confirmed successful open attempt (not spawn-only).
- Classify failures deterministically (launcher missing, non-zero exit status, spawn or wait error); a launcher still running after the wait counts as success (§2.3 step 3).
- Set Alert Box error on failure.
- Log error for debugging.

### 9.2 Link Detection Reuse

- Reuse existing `parse_inline_markup()` from `src/core/format.rs`
- Extract link spans from parsed result
- Check if cursor byte_offset falls within span boundaries
- For Select mode: Find first link span (lowest start offset)

### 9.3 Markdown Link Parsing

**Algorithm:**
1. Scan for `[` character
2. Find matching `]` (track nested brackets)
3. Check if immediately followed by `(` (no whitespace)
4. Find matching `)` (track nested parentheses for block refs)
5. Extract display text from `[...]` and target from `(...)`
6. Determine link type from target:
   - External URI (`spec/60-content-formatting.md` §4.4.3): external link
   - Starts with `[[` and ends with `]]`: Page link
   - Starts with `((` and ends with `))`: Block reference
   - Otherwise: Invalid, render verbatim

**Nested bracket/parenthesis handling:**
- Track depth counter during parsing
- Increment on opening char, decrement on closing char
- Match found when depth returns to 0

**Example:**
```
Text: "[nested (parens)](https://example.com)"
      ^              ^  ^                   ^
      0              16 18                  40

Display text: "nested (parens)" (offset 1-16)
Target: "https://example.com" (offset 19-39)
Link type: HTTP
```

### 9.4 Performance Considerations

- Link detection is O(n) in block text length
- Acceptable for interactive command (user-triggered)
- Markdown link parsing adds minimal overhead (single pass)
- No caching needed (not on hot path)

### 9.5 Link-Target Overlay Display

**Implementation:**
- Detect link under cursor (Edit mode) or first link in block (Select mode).
- Extract target URL/page/block from link span.
- For Markdown links: extract target from `(...)` portion.
- Render Link-Target Box with wrapping and height/width constraints defined in
  `spec/40-rendering-pipeline.md` (§2.2).
- Keep status-bar statistics unchanged.

---

## End of Spec
