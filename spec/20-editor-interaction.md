# Editor Interaction & Navigation

## Non-Goals
- UI styling, themes, plugins


## 1. Core Concepts & Definitions

### 1.1 Block
A Block is the atomic unit of content.

```
Block {
  id: BlockId
  parent: Option<BlockId>
  children: Vec<BlockId>
  text: String
}
```

- text may contain hard line breaks (\n), created only explicitly
- Blocks are ordered among siblings

### 1.2 Visual Line
A Visual Line is a rendered line after soft-wrapping block text to viewport width.

- Purely representational
- Soft wrap has no semantic meaning
- Stored text is never automatically hard-wrapped

### 1.3 Interaction Modes (tri-state)
- **Select mode**:
  - Zero or one block is *selected*.
  - No cursor is shown; selection is blockwise.
  - Arrow Up/Down move selection blockwise; `Alt+Up` / `Alt+Down` move the selected block or selected block group by one sibling slot; Enter enters Edit; Esc clears selection; Tab/Shift+Tab indent/outdent selected block + subtree; Delete removes selected block + subtree. Unmodified Backspace is unbound and has no effect.
  - **Multi-block selection**: Shift+↑/↓ extends/shrinks selection around an anchor block (see §11.2).
- **Edit mode**:
  - A block is focused for text editing; the cursor is visible.
  - Esc switches to Select mode, keeping the same block selected; cursor is discarded.
  - Tab/Shift+Tab indent/outdent the focused block together with its subtree.
  - **Character-wise selection**: Shift+←/→/↑/↓ creates character-wise selection within block (see §11.1).
- **None-selected**:
  - Special Select-mode state with no block selected (default SinglePage entry state). ArrowDown selects first block; ArrowUp selects last block; Enter selects first block and enters Edit.

Application startup target is defined in `spec/90-application-lifecycle.md`.
Current startup behavior enters JournalStream via `OpenJournalStream`; for
SinglePage targets, the default remains **Select mode with no selection**.

> **Rationale:** The tri-state `EditorMode` (Edit / Select / None-selected) is the canonical representation. A two-state model was rejected (conflicts with visual mode semantics). Loose separate fields were rejected (allow invalid state combinations).

### 1.4 Cursor (Edit mode only)
```
Cursor {
  block_id: BlockId
  byte_offset: usize
  preferred_visual_x: usize
}
```
- preferred_visual_x updated on horizontal movement
- Used when moving vertically across visual lines or blocks
- Leaving Edit mode discards cursor position. Entering Edit mode places cursor **after the last character** of the selected block (offset = block.len()).

Rendered-occurrence note:
- In `SinglePage`, the editor tracks an in-memory **single-page cursor context**
  when the same block is rendered in both main content and the Backlinks section:
  - `MainContent`
  - `Backlinks`
- In `JournalStream`, the editor tracks an in-memory **stream cursor context**:
  - `MainContent`
  - `Backlinks { host_page_key }`
- Both contexts are runtime-only, pane-local ViewState. They are not persisted to
  disk and are used for render targeting, navigation, mouse mapping, and
  selected-row action resolution.

### 1.5 Active Block & Mapping
- **Active block** for rendering is:
  - In Edit mode: `cursor.block_id`
  - In Select mode: `selected_block_id` (if any)
- Active block renders raw text; non-active blocks render display text (markers hidden).
- `preferred_visual_x` refers to the visible column of the active block while in Edit mode.
- In Edit mode, if the active block has a parent chain, the renderer MAY show
  a dezent parent-to-focus connector staircase in the indentation/prefix area
  to expose the active block's structural ancestry up to the root without
  changing editing semantics.

### 1.6 Non-focusable spacing rows (headings)
- Heading spacing rows (blank lines inserted before/after headings for layout) are **not cursor- or selection-focusable**.
- Up/Down selection skips spacing rows and date headers.

### 1.7 View Target State (in-memory)
Navigation tracks view state per target in memory (not persisted).

```
ViewTarget {
  SinglePage(PageKey)
  JournalStream
  TasksOverview
}

ViewState {
  mode: Select | Edit
  selected_block_id: Option<BlockId>
  cursor: Option<(BlockId, byte_offset)>
  preferred_visual_x: usize
  scroll_top: usize
  single_page_cursor_context: MainContent | Backlinks
}
```

- Stored when leaving a view target (switching to another target).
- Restored when re-entering the same target.
- Cleared on application exit.

Split View extension:
- When Split View is open, view state is owned by pane and target rather than by
  target alone. The same target may therefore appear in both panes with
  independent selection/scroll/search state.
- Only the active pane may own editable cursor input. Full pane-state semantics
  are defined in `spec/165-split-view-reference-pane.md`.

---

## 2. Interaction Model

### 2.1 Mode State Machine
- States: **None-selected** → **Select** → **Edit** (and back).
- Transitions:
  - None-selected → Select: ArrowDown selects first block; ArrowUp selects last block; Enter selects first block and enters Edit.
  - Select → Select: ArrowUp/Down change selected block; Tab/Shift+Tab indent/outdent selected block + subtree; Delete/DeleteForward delete selected block + subtree; unmodified Backspace is a no-op; Esc clears selection (back to None-selected).
  - Select → Edit: Enter focuses selected block; cursor at end-of-text.
    - Exception: when selection is on a rendered backlink row, Enter opens the selected backlink source block without entering in-place edit; destination mode follows the normal view-target switching rules in §2.3.
  - Edit → Select: Esc switches to Select mode, selecting current block; cursor discarded.

### 2.2 Unified Input Principle (revised)
- Keys are interpreted mode-aware but remain Arrow-first.
- No visible modal prompt; mode is implicit from selection/cursor state.
- Normal Select mode has no built-in command on an unmodified alphabetic key.
  Local mnemonic letters remain permitted inside clearly visible, focused
  purpose-specific dialogs such as the Table Editor.
- `Ctrl+K` is the standard application-command prefix in ordinary Edit, Select,
  and Visual surfaces. It is inactive while a focused dialog, palette, or Table
  Editor owns input. A non-focused Alert Box does not disable the prefix.
- Direct conventional bindings remain available for frequent editor actions;
  the complete standard keymap is defined in `spec/50-command-model.md` §5.

### 2.3 View Target Switching (Navigation Memory)
When switching the active pane between view targets (SinglePage, JournalStream,
TasksOverview, NamespaceTarget, TagTarget, PropertyKeyTarget,
PropertyValueTarget, BlockExcerpt):

- **Store** the current ViewState for the active target.
- **Restore** the stored ViewState for the destination target, if present.
  Restoration brings back the stored mode (Edit/Select), the stored active
  block, the stored cursor offset, and `preferred_visual_x`. Restoration
  overrides the carry-over rule in §2.3.1.
- If no stored ViewState exists for the destination, the destination's mode
  is determined by §2.3.1 and its initial active block by §2.3.2.

#### 2.3.1 Mode Carry-Over Rule

The default principle is **carry-over**: the mode the user was in before the
navigation is preserved on the destination. Exceptions fall into three groups.

**(a) Forced Select** — destination does not support Edit:
- `TasksOverview`, `NamespaceTarget`, `TagTarget`, `PropertyKeyTarget`,
  `PropertyValueTarget`, `BlockExcerpt`.
- Each forced-Select target defines its own initial selection (see §4.5 for
  `BlockExcerpt`; `spec/80-journal-model.md` for journal-derived targets).

**(b) Forced Edit** — semantic intent is to write:
- `JumpToTodayAndEdit`.
- `OpenTaskSourceFromOverview`.
- `ToggleJournalStream` (entering JournalStream from any other target).
- `OpenPageByName` **when the command creates a new page**. If the resolved
  page already existed, `OpenPageByName` uses carry-over mode.
- Mouse click landing on a text position.
- Split View exception: the first primary click inside the inactive pane only
  activates that pane; cursor positioning and this forced-Edit rule apply to a
  later click after the pane is active. See
  `spec/165-split-view-reference-pane.md`.
- Post-mutation cursor placement: `BlockExcerpt` clear-root aftermath,
  `MoveOutOfWorkspace` placeholder.

**(c) Carry-Over** — all other view-target switches preserve the source mode unless
the link-target rules in (d) apply:
- `OpenPageByName` for an already-existing page.
- `OpenPageAndJumpToBlock`.
- Active opening of a selected `PropertyValueTarget` source-page row. Because
  property browse views are forced Select, the source page opens in Select mode
  with no selected block. This rule applies equally to ordinary `Enter` and
  `OpenActionableTarget`.
- Active opening of a selected `NamespaceTarget` concrete-page row. The exact
  existing page opens in Select mode with no selected block or source reveal.
- `OpenJournalDate` / `JumpToJournalDate` / `OpenJournalAtDate`.
- `JumpToPreviousDay`, `JumpToNextDay`.
- Back/Forward navigation history (already restores the per-entry stored mode).

**(d) Link Target** — link-target destinations do not inherit the source mode:
- `FollowLink`, `OpenActionableTarget`, `OpenFirstLink`, and `OpenLinkAtIndex`
  restore a page target's stored `ViewState` when present.
- The selected property source-page row exception in (c) uses its explicit
  property-browse destination contract instead of restoring a stored page state.
- The selected namespace concrete-page row exception in (c) likewise uses its
  explicit namespace destination contract instead of restoring stored page state.
- Without stored state, an existing or newly materialized page target enters Select
  mode with no selected block.
- An existing block-reference target enters Edit mode at the referenced block at
  byte offset `0`, overriding stored state.
- A missing block, external target, video target, or `NoTarget` outcome leaves the
  editor mode unchanged.
- `OpenActionableTargetInReferencePane` uses the destination rules in
  `spec/165-split-view-reference-pane.md` and never carries active mode into the
  inactive pane.
- Page-properties toggle (already restores `property_return_state`).
- Reload/undo paths (already restore `previous_editor_mode`).

#### 2.3.2 Initial Active Block

When entering the destination without a stored ViewState:

**Edit-mode destinations (carry-over Edit, or forced Edit per (b)):**
- `SinglePage` (existing page): cursor at offset `0` of the first regular
  (non-property) content block. If none exists, fall back to the first
  property block. If the page has no blocks at all, create or select the
  first available block per existing empty-page rules.
- `SinglePage` freshly created via `OpenPageByName` (forced Edit per (b)):
  cursor at offset `0` of the page's first block.
- `JournalStream`: cursor at offset `0` of the first block of the anchor
  day (Today for `ToggleJournalStream`, the requested date for
  date-targeted commands).
- Leading page-property blocks do not count as the initial edit target.

**Select-mode destinations (carry-over Select, or forced Select per (a)):**
- `SinglePage`: select the first regular content block. If none exists,
  fall back to the first property block; if the page has no blocks at all,
  selection remains empty.
- `JournalStream`: select the first block of the anchor day.
- Select-only virtual targets: see each target's spec for initial selection.

#### 2.3.3 Fallbacks on ViewState Restore

- If the stored block no longer exists: pick the nearest block in render order. The
  position of a removed block is not stored, so this is the first content block of the
  page, or of the anchor day in the Journal Stream. If the anchor day is not loaded, the
  newest loaded day with a content block is used. A stored block which is now on another
  page counts as removed. Edit and Select mode are kept. This applies to `ViewState` and
  to Back/Forward, also when the block was removed while the entry was stored. A view
  stored without a selection is restored without one, except by `ToggleJournalStream`,
  which then places the cursor on that content block (§2.3.1 (b)).
- If no blocks exist: force Select mode with no selection.
- If cursor `byte_offset` is out of range: set cursor to block start
  (`byte_offset = 0`). If it lies inside a grapheme, use the start of that
  grapheme.
- A character selection is never restored, only the cursor. This applies to every
  stored view: `ViewState`, Back/Forward and the page-properties toggle. The text
  can have changed since, and the stored offsets would then select other text.
- `scroll_top` is clamped to the current valid range after layout.

### 2.4 Selection/Cursor Validity (Robustness)
The editor must remain stable if an active BlockId becomes invalid after a mutation (delete, undo/redo, reload).

- After any **document mutation** (including undo/redo), normalize active references:
  - **Edit mode:** `cursor.block_id` must exist; if not, fall back to nearest block in view order (next, else previous, else first). If none exist, switch to Select mode with no selection.
  - **Edit mode, offsets:** the cursor must lie within the block's text on a Unicode character boundary; otherwise move it to the block end or to the start of the character. A character selection whose anchor is out of range or inside a character is cleared. No command may act on invalid offsets. A cursor between the characters of one grapheme stays where it is: text typed character by character, such as a flag in front of another flag, joins with the text behind the cursor until it is complete.
  - **Select mode:** `selected_block_id` must exist; if not, pick fallback as above or clear selection if no blocks exist.
  - **Multi-block selection:** if any selected BlockId is missing, clear multi-block selection and re-evaluate `selected_block_id` via fallback.
- Renderer must treat missing active blocks as **no active selection** without panicking.
- Optional (debug builds): assert invalid references to catch bugs early; release builds must recover safely.

Journal Stream disambiguation:
- If a `block_id` is valid but appears in multiple stream locations (source + backlinks),
  cursor/selection targeting MUST use `stream context` to keep the active visual location stable.

Single Page disambiguation:
- If a `block_id` is valid in both main content and the Backlinks section,
  cursor/selection targeting MUST use `single-page context` to keep the active
  visual location stable.
- A stored `SinglePage` Backlinks selection is valid when the block exists and is
  in the current page's rendered backlink order, even when another page owns it.
- A missing, stale, or no-longer-rendered Backlinks selection falls back according
  to §2.3.3 and resets single-page context to `MainContent`.

### 2.5 Page Properties Editing (Frontmatter UX)

**Definitions:**
- **Property area:** Contiguous prefix of `root_blocks` where each block has `BlockType::Property`.
- **Content area:** All blocks after the property area.

**Editing rules:**
- Property block text is edited like normal text (free-form, no validation).
- Split/merge operations are allowed **between property blocks**, regardless of syntax.
- A property block must **never merge** with the first content block (preserve boundary).
- A property block must **never become parent** of another block.
- Indent operations that would make a property block the new parent are rejected and must leave the document unchanged.
- Rejected property-parent indent attempts show a warning: `Einrücken nicht möglich: Frontmatter-Zeilen können keine Kindblöcke haben.`

**Enter behavior (property area):**
- Non-empty line: normal split behavior (text-editor-like).
- Empty line: treat Enter as an explicit **exit** action:
  - Jump to the first content block (position 0), creating one if missing.
  - Delete the empty property block used for exit.
- The empty-block outdent behavior does **not** apply to property blocks.

**Page-properties toggle (`Ctrl+K p` by default):**
- **When in content area:**
  - Store current cursor position and mode as `property_return_state`.
  - Jump to the first property block.
  - If none exist, create an empty property block at top and place cursor at start (empty line, no `:: ` prefix).
- **When in property area:**
  - Jump back to `property_return_state`.
  - If missing/invalid, fallback to first content block at position 0 (create if missing).
- **In Journal Stream:** the command has no effect (no properties in this mode).

**Journal pages:** their property lines are not displayed
(`95-persistence.md` §5.1), so cursor and selection never reach them. Entry
targets and navigation use content blocks only; a journal day without content
blocks counts as empty. The page-properties toggle also has no effect on a
journal day opened as a single page. The first content block behaves as if no
property line preceded it, so a rejected indent shows no property-parent
warning. Opening such a line as a search result or as a link source leads to the
day's first content block. Where the line itself is displayed, in a backlinks
section or as the root of a block excerpt, it stays reachable.

**Return state rules:**
- Store cursor position and mode only (Edit/Select).
- A character selection is not restored (§2.3.3). Restoring a block selection is
  optional; if complex, clear it on return.
- Stored globally and **cleared on page switch**.
- Only applied when the user executes `GoToPageProperty` from within the property area.

**ViewState interaction:**
- ViewState is stored per page (SinglePage PageKey).
- `ViewState` may point to property blocks or any other real `BlockId`.
- ViewState must not target non-block UI rows (spacing, separators, section headers).

**Autocomplete (property area):**
- Property autocomplete is available only in `Edit` mode while the active block is a page-property block on a normal page.
- **Key autocomplete** is active while the cursor is in the property-key span before `::`.
- Key suggestions are case-insensitive and come from known page-property keys in the workspace plus the built-in well-known keys `tags` and `alias`.
- Typing `::` at the start of an empty page-property line also opens key suggestions immediately. Further key characters after this prefix filter the same page-property pool: `::sta` can offer `status`. Accepting it replaces the prefix and query with `status:: `, leaving the cursor after the space. No suggestion is inserted without confirmation.
- Accepting a key suggestion replaces only the active key query span and preserves the rest of the line.
- If the accepted key is followed by no delimiter yet, insertion normalizes the active key/query span to `key:: ` and places the cursor after the trailing space.
- **Value autocomplete** is active once the property line contains a parsable `key:: value` shape and the cursor is in the value area.
- Value suggestions are selected **per property key**:
  - `tags`: suggest tag values from the tag index, matching and inserting only the active comma-separated segment
  - `alias`: suggest alias values collected from `alias::` properties across normal pages, matching and inserting only the active comma-separated segment
  - any other key: suggest previously seen values from the same property key across normal pages, matching and inserting the active value query span
- Accepting a value suggestion replaces only the active value query span for the current key, not the full property line.
- `Up`/`Down` navigate the property autocomplete popup; `Enter` accepts the selected suggestion; `Escape` dismisses the active property autocomplete session until the cursor leaves the current query span.
- Property autocomplete reuses the standard autocomplete overlay behavior where possible (same popup chrome, same 10-item cap, same wrapping selection behavior unless a later spec overrides it).
- Property autocomplete MUST NOT open merely because the cursor lands on a property block during navigation or page opening.
- It opens only after text insertion within the active property block, and only when the cursor is at the end of that property line after the insertion.
- As a special case, pressing `Enter` at the end of a non-empty property line may open key autocomplete for the newly created empty property line, because this is an explicit property-line creation action rather than passive navigation.

**Autocomplete (content blocks):**
- In `Edit` mode on an editable source content block of the active pane, typing `::` as the first two characters of a logical line opens key suggestions immediately. This applies to the first line and continuation lines on normal, journal and mounted pages. It does not apply to read-only virtual rows, query text or text inside a block-local fenced snippet. The trigger is at byte offset zero within the logical line: leading whitespace, existing text and `::` within prose do not trigger it. Moving the cursor or selecting text does not open it.
- While this prefix session is active, subsequent key characters without whitespace or `:` filter its suggestions case-insensitively. Accepting `::sta` as `status` replaces only the prefix and query on that line with `status:: ` and places the cursor after the space; surrounding lines and characters remain unchanged. If there are no suggestions, `Enter` dismisses the session without splitting the line. No candidate is inserted without confirmation. `Escape` dismisses the session and leaves the exact typed text intact; it must not reopen merely from the resulting cursor position. Existing link/tag popup precedence and property-popup navigation remain unchanged.
- On a content block's **first** line, suggest only the built-in `template` key. `due`, `priority`, `id`, `collapsed` and user-defined block keys are not offered there. On a **continuation** line, suggest `template` and previously used user-defined block keys. Suggest `due` and `priority` only when that block's first line begins exactly with `TODO `, `DOING ` or `DONE `; never suggest `id` or `collapsed`. These metadata keys remain manually typeable. Do not offer page-only built-ins `tags` or `alias` merely because they occur in frontmatter; a key actually used in content may still be offered there as a user-defined block key.
- The user-defined pool consists of distinct keys from valid property-shaped continuation lines of real content blocks in the current workspace, including normal, journal and mounted pages and template subtrees, outside block-local fenced snippets. It excludes frontmatter, virtual views, the built-in context-specific keys `template`, `due` and `priority`, metadata keys and key-like prose that does not meet `95-persistence.md` §3.1. The built-in keys follow their context rules above even when they have already occurred in content. Unsaved edits and Undo/Redo count; successful external reload/import and workspace switching update the pool. Case-insensitive matching and deterministic deduplication must retain access to every eligible key via filtering: the popup displays at most ten matches, but the searchable pool is not truncated. Do not scan all workspace block text on each repaint.
- Content-block completion suggests **keys only**, not values. It leaves property text editable and persistent under `95-persistence.md` §3; it does not turn ordinary block text into frontmatter or create a new property editor. Existing frontmatter key and value autocomplete remains unchanged outside the new prefix entry path. Applying a suggestion is a normal Command -> Transaction text edit on the currently editable source line, not a write to a derived view; stale or ineligible sessions must not mutate data.

---

### 2.6 Query Block Interaction

Query blocks use the container syntax defined in
`spec/60-content-formatting.md` §3.6 and remain ordinary document blocks with
specialized render behavior.

**Scope:**
- Query blocks may appear on any page type that supports ordinary content
  blocks.
- v1 query source scope supports `FROM pages` and `FROM blocks`.

**Edit mode behavior:**
- When a query block is the active block in Edit mode, the user edits the raw
  stored text of the query container directly.
- The full query text remains visible in Edit mode, including `{{query` and the
  closing `}}`.
- All ordinary text-editing commands (`InsertText`, `DeleteBackward`,
  `SplitBlock`, hard line breaks, selection replacement, etc.) operate on the
  raw query text exactly like any other block.
- Query results are not shown while the block is actively edited.

**Select mode behavior:**
- When a query block is selected or otherwise non-focused, its computed result
  is rendered instead of the raw query text.
- v1 supports `VIEW TABLE` and `VIEW LIST` result presentations.
- The query block itself remains one stored block in the document model.
  Query result rows/cells do not become independent editable document blocks.
- Rendered result rows may be selected as virtual rows within the selected query
  block's rendered result.
- Enter from Select mode on the query block's raw block selection enters Edit
  mode on the underlying raw query text, not on the rendered result cells.
- Enter on a selected rendered result row opens that row's unambiguous source
  when one exists; rows without an unambiguous source treat Enter as a no-op
  success.
- For `FROM pages` results, source opening uses the existing page-opening
  behavior.
- For `FROM blocks` results, source opening navigates to the matched block: a
  normal-page source opens the containing page and positions the cursor on the
  block; a journal-page source opens Journal Stream at that date and positions
  the cursor on the block.
- Moving selection away from the query block clears query-result row selection
  unless a later spec defines restoration.
- Result-row selection may be preserved across recomputation only when the same
  stable result row still exists; otherwise it remaps to the nearest valid row
  or clears when no rows remain.

**Validation and error behavior:**
- If the query container is syntactically recognized but the query body fails to
  parse or analyze, Select/non-focused rendering shows a block-local query error
  presentation instead of raw query text.
- Returning to Edit mode always exposes the original raw query text so the user
  can correct it.

**Recomputation:**
- Query results MUST be recomputed whenever either:
  - the query block text changes, or
  - workspace data relevant to the query result changes (for example page
    properties, page names, page existence, inline tag membership, block text,
    or block position).
- Recomputing a query result MUST NOT mutate the underlying query text block.
- Query result recomputation MUST be decoupled from routine viewport rendering:
  rendering a visible query block may reuse a valid cached result and MUST NOT
  repeatedly scan the workspace on every frame when neither the query block nor
  relevant workspace data changed.
- Selection highlighting and result-row remapping MUST reuse the same current
  query result snapshot when available; they MUST NOT trigger an additional full
  query execution for the same query block during the same render/update pass.
- `FROM blocks` queries may conservatively invalidate on broad document changes
  in v1, but the invalidation check itself MUST be cheap compared with executing
  the query over all workspace blocks.

**v1 language behavior:**
- `WHERE` expressions support `AND`, `OR`, `NOT`, and parentheses.
- Supported field paths are:
  - `page.link`
  - `page.name`
  - `page.properties.<key>`
  - `block.link`
  - `block.text`
  - `block.page`
  - `block.tags`
- Supported operators are:
  - `IS` for scalar fields
  - `CONTAINS` for scalar text fields
  - `HAS` for multi-value fields, in v1 at minimum `page.properties.tags`
    and `block.tags`
- Optional result modifiers are:
  - `ORDER BY page.name ASC|DESC`
  - `ORDER BY block.page ASC|DESC`
  - `LIMIT <n>`
- Supported views are:
  - `VIEW TABLE`
  - `VIEW LIST`

**Acceptance criteria:**
- QB-I1: A selected query block shows computed results instead of the raw query
  text.
- QB-I2: Enter on the query block's raw block selection enters Edit mode and
  reveals the raw `{{query ...}}` text for editing.
- QB-I3: Query result rows are not independently editable blocks.
- QB-I4: A parse/analysis error in the query body is recoverable by returning to
  Edit mode and changing the raw query text.
- QB-I5: A selected rendered result row opens its unambiguous source when
  activated: page results open their source page, block results open their
  source block, and rows without an unambiguous source no-op successfully.
- QB-I6: Result-row selection is cleared or remapped deterministically when the
  rendered result set changes.
- QB-I7: `FROM blocks` result navigation follows normal view-target switching
  rules for normal pages and journal pages and does not edit generated result
  rows in place.
- QB-I8: Keeping a `FROM blocks` query block visible does not cause repeated
  workspace-wide query execution during unchanged renders; editing relevant
  source data still refreshes the result.

---

## 3. Navigation Rules (Arrow-First, mode-aware)

### 3.1 Horizontal Movement (Edit mode)

Left:
- If byte_offset > 0: move cursor left by one grapheme
- If byte_offset == 0:
  - Move to previous block if any
  - Cursor at end of previous block
  - Update preferred_visual_x

Right:
- If byte_offset < text.len(): move cursor right by one grapheme
- If at end of block:
  - Move to next block if any
  - Cursor at start of next block
  - Update preferred_visual_x

### 3.1.1 Word-wise Horizontal Movement (Ctrl+Left/Right, Edit mode)

Ctrl+Left:
- Move cursor to start of previous word boundary within block
- If at block start and previous block exists: move to end of previous block (word boundary there)
- Word boundary definition: Unicode word boundary per `unicode-segmentation::split_word_bound_indices`, skipping contiguous whitespace as separator

Ctrl+Right:
- Move cursor to start of next word boundary within block
- If at block end and next block exists: move to start of next block
- Word boundary definition as above

`Alt+Left` / `Alt+Right` are navigation-history aliases in every ordinary
editor mode; they do not perform word movement.

### 3.2 Vertical Movement (Visual-Line Based, Edit mode)

Up:
- If previous visual line exists in same block:
  - Move cursor to that line at preferred_visual_x
- Else if previous block exists:
  - Move to last visual line of previous block
  - Cursor x = preferred_visual_x (or nearest) using the target block's render mode
- Else: no-op

Down:
- If next visual line exists in same block:
  - Move cursor to that line at preferred_visual_x
- Else if next block exists:
  - Move to first visual line of next block
  - Cursor x = preferred_visual_x (or nearest) using the target block's render mode
- Else: no-op

Journal Stream note:
- If the immediately adjacent visual target would resolve to the same source
  `block_id` only in a different `stream context` (for example a rendered
  backlink followed by that block's source-day main-content instance, or the
  reverse), `Up`/`Down` MUST continue to the next distinct block instead of
  re-targeting the same block immediately.

### 3.2.1 Blockwise Selection Movement (Select mode)
- Up:
  - If a block is selected: select previous block in depth-first order; skip heading spacing rows and date headers.
  - If none selected: select the **last** block of the page/stream.
- Down:
  - If a block is selected: select next block in depth-first order; skip heading spacing rows and date headers.
  - If none selected: select the **first** block of the page/stream.
- Selection movement is blockwise (ignores visual lines) and independent of wrap width.
- In the Task Cockpit, a selected first/last task stays selected when `Up`/`Down` respectively reaches the boundary; see `spec/180-task-cockpit.md` §4. The no-selection rules above remain unchanged.
- In Journal Stream, blockwise `Up`/`Down` uses the same distinct-source rule as
  Edit mode: a pure `stream context` change for the same `block_id` is skipped.

### 3.2.2 Container Home/End (Home/End, Select mode)

Select mode uses container-local jump semantics. Edit mode keeps the existing
line-based `Home` / `End` behavior from section 3.3.

Container definition:
- **Single Page:** the current page
- **Journal Stream:** the current day that owns the selected block or backlink host section

Home:
- Select the **first normal content block** of the current container.
- If the selection is already inside that container's backlinks section, `Home`
  returns to the first normal content block of the same container.
- Restores the viewport scroll position to the **top of that container**.
- If no block is selected, select the first normal content block of the current
  container/view.

End:
- Select the **last normal content block** of the current container on first
  invocation.
- If the selection is already on that last normal content block and the
  container has backlinks, a repeated `End` selects the **last backlink block**
  of the same container.
- If the selection is already inside that container's backlinks section, `End`
  selects the last backlink block of the same container.
- If no block is selected, select the last normal content block of the current
  container/view.

Notes:
- Date headers, page headers, backlinks headers, and spacing rows are never selectable.
- `Home` / `End` in Journal Stream do **not** jump across multiple days.
- Repeated `End` provides deliberate access to backlinks without changing the
  meaning of "end of authored content" on the first invocation.
- SinglePage blockwise and pagewise movement resolves its current and target row
  by `(block_id, single_page_context)`, so a self-backlink does not change the
  traversal of its main-content occurrence.

### 3.2.3 Pagewise Selection Movement (PageUp/PageDown, Select mode)

`PageUp` / `PageDown` are blockwise jumps in Select mode:
- Move the selection by approximately **one visible viewport height** worth of
  selectable blocks.
- Skip non-selectable rows (date headers, spacing rows, backlinks headers, page headers).
- Preserve the current container/day when possible, but crossing into adjacent
  containers is allowed if the viewport-sized jump reaches beyond the boundary.
- If no block is selected:
  - `PageUp` selects the first selectable block in the current view
  - `PageDown` selects the last selectable block in the current view

### 3.2.4 Block Movement (Alt+Up/Down, Select mode)

`Alt+Up` / `Alt+Down` move the current Select-mode block selection structurally:
- **Single selected block:** move that block together with its subtree by one
  structural slot up/down.
- **Multi-block selection:** move the selected block group as one unit, keeping
  internal order and subtree structure unchanged.
- Applies only in **Select mode**. Edit mode behavior remains unchanged.

Container and validity rules:
- **Multi-block selection** movement is **container-local**.
  - Child blocks move only within the current parent's `children` list.
  - Root blocks move only within the current page's/day's `root_blocks` list.
- **Single-block selection** follows these rules:
  - If a previous/next sibling exists in the current container, move within that
    container by one sibling slot.
  - If the block is the first/last child of its parent and the parent has a
    previous/next sibling in the same page/day, the block may move under that
    parent sibling, preserving its relative indentation depth.
  - `Alt+Down` inserts the moved block as the **first child** of the next parent
    sibling in that case.
  - `Alt+Up` inserts the moved block as the **last child** of the previous
    parent sibling in that case.
- Movement MUST NOT cross page/day boundaries in `JournalStream`.
- Multi-block movement is allowed only when the selected structural root blocks
  belong to the **same sibling container** and form a **contiguous sibling
  group** there.
- If the move is not structurally valid, it is a **no-op success** and leaves
  selection unchanged.

Frontmatter and virtual-view rules:
- Root content blocks MUST NOT move above frontmatter/property root blocks.
- In `TasksOverview`, `NamespaceTarget`, and `TagTarget`, `Alt+Up` /
  `Alt+Down` are no-op success unless a later spec defines specialized row
  movement there.

Postconditions:
- The same block selection remains active after a successful move.
- Undo/redo MUST restore both structure and selection deterministically.

### 3.2.5 Table Row Navigation (Select mode)

Select mode remains block-based by default, but rendered Markdown tables may
expose a block-local row target for finer navigation inside one selected block.

Applicability:
- Applies only to recognized rendered Markdown table segments in non-focused
  display mode.
- Does **not** change document structure: table rows are not promoted to
  document blocks.
- Applies only while a concrete block is selected in Select mode.

Scope and simplifications:
- v1 supports table-row navigation only for the common case where the selected
  block contains at most one relevant table segment.
- A block may still render multiple tables, but row-level navigation and
  row-scoped actions do not need special support for multiple table segments in
  one block.
- If multiple table segments exist in one block, the implementation may
  deterministically consider only one segment or fall back to ordinary
  block-level selection behavior.
- This is acceptable because Sinota is block-based and users are expected to
  split independent information into separate blocks rather than stacking
  multiple unrelated tables in one block.

Entry:
- When the selected block contains a supported rendered table segment, the user
  may enter table-row navigation for that segment.
- Entering table-row navigation does **not** select the whole table separately;
  it activates a row target inside the already selected block.
- Only table body rows are row-selectable in v1.
- Header rows and delimiter/separator rows are not independently selectable.
- Non-table text lines above or below the table remain outside the row target.
- While a table-row target is active and table borders are enabled, the table
  segment is rendered with a continuous outer frame.
- The top and bottom edges of that frame MUST span the full table segment and
  the corner glyphs MUST follow the table `border_style`.
- `BorderStyle::Rounded` MUST use rounded corners for the active table frame.

Movement semantics:
- While table-row navigation is active, `Up` / `Down` move between body rows of
  the active table segment instead of moving immediately to the previous/next
  document block.
- `Up` on the first body row exits table-row navigation and returns to ordinary
  block selection on the same block.
- `Down` on the last body row exits table-row navigation and returns to
  ordinary block selection on the same block.
- After table-row navigation has exited, a further ordinary navigation command
  may move to the previous/next block as usual.

Row-range selection:
- While table-row navigation is active, `Shift+Up` / `Shift+Down` extend or
  shrink a contiguous selection over body rows within the active table segment.
- This row-range selection is confined to the active table segment.
- It must not extend into non-table text in the same block or into another
  block.

Row-scoped actions:
- While table-row navigation is active, numbered link-follow commands
  (`Alt+1` ... `Alt+0`) enumerate and target links from the active body row or
  selected body-row range rather than from the whole block.
- Clipboard copy commands operate on the active body row or selected body-row
  range rather than on the whole block.
- Outside table-row navigation, existing block-based behavior remains
  unchanged.

Edit-mode relationship:
- Entering Edit mode from a block with an active table-row target still enters
  ordinary block-based raw-text editing.
- The implementation should place the cursor near the raw line that
  corresponds to the active table body row when that mapping is available.

### 3.3 Line Home/End (Home/End, Edit mode)

Home:
- Move cursor to start of current visual line (x=0) respecting soft wrap.

End:
- Move cursor to end of current visual line (last grapheme of that visual line).

### 3.4 Document Home/End (Ctrl+Home / Ctrl+End, Edit mode)

Ctrl+Home:
- Move cursor to first grapheme of the first block of the current page (block order as rendered).

Ctrl+End:
- Move cursor to last grapheme of the last block of the current page.

---

## 4. Editing Semantics (mode-aware)

### 4.1 Enter (Block Split, Edit mode)

Enter on empty block (non-property):
- If the block has a parent (can outdent): **outdent** the block (same as Shift+Tab)
- If the block has no parent: follow the "Enter at start of block" behavior below
- This does **not** apply to property blocks (see property area rules)

Enter in middle of block:
- Split block at cursor position
- Upper block keeps left text
- New block inserted directly below
- New block gets right text
- Cursor moves to start of new block

Enter at end of block:
- If the block has children: create new empty **first child** block
- Else: create new empty block below (next sibling)
- If `editor.auto_indent_after_heading_enter = true` and the source block is a
  heading block (`# ` / `## ` / `### ` / `#### ` on first logical line), indent
  the newly created block by one additional level relative to the source block.
- Cursor moves to new block start

Enter at start of block:
- Create new empty block above
- If the current block is **not empty**: cursor moves to the new block
- If the current block is **empty**: cursor remains in the current block

A `list:: numbered` line at the end of a block stays with that block when it is
split (Enter) or merged with a following block (§4.3, §4.4); see
`spec/194-numbered-lists.md` §6.

### 4.2 Hard Line Breaks

- Shift+Enter inserts \n into block text
- Cursor moves to next logical line
- Soft wrap still applies
- Quote blocks (`> ` on first logical line) use the same hard-line-break behavior as ordinary blocks.
- Empty logical lines inside quote blocks are allowed and preserved.
- Quote-attribution children (`-- ` as direct child of a quote block) do not receive special editing commands in the MVP.

### 4.3 Delete (forward delete, Edit mode)

Delete in middle of block:
- Delete next grapheme (grapheme-aware)

Delete at block end:
- If current block has children:
  - Merge first child into current block.
  - If merged child had children, reparent them to current block at the merged child's former position.
- Else if next block exists:
  - Merge current block with next block.
  - If merged next block had children, reparent them to current block (preserving child order).
  - Cursor moves to merge point (start of what was the next block in the merged text)
- Else: no-op

#### 4.3.1 Delete Word (Ctrl+Delete)

Ctrl+Delete in middle of block:
- Delete from cursor to start of next word boundary (exclusive), grapheme- and word-boundary aware.
- If cursor is on whitespace, delete contiguous whitespace plus following word.

Ctrl+Delete at block end:
- If next block exists: merge with next block and continue deletion into that block up to its next word boundary; cursor at merge point.
- If merged next block had children, reparent them to current block (preserving child order).
- Else: no-op.

### 4.4 Backspace (Edit mode)

Backspace in middle of block:
- Delete previous grapheme

Backspace at block start:
- If previous block exists:
  - Merge current block into previous block.
  - If merged current block had children, reparent them to previous block (preserving child order).
  - Cursor moves to merge point
- Else: no-op

**Auto-pairing special case:**
- If the cursor is directly **after** an auto-paired opening character and the next
  character is its matching closing character (i.e., text is `()`/`[]`/`{}`/`""`/`''`/````),
  Backspace deletes **both** characters and leaves the cursor at the original opener position.

#### 4.4.1 Backspace Word (Ctrl+Backspace / Alt+Backspace)

Ctrl+Backspace or Alt+Backspace in middle of block:
- Delete from cursor back to previous word boundary (inclusive), grapheme- and word-boundary aware.
- Word boundary definition as in §3.1.1, so Ctrl+Backspace stops where Ctrl+Left stops (e.g. `foo-bar|` deletes `bar`; `foo_bar|` and `foo.bar|` delete the whole word).
- If cursor is on whitespace, delete contiguous whitespace plus the preceding word segment.
- If only whitespace precedes the cursor, delete back to block start.

Ctrl+Backspace or Alt+Backspace at block start:
- If previous block exists: merge current into previous, then delete back to previous word boundary within merged text; cursor at resulting position.
- If merged current block had children, reparent them to previous block (preserving child order).
- Else: no-op.

#### 4.4.2 Merging Beside a Fence Line

This applies to every merge of content blocks in §4.3 to §4.4.1. A fence line is a line whose
trimmed text starts with ` ``` ` (`spec/60-content-formatting.md` §3.4.2).
- If the text before the merge point ends with a fence line, or the text behind it begins with
  one, the merge puts a line break between them. Otherwise the texts are joined as they are.
- No line break is added if one of the two texts is empty or the first already ends with a
  line break.
- For the word commands, the texts that remain after the deletion count. The added line break
  is not deleted by the same command.
- The merge point, where the cursor is placed, is behind the added line break. For
  Ctrl+Backspace, the cursor is before it, at the place of the deletion.
- One Undo restores both blocks.

> **Rationale:** Joined without a line break, an opening fence behind text is no longer a
> fence, so its closing line opens a snippet. Text joined to a closing fence belongs to the
> fence line, which is hidden in rendering.

### 4.5 Delete in Select mode (structural)
- Delete / DeleteForward in Select mode:
  - Remove the selected block **and its entire subtree** as one structural operation.
- Unmodified Backspace is unbound and has no effect in Select mode.
  - After deletion, restore selection to the next visible block after the deleted subtree.
    - For a selected block with descendants, the successor must be computed after the
      subtree's last visible descendant, not from the selected root's first child.
    - If no next block exists, select the previous visible block.
    - If neither exists, clear selection (None-selected).
  - If deletion would leave a normal `SinglePage` or a journal-day page with no
    remaining root blocks, create one new empty root block immediately and select
    that block instead of leaving the page empty.
  - Undo restores subtree and prior selection to the deleted block.
  - Redo reapplies the same deletion set (same roots + descendants) deterministically.
  - If undo restores deleted root blocks, those roots must be reattached to their original
    page ownership so normal page-local navigation and later mutations can target them.

### 4.6 Mode Switching
- Esc in Edit mode: switch to Select mode, selection = current block, cursor discarded.
- Esc in Select mode: clear selection; remain in Select mode with no selection.
- Enter in Select mode: enter Edit mode on selected block; cursor at end-of-text.
  In a block that ends with the numbering line of a list, end-of-text is the end
  of the text before that line (`194-numbered-lists.md` §6); this also applies to
  the other entries at end-of-text.
- Enter when no selection: select first block, then enter Edit.

Tasks Overview exception:
- In `TasksOverview`, `Enter` does not enter Edit mode.
- Instead, it opens the selected task's source block and enters Edit mode there
  with the cursor at end-of-text.
- An ordinary-page source opens in `SinglePage`; a journal-page source opens in
  `JournalStream` anchored to the source date.

Namespace and tag target exceptions:
- In `NamespaceTarget`, `Enter` on a selected concrete-page row opens that exact
  existing page as `SinglePage` in Select mode with no selected block or source
  reveal and without restoring stored page state.
- In `TagTarget`, `Enter` on a selected source-block row opens the exact source in
  Edit mode. Ordinary-page sources use `SinglePage`; journal-page sources use
  `JournalStream` anchored to the source date.
- Namespace and tag result rows are virtual navigation rows and are never edited in
  place. Empty, missing, or stale row identities are successful no-ops.
- Row identity, initial selection, non-materialization, and source ownership are
  defined in `spec/61-indexing-links-backlinks.md` §§2.4–2.5.

### 4.7 Auto-Pairing (Edit mode)
When the user types any of: `(`, `[`, `{`, `"`, `'`, or `` ` ``:

- **No active selection:** Insert the opening character and its closing pair immediately after it.
  - Cursor moves forward by one position and sits between the pair.
  - `'` is paired only at an opening position: at the block start, at the start
    of a logical line, or directly after whitespace, `(`, `[` or `{`. Elsewhere
    `'` is inserted alone, so apostrophes (`don't`) and code such as `&'a`
    stay single.
- **Active character selection:** Do **not** replace the selection.
  - Insert the opening character **before** the selection and the closing character **after** it.
  - The selection remains active and still covers the originally selected text.
  - The selection anchor/cursor offsets shift by +1 to account for the inserted opener.
- **Typing a closing character over an auto-paired closer:**
  - If the cursor is directly **before** an auto-paired closing character and the user types
    that same closing character, do **not** insert a new character.
  - Instead, move the cursor one position to the right (skip over the existing closer).
- **Typographic quotes:** When `editor.smart_quotes` is not `off`, typing `"`
  or `'` follows `spec/190-typographic-quotes.md` instead, including its
  Backspace and undo rules; this section still applies in the contexts it
  excludes.

Selection-wrap extension:
- If an active character selection exists and the user types `*`, do **not** replace the selection.
  - Insert `*` before the selection and `*` after it.
  - The selection remains active and still covers the originally selected text.
  - The selection anchor/cursor offsets shift by +1 to account for the inserted opener.
- If no character selection is active, typing `*` remains ordinary text insertion (no auto-pairing).

### 4.8 Page-Link Autocomplete Trigger
- The page-link autocomplete popup opens **only** on the input event that types the **second** `[` (i.e., the text becomes `[[`).
- Moving the cursor into existing `[[...]]` **never** opens the popup.
- If a character selection is active, typing `[` wraps the selection per §4.7 and **does not** open the popup (even if the text becomes `[[`).

### 4.8b Tag Autocomplete Trigger
- The tag autocomplete popup opens **only** on the input event that types `#` at a valid tag-start position.
- Valid tag-start positions are:
  - the start of a block, or
  - immediately after whitespace.
- Moving the cursor into existing `#tag` text **never** opens the popup.
- If a character selection is active, typing `#` does **not** open the popup.
- Typing `#` anywhere else, including directly after non-whitespace text, does **not** open the popup.

### 4.9 Block Collapse (Select + Edit)
- **Commands:** `ToggleBlockCollapse`, `CollapseBlock`, `ExpandBlock`
- **Keybindings:**
  - `Left` (Select mode) -> `CollapseBlock`
  - `Right` (Select mode) -> `ExpandBlock`
- **Select mode:**
  - `CollapseBlock` collapses the selected block **only if it has children**.
  - `ExpandBlock` expands the selected block **only if it has children**.
  - Both commands are idempotent (no-op if already in target state).
  - Leaf blocks are no-ops.
- **TasksOverview:** The commands apply to the selected task's source block
  with the same semantics and `collapsed::` persistence; child blocks shown
  below a task are not selectable there (`spec/180-task-cockpit.md` §3.5).
- **Edit mode:** Collapse commands switch to Select mode (same as `Esc`), keep the same block selected, then apply collapse/expand semantics.
- **Persistence:** Collapsing writes `collapsed:: true` on the block. Expanding removes the `collapsed::` property.
- **Selection semantics:** Collapsing hides children but they remain part of the selected subtree.
- **External collapse:** If an external edit collapses an ancestor of the current cursor/selection, move selection/cursor to the nearest visible ancestor (the collapsed parent).
- **Backlink-context exception:** In Journal Stream, if the active cursor/selection is on a
  rendered backlink instance (`stream context = Backlinks`), visibility recovery
  MUST NOT remap it to a collapsed source-page ancestor just because that source
  instance is hidden in main content.
- **Scope:** Works identically in Single Page and Journal Stream modes.

### 4.9a Numbered Lists (Select + Edit)
- **Command:** `ToggleNumberedList`, no default keybinding. It adds or removes
  the `list:: numbered` line of the list that contains the current block;
  behaviour and availability: `spec/194-numbered-lists.md` §5.

### 4.10 Task Status Cycle (TODO -> DOING -> DONE)
- **Command:** `CycleTaskStatus`
- **Default keybinding:** `Ctrl+T`
- **Scope:** Works identically in Single Page and Journal Stream modes.

**Cycle order:**
- `no status -> TODO -> DOING -> DONE -> no status`
- Optional time tracking modifies only the DOING -> DONE transition when an
  interval is open or tracking data is invalid. TODO -> DOING never starts an
  interval, even with existing invalid time lines. DONE -> no status preserves
  the history. See `spec/184-task-time-tracking.md` §2.

**Status recognition:**
- A block has task status only if its text starts at offset `0` with:
  - `TODO `
  - `DOING `
  - `DONE `
- Any other prefix is treated as plain text (no status).

**Availability:**
- The command is available for every active editable block, whatever its
  current status or content: plain and empty blocks, headings, fenced code
  blocks and blocks with `key:: value` properties. The Command List offers it
  and `Ctrl+T` executes it there; it is not rejected as unavailable.
- **Product decision 2026-12-22:** no block kind is excluded; a status inserted
  before a fence or heading marker is plain text and can be undone.

**Edit mode behavior:**
- Applies cycle to `cursor.block_id`.
- Only the leading status token and following single space are inserted/replaced/removed.
- Remaining task text is preserved exactly.
- Cursor remains on the same block; cursor offset is adjusted to remain on the
  same logical text character when possible.

**Select mode behavior:**
- Applies cycle to selected block.
- Mode remains `Select`; selected block stays selected.

**Config-gated fold transitions:**
- Controlled by `editor.task_status_auto_fold`.
- Applies in Edit and Select mode (including `TasksOverview`, where the source
  block is mutated).
- If enabled and the target block has children:
  - `DOING -> DONE`: auto-collapse the block.
  - `DONE -> no status`: auto-expand the block.
- For blocks without children: no fold-state change.
- For all other cycle transitions: no fold-state change.

**Tasks Overview behavior:**
- In `TasksOverview` Select mode, `CycleTaskStatus` applies to the selected task's
  source block (not to a virtual row buffer).
- If cycling yields `DONE` (or no status), and the task no longer matches
  overview filters, it disappears from the overview after rebuild.
- Selection remaps to the nearest remaining task row; if none remain, selection
  becomes empty.

**Empty-block behavior:**
- Empty text cycles as:
  - `"" -> "TODO " -> "DOING " -> "DONE " -> ""`
- In Edit mode, the first `"" -> "TODO "` transition places the cursor after the
  inserted `TODO ` prefix so immediate task-text entry continues naturally.

**Split/Merge interaction:**
- `SplitBlock` and merge operations treat task text as plain block text.
- No special split/merge semantics are added for task-status blocks.

> **Rationale:** Keyword-based task state (`TODO`/`DOING`/`DONE`) was chosen over Markdown checkbox syntax (`- [ ]`/`- [x]`) — checkboxes conflict with current list semantics and introduce ambiguous parsing. A single shared style for all task states was rejected (insufficient visual differentiation, no de-emphasis path for completed tasks).

### 4.11 Tasks Overview / Task Cockpit (Read-Only Virtual Page)

The existing `TasksOverview` virtual target evolves into the Task Cockpit.
`spec/180-task-cockpit.md` defines inclusion, due/priority parsing, sorting,
grouping and the session-scoped completed toggle.

- The existing `Ctrl+K t` shortcut and configured Tasks page name open it in
  Select mode. Virtual rows cannot be edited directly.
- `Ctrl+T` changes the selected real source task; source-backed cockpit
  commands can edit its due and priority via keyboard dialogs, following
  `spec/180-task-cockpit.md` §§4–5.
- Each task row shows the task's child subtree; `Left`/`Right` collapse and
  expand the selected task's source block (`spec/180-task-cockpit.md` §3.5).
- Optional tracking commands act on the same real source task in this view,
  and on the active source block in normal pages and journals; see
  `spec/184-task-time-tracking.md` §2 and §5.
- `Enter` opens the exact original source block in Edit mode: `SinglePage`
  for normal sources, `JournalStream` for journal sources, with normal history
  and return behaviour.
- The second status-bar line may display TODO/DOING counts from the current
  view; optional Completed rows are not counted as open tasks.
- Selection restoration after source edits follows
  `spec/60-content-formatting.md` §4.6.

### 4.12 Backlinks Section Interaction Model (Read-Only + Targeted Actions)
- Rendered backlinks are a virtual section of `SinglePage`/`JournalStream` and are
  selectable but not directly editable in place.
- A source block owned by the current SinglePage may appear once in main content
  and again as a self-backlink. The two occurrences share a `BlockId` but have
  distinct `MainContent` and `Backlinks` contexts.
- Crossing from main content into backlinks while in Edit mode switches to Select mode.
- While selection is in backlinks, direct text/structure edit commands are blocked.
- Leaving backlinks back to main content does not auto-enter Edit; mode remains Select.
- Allowed commands while selection is in backlinks:
  - `CycleTaskStatus` on selected source block
  - `OpenFirstLink` from selected backlink row (resolves first link in selected block)
  - `OpenActionableTarget` -> open the selected backlink source block through
    the ordinary active-pane navigation path
  - `OpenLinkAtIndex(index)` on selected backlink row
  - `Enter` -> open the selected backlink source block using normal view-target switching mode rules
- `Enter` in backlinks is unconditional source-jump behavior (never in-place edit or link-follow); it does not force Edit mode.
- Opening a SinglePage self-backlink as a source targets its `MainContent`
  occurrence. The main-content occurrence itself is ordinary selected content and
  is not implicitly actionable.

### 4.13 Alert Box Dismiss (Global)
- **Command:** `DismissAlerts`
- **Default keybinding:** `Ctrl+K a`
- **Command scope:** Global. The built-in prefix binding is available in ordinary
  Edit, Select, and Visual surfaces, but not while a focused dialog, palette, or
  Table Editor owns input.
- **Behavior:**
  - If an Alert Box warning/error is active: clear/dismiss it.
  - If no alert is active: no-op success.
  - Does **not** affect the Link-Target Box.
  - Startup warnings from keymap loading/rejection reuse this same Alert Box
    and remain visible until dismissed or replaced by a later status alert.
  - Startup warnings from theme loading/rejection reuse this same Alert Box
    and remain visible until dismissed or replaced by a later status alert.
  - Runtime warnings from theme-file switching/reload reuse this same Alert Box
    and may also be mirrored as short flash messages.
  - An alert about a save, a conflict (`spec/96-file-reload.md` §4.3) or recovery
    is never lost behind another one: if another alert replaces it before a frame
    has shown it, both are shown together. If the box has no room for all alerts,
    dismissing it removes the shown ones, and the others appear.

### 4.14 View Search
- **Scope:** Available in `SinglePage`, `BlockExcerpt`, and `JournalStream`.
- **Unavailable views:** In `TasksOverview` and browse-only virtual targets,
  search commands are no-op success and MUST NOT change view state.
- **Open command:** `OpenPageSearch`
- **Default keybinding:** `Ctrl+F`
- **Navigation commands:**
  - `FindNextMatch`
  - `FindPreviousMatch`
- **Default keybindings:**
  - `F3` -> `FindNextMatch`
  - `Shift+F3` -> `FindPreviousMatch`

**Open behavior:**
- `OpenPageSearch` opens a compact search field in the top-right corner of the
  main content viewport.
- The search field is not modal in layout, but it owns text-input focus while
  open.
- Opening or refocusing View Search cancels any pending key sequence. Pending
  state is not restored when search closes, no new global sequence starts while
  search owns input, and Which-Key is suppressed.
- Printable characters, `Backspace`, and other text-editing input update the
  search query instead of editing the document.
- The search field shows a visible input cursor.
- `Esc` closes the search field and clears the active view-search session.
- Opening view search while it is already open keeps it open and preserves the
  current query.

**Initial query seeding:**
- If a character-wise selection exists when view search is opened, the selected
  text is copied into the initial search query.
- Initial seeding is truncated at the first hard line break (`\n`); only the
  first logical line is used.
- If no character-wise selection exists, the initial query is empty.

**Search semantics:**
- Matching is plain substring matching.
- Matching is case-insensitive.
- `SinglePage`: search covers all content currently rendered as part of the open
  page: page-owned blocks, property blocks, and rendered backlink blocks.
- `BlockExcerpt`: search covers the excerpt root block and descendants only;
  backlinks are excluded because they are suppressed in excerpt view.
- `JournalStream`: search covers all real journal-page content blocks currently
  present in the in-memory `Document`, not only dates in the current
  `loaded_range`.
- `JournalStream` search excludes date headers, virtual backlinks sections,
  normal non-journal pages, and page-property browse metadata. The goal is to
  search the user's journal entries, not every block that may be virtually
  repeated inside a journal day.
- If the query is empty:
  - no matches are active
  - no search highlights are rendered
  - `FindNextMatch` / `FindPreviousMatch` are no-op success

**Match activation and navigation:**
- All matches in the active view-search scope are tracked as part of the active
  search session.
- One match is designated as the active match.
- On query change, the active match is recomputed immediately and the viewport
  jumps to it.
- Preferred anchor for the first active match is the current cursor position.
- If a precise cursor anchor does not exist in the current mode, the current
  active block is used as the anchor.
- `FindNextMatch` advances to the next match after the active one, wrapping to
  the first match.
- `FindPreviousMatch` moves to the previous match before the active one,
  wrapping to the last match.
- In `JournalStream`, match order follows stream order: newest journal date to
  oldest journal date, and document order within each day.

**Focus and reveal behavior:**
- When the active match changes, any collapsed ancestors of the matched block
  are automatically expanded so the match becomes visible.
- If a `SinglePage` match belongs to a rendered backlink block, navigation
  remains inside the current `SinglePage` view and targets that rendered
  backlink instance instead of opening or switching to the backlink source page.
- If a `JournalStream` match belongs to a date outside the current
  `loaded_range`, Sinota extends the stream range to include the matched date
  before focusing the matched block. It MUST NOT materialize every journal date
  between Today and the match as a rendered page if those days do not have
  journal files.
- In Edit mode:
  - focus remains in the matched block
  - the document cursor moves to the start of the active match
- In Select mode:
  - the matched block becomes the selected block
- Viewport scroll position is adjusted so the active match is visible.

**Non-goals:**
- No regex support
- No case-sensitive toggle
- No page search in `TasksOverview` or browse-only virtual targets
- No simultaneous document editing while the search field has input focus
- No requirement for mouse-driven focus switching between document and search field
- No persistent on-disk search index

---

## 5. Indentation (Outliner Semantics)

Tab (Edit or Select mode):
- Indent the selected/focused block **and its entire subtree as a unit** (children remain children of the block).
- In Edit mode, cursor remains in block; in Select mode, selection remains on the same block.

Shift+Tab (Edit or Select mode):
- Outdent the block (and its subtree) one level if possible.
- Outdent is line-stable:
  - The outdented block stays in the same visual row position (moves to parent's sibling level).
  - Any following siblings that were below the outdented block in the previous parent
    become children of the outdented block (preserving order).
- Cursor/selection stay on the same block.

---

## 6. Selection & Highlighting

- Selection is single-block but renders the entire **subtree** highlighted.
- Highlight rule: apply a subtle background tint (configurable; default: shaded version of terminal background) to all visual rows belonging to the selected block and its descendants. Must not change layout or wrapping.
- Works identically in Journal Stream; date headers are not selectable and are skipped by selection movement.
- Multi-line wraps: highlight all visual lines of the selected block.
- No multi-block ad-hoc selection beyond subtree highlighting.

---

## 7. Rendering & Performance Constraints

### 7.1 Performance Budgets
- Keystroke to visible update:
  - Target < 16 ms
  - Hard limit < 50 ms
- Full re-render of all blocks is forbidden

### 7.2 Render Strategy (mode-aware)
- Active block (edit or selected) renders in raw mode; others use display mapping.
- Only affected block and viewport neighborhood may be reflowed.
- Visual-line mapping cached per (block_id, viewport_width, render_mode).
- Cache invalidated on:
  - Text mutation
  - Viewport width change
  - Render mode change when active block changes (Edit ↔ Select ↔ None-selected)

---

## 8. Unicode & Terminal Constraints

- Grapheme-aware cursor movement required
- Wide characters supported
- Combining characters: best effort
- IME support is out of scope

---

## 9. Acceptance Tests (updated/added)

- A1 – Visual Down in Block (unchanged)
- A2 – Down at Block End (unchanged)
- A3 – Enter Splits Block (unchanged)
- A4 – Backspace Merges Blocks (unchanged)
- A5 – Preferred Column Preserved (unchanged)
- A6 – Delete in block middle (unchanged)
- A7 – Delete at block end merges (unchanged)
- A8 – Ctrl+Backspace word delete (unchanged)
- A9 – Ctrl+Delete word delete (unchanged)
- A10 – Ctrl+Left word-wise navigation (unchanged)
- A11 – Ctrl+Right word-wise navigation (unchanged)
- A12 – Home/End within soft wrap (unchanged)
- A13 – Ctrl+Home / Ctrl+End document (unchanged)
- A14 – CycleTaskStatus in Edit mode
  - Given block text `TODO Write docs` in Edit mode, When `Ctrl+T`, Then block text becomes `DOING Write docs` and cursor stays in the same block.
- A15 – CycleTaskStatus removes DONE marker
  - Given block text `DONE Write docs`, When `Ctrl+T`, Then block text becomes `Write docs` (no leading status marker).
- A16 – CycleTaskStatus on plain block inserts TODO
  - Given block text `Write docs`, When `Ctrl+T`, Then block text becomes `TODO Write docs`.
- A16a – CycleTaskStatus is offered on plain blocks and completes the cycle
  - Given a plain block, Then the Command List offers Cycle Task Status. Given
    block text `DONE Write docs`, When `Ctrl+T` twice, Then block text becomes
    `TODO Write docs` without an unavailability message.
- A17 – CycleTaskStatus in Select mode preserves selection
  - Given Select mode with block `DOING Review PR`, When `Ctrl+T`, Then text becomes `DONE Review PR`, mode remains Select, and the same block stays selected.
- A18 – TasksOverview opens in Select mode
  - Given any current view, When `Ctrl+K t`, Then view target becomes `TasksOverview` and mode is Select.
- A19 – TasksOverview Enter opens source task in Edit mode
  - Given a selected task row in `TasksOverview`, When `Enter`, Then the app opens the source page, focuses the source block, and enters Edit mode.
- A20 – TasksOverview blocks direct editing
  - Given `TasksOverview` Select mode, When typing printable keys or invoking text-edit commands, Then no text mutation is performed.
- A21 – TasksOverview CycleTaskStatus mutates source
  - Given a selected `TODO` task row in `TasksOverview`, When `Ctrl+T`, Then the source block status becomes `DOING`.
- A22 – Heading-end Enter auto-indent (config on)
  - Given `editor.auto_indent_after_heading_enter = true` and cursor at end of
    heading block `# Heading`, When `Enter`, Then the new block is indented by
    +1 relative to the heading block.
- A23 – Task status auto-collapse on DOING -> DONE (config on)
  - Given `editor.task_status_auto_fold = true`, block text `DOING X`, and the
    block has children, When `Ctrl+T`, Then text becomes `DONE X` and block is
    collapsed.
- A24 – Task status auto-expand on DONE -> no status (config on)
  - Given `editor.task_status_auto_fold = true`, block text `DONE X`, and the
    block has children and is collapsed, When `Ctrl+T`, Then text becomes `X`
    and block is expanded.
- A25 – Non-shift character-selection navigation clears selection
  - Given an active character selection in Edit mode, When an arrow key is pressed without Shift, Then the selection is cleared and that key performs its normal cursor movement from the current cursor position (including across a visual line or block boundary where applicable).
- A26 – Non-shift Home/End clears selection before line movement
  - Given an active character selection in Edit mode, When `Home` or `End` is pressed without Shift, Then the selection is cleared and the cursor moves to line start or line end.
- S1 – Select mode startup
  - Given app start, When no selection exists, Then mode=Select, selection=None, no cursor visible.
- S2 – ArrowDown selects first block
  - Given selection=None, When ArrowDown, Then first block becomes selected.
- S3 – ArrowUp selects last block
  - Given selection=None, When ArrowUp, Then last block becomes selected.
- S4 – Enter from Select → Edit
  - Given a selected block with text "abc", When Enter, Then mode=Edit on that block, cursor at end (offset=3).
- S5 – Esc from Edit → Select
  - Given Edit mode on block B, When Esc, Then mode=Select, selected=B, no cursor.
- S6 – Esc clears selection
  - Given Select mode with block B selected, When Esc, Then selection=None, mode=Select.
- S7 – Indent in Select mode
  - Given block B with children, selected=B, When Tab, Then B (with subtree) is indented; selection stays on B.
- S8 – Delete selected subtree
  - Given block B with child C selected, When Delete, Then B and C removed; selection moves to next block if any; Undo restores subtree and selection on B.
- S9 – Selection skips headers
  - Given Journal Stream with date headers and blocks, When ArrowDown repeatedly, Then selection visits blocks only, skipping headers.
- S10 – Select-mode move keeps selection and order
  - Given Select mode with root blocks `A B C`, selected=`B`, When `Alt+Down`, Then order becomes `A C B` and `B` remains selected.
- S11 – Multi-block move preserves group
  - Given Select mode with root blocks `A B C D`, selected range=`B..C`, When `Alt+Down`, Then order becomes `A D B C` and the same multi-block selection remains active.
- S12 – Journal Stream move is day-scoped
  - Given Journal Stream with day `D1` block `A` and next day `D2` block `B`, When `A` is selected and `Alt+Down`, Then no cross-day move occurs and the order remains unchanged.
- S13 – Single child move can enter next parent sibling
  - Given blocks `1 -> 1.2`, `2`, `3`, with selected=`1.2`, When `Alt+Down`, Then `1.2` becomes the first child of `2` and remains selected.

---

## 10. Mouse Interaction

### 10.1 Mouse Event Handling

Mouse events are captured via crossterm and processed in the event loop.

**Supported Events:**
- **Left Click**: Position cursor or select block
- **Scroll Wheel**: Scroll viewport up/down (3 lines per scroll event)

**Unsupported Events (ignored):**
- Right click, middle click, drag events
- Mouse events outside the viewport area (status bar, headers)
- Modifier keys (Ctrl, Shift, Alt) are ignored for click events

### 10.2 Scroll Wheel Behavior

**Goal:** Scroll viewport content up/down without moving cursor.

**Behavior:**
- **Scroll Up** (wheel up): Scroll viewport 3 lines upward (show older content)
- **Scroll Down** (wheel down): Scroll viewport 3 lines downward (show newer content)
- Cursor position remains unchanged (may scroll out of view)
- Next cursor movement/selection command (for example arrow-key navigation) or
  plain `Enter` command will scroll cursor back into view (via
  `scroll_to_cursor()`)
- Works in both SinglePage and JournalStream view modes
- Scroll offset is clamped to valid range (0 to max_offset)

**Implementation:**
- Direct viewport manipulation (no Command dispatch needed)
- Similar to Resize event handling (viewport-level operation)
- Uses `scroll_by(delta)` method on viewport widgets

### 10.3 Click-to-Position Behavior

**Goal:** Click on text to position cursor or selection at the nearest character.

**Algorithm:**
1. **Screen Coordinate Capture:** `(column, row)` from mouse event
2. **Viewport Boundary Check:** Ignore clicks outside content area
3. **Screen → VisualRow Mapping:** Determine which visual row was clicked
4. **VisualRow → Document Mapping:** Determine `(block_id, char_offset)`
5. **Nearest Character Rule:** Round to nearest character **to the left** in the same visual line
6. **Mode-Specific Behavior:**
   - **Edit Mode:** Move cursor to clicked position
   - **Select Mode:** Select the clicked block
   - **Journal Stream:** Same as SinglePage (works across all days)

**Edge Cases:**
- **Empty Block:** Position cursor at offset 0
- **Empty Page:** Position cursor at offset 0 of first block
- **Result of a query block:** Position cursor at the start of the raw query text, as a
  place in the result has no counterpart there. In Select mode, select the query block
- **Click on Header (Page/Date):** Jump to first character of first block on that page/day
- **Click Right of Text:** Position cursor at end of visual line
- **Block References:** A non-focused block shows the text of a referenced block
  instead of `((block-id))` (`spec/60-content-formatting.md` §4.4.1). The cursor
  is always placed in the stored text:
  - A click on the displayed text of a reference, including its visible markers
    and `[Block not found]`, positions the cursor directly before its `((`.
  - A click before or behind a reference positions the cursor on the clicked
    character of the stored text.
  - A click right of text positions the cursor directly behind the `))` if the
    visual line ends with the end of the reference, and directly before the `((`
    if the reference continues on the next visual line.
  - In a displayed table, padding right of a cell's text and the `…` of a clipped
    cell stand for the end of the cell, also when the cell ends with a reference.

**Coordinate Mapping Details:**

```
Screen Position (column, row)
  ↓
Visual Row Index (accounting for scroll_offset)
  ↓
Visual Row (VisualRow, PageVisualRow, or StreamVisualRow)
  ↓
Block ID + Visual Line Index within block
  ↓
Character Offset (accounting for wrapping, indent, bullet, code block decorations)
```

**Challenges:**
- **Wrapping:** Visual column must account for soft-wrap boundaries
- **Indent + Bullet:** Visual column includes indent width + bullet prefix width
- **Code Blocks:** Visual column includes line numbers, borders, language labels
- **Grapheme Clusters:** Click position must snap to grapheme boundaries

### 10.4 Implementation Strategy

**Widget refactoring**
- Extract common rendering logic from `ViewportWidget`, `PageViewportWidget`, `StreamViewportWidget`
- Create shared helper functions for scroll, border, content, cursor rendering
- **Goal:** Reduce duplication, prepare for coordinate mapping

**Mouse infrastructure**
- Extend `TerminalEvent` enum to include `Mouse` variant with coordinates
- Implement screen → visual row mapping
- Implement visual row → document position mapping
- Create `ClickHandler` infrastructure for command dispatch

**Click-to-position**
- Implement click-to-position in Edit mode (SinglePage)
- Implement click-to-select in Select mode
- Implement click-to-position in Journal Stream

**Scroll wheel support**
- Add `scroll_by(delta)` method to viewport widgets
- Handle `MouseEventKind::ScrollUp/ScrollDown` in event loop
- Scroll viewport by 3 lines per event

### 10.5 Acceptance Criteria

**AC-M1: Click-to-Position in Edit Mode**
- Given: SinglePage in Edit mode, cursor at block A
- When: Click on block B at position X
- Then: Cursor moves to block B at nearest character to the left of X

**AC-M2: Click-to-Select in Select Mode**
- Given: SinglePage in Select mode, block A selected
- When: Click on block B
- Then: Block B is selected, block A is deselected

**AC-M3: Click on Empty Block**
- Given: Empty block B
- When: Click on block B
- Then: Cursor positioned at offset 0 in block B

**AC-M4: Click on Page Header**
- Given: SinglePage with page header visible
- When: Click on page header
- Then: Cursor jumps to first character of first block

**AC-M5: Click in Journal Stream**
- Given: Journal Stream showing multiple days
- When: Click on block in day D
- Then: Cursor positioned in clicked block (same as SinglePage)

**AC-M6: Click Outside Viewport**
- Given: Status bar visible
- When: Click on status bar
- Then: Click ignored (no cursor movement)

---

## 11. Selection Modes

### 11.1 Character-Wise Selection (Edit Mode)

**Purpose:** Enable precise text selection within a single block, similar to traditional text editors.

**Anchor-Based Model:**
- Selection is defined by an **anchor** (starting position) and the **cursor** (ending position).
- The anchor is set when the first Shift+Arrow key is pressed.
- Subsequent Shift+Arrow movements extend or shrink the selection by moving the cursor.
- Selection direction can be forward (cursor after anchor) or backward (cursor before anchor).

**Keyboard Behavior:**
- `Shift+←/→`: Extend/shrink selection by one grapheme (horizontally).
- `Shift+↑/↓`: Extend/shrink selection by visual line (vertically, using `preferred_visual_x`).
- `Shift+Ctrl+←/→`: Extend/shrink selection by one word (uses §3.1.1 word boundary rules).

**Block Boundaries:**
- **Horizontal (`Shift+←/→`, `Shift+Ctrl+←/→`)**: Selection stops at block boundaries (cannot select across blocks).
  - At block start: `Shift+←` and `Shift+Ctrl+←` are no-ops.
  - At block end: `Shift+→` and `Shift+Ctrl+→` are no-ops.
  - Unlike `Ctrl+←/→` (§3.1.1), the word variants never move to another block.
    With only whitespace between the cursor and the block start or end, they
    extend to that boundary.
- **Vertical (`Shift+↑/↓`)**: Crossing block boundary triggers **mode transition to Select mode**:
  - Both blocks (start block and target block) become selected.
  - Cursor position is preserved in the target block.
  - Anchor block is remembered as the start of multi-block selection.

**Operations:**
- **Delete (`Delete`, `Backspace`, `Ctrl+Delete`, `Ctrl+Backspace` or `Alt+Backspace`)**: Delete selected characters; cursor moves to selection start. The word variants delete no further word.
- **Enter**: Delete selected characters, then split the block at the selection
  start (§4.1). If that position is still inside a table row after the deletion,
  insert a line break instead. Both are one undo step.
  - The rules for an empty block (outdent, leaving the property area) apply only
    if the block was already empty; a block emptied by the deletion is split.
  - In a block that is blank apart from a trailing numbering line, Enter deletes
    nothing and acts at the cursor.
  - Where Enter at the selection start does nothing (block excerpt root), text
    and selection stay unchanged.
- With anchor and cursor at the same position nothing is selected: Enter,
  `Ctrl+Delete` and `Ctrl+Backspace` act as without a selection and clear it
  when they change text or move the cursor.
- **Replace (typing)**: Replace selected text with typed character; cursor moves to insertion point.
  - **Exception:** Auto-pairing characters (`(`, `[`, `{`, `"`, `'`, `` ` ``) wrap the selection instead (see §4.7).
- **Cut/Copy**: See `spec/70-clipboard-integration.md`.
- **Copy code**: The explicit `Ctrl+K k` command copies the code occurrence
  under the cursor (inline or fenced); outside code it uses the current block's
  candidate set. Ordinary Copy with no character selection leaves the
  clipboard unchanged. See `spec/70-clipboard-integration.md` §5–§6.

**Visual Rendering:**
- Selected characters are highlighted with the same background color as block selection (`Rgb(40,40,40)` by default).
- Only the selected character range is highlighted (not the entire block).
- This highlight applies inside multi-line fenced code blocks as well.
- When selected characters also have code-block syntax/background styling, the selection background takes visual precedence so the marked range remains clearly visible.

**Selection Clearing:**
- `Esc` with active selection: Clear selection, remain in Edit mode.
- `Esc` without selection: Switch to Select mode (existing behavior).
- **Arrow keys without Shift** (←/→/↑/↓): Clear selection, then move cursor normally.
  - This provides a natural way to exit selection mode while continuing to edit.
  - Move from the current cursor position, not from the selection anchor or an edge
    of the selected range: `←`/`→` move one grapheme, and `↑`/`↓` move one
    visual line or across a block boundary according to normal Edit-mode
    navigation. Clearing the selection does not consume the arrow key.
- `Home` / `End` without Shift: Clear selection, then use the normal Edit-mode line start/end movement.
- `Ctrl+←` / `Ctrl+→` without Shift: Clear selection, then move by word from the current cursor position (§3.1.1).
- `Ctrl+Home` / `Ctrl+End` without Shift: Clear selection, then use the normal Edit-mode document start/end movement.
- A selection never outlives a move of the cursor to another block.
- A page rename that rewrites a link in the block (`spec/50-command-model.md`
  §3.11) and a confirmed table edit in the block clear the selection.

**State:**
```rust
CharSelection {
  anchor_offset: usize,  // byte offset in current block
  cursor_offset: usize,  // byte offset in current block (may be < or > anchor)
}
```

---

### 11.2 Multi-Block Selection (Select Mode)

**Purpose:** Enable selection of multiple consecutive selectable blocks within the current sibling container, regardless of depth.

**Anchor-Based Model:**
- An **anchor block** is remembered when multi-block selection starts.
- Selection extends/shrinks around the anchor block.
- The multi-block range is evaluated over selectable siblings in the anchor block’s current sibling container:
  - for root blocks, the container is the page/day root block list
  - for nested blocks, the container is the parent block’s `children` list
- Only the selectable blocks in that container participate in the range.
- The range never grows onto a block that the current view does not show, for example
  the siblings of a block excerpt's root or of a block listed in the backlinks.
- Children of selected blocks are **implicitly selected** (subtree rule).

**Keyboard Behavior:**
- `Shift+↑`: Extend selection to the previous selectable sibling in the current container, or shrink from the opposite end when the selection already extends downward.
- `Shift+↓`: Extend selection to the next selectable sibling in the current container, or shrink from the opposite end when the selection already extends upward.
- Selection can grow in both directions from the anchor, but never by stepping into descendants as separate selection entries.

**Example:**
```
- Parent
  - Block A
    - Child A1 (implicitly selected)
  - Block B (anchor, selected)
    - Child B1 (implicitly selected)
  - Block C (selected after Shift+↓)
    - Child C1 (implicitly selected)
  - Block D
```

- `Shift+↓` → Block C added to selection.
- `Shift+↑` → Block C removed (selection shrinks).
- `Shift+↑` again → Block B remains selected only.
- `Shift+↑` again → Block A added (selection grows upward within the same sibling container).

**Operations:**
- **Delete (`Delete`)**: Delete all selected blocks (including children).
  - If this removes the last remaining root block of a normal page or journal-day
    page, one new empty root block is created immediately so the page remains editable.
- **Indent (`Tab`)**: Indent all selected blocks (including children).
  - Children maintain relative indent structure.
  - If any block cannot be indented (structural constraint), **no blocks are indented**.
- **Outdent (`Shift+Tab`)**: Outdent all selected blocks (including children).
  - Children maintain relative indent structure.
  - If any block is at level 0 or cannot be outdented, **no blocks are outdented**.
- **Move (`Alt+↑/↓`)**: Move all selected blocks together.
  - The operation uses the same container-local rules as §3.2.4.
  - If selected structural roots do not share one contiguous sibling container,
    the move is a no-op success.
- **Open Link (`Ctrl+K 1 ... Ctrl+K 0`)**: Open numbered link in selected block.
  - `Ctrl+K 1` opens first link, `Ctrl+K 2` second, ..., `Ctrl+K 9` ninth,
    `Ctrl+K 0` tenth. `Alt+1 ... Alt+0` are permanent aliases.
  - If selected block has fewer links than requested slot: no-op success.
- **Copy Code (`Ctrl+K k`)**: Available only with one selected real block;
  copy code from that block alone, choosing between multiple occurrences
  separately from link slots. See `spec/70-clipboard-integration.md` §5.2.
- **Cut/Copy**: See `spec/70-clipboard-integration.md`.

**Return to Edit Mode:**
- `Return`: Switch to Edit mode, cursor positioned in anchor block at original position (if remembered) or at block end.

**Visual Rendering:**
- All selected blocks (including children) are highlighted with the same background color as single-block selection.

**State:**
```rust
MultiBlockSelection {
  anchor_block_id: BlockId,
  selected_block_ids: Vec<BlockId>,  // includes anchor and all blocks in range
}
```

---

### 11.3 Mode Transitions with Selection

**Edit Mode → Select Mode (via Shift+↑/↓ crossing block boundary):**
1. Character-wise selection is active in Edit mode.
2. User presses `Shift+↑` or `Shift+↓` and cursor would move to a different block.
3. Mode switches to Select mode.
4. Both blocks (start and target) are selected.
5. Anchor block is set to the original block.
6. Cursor position in target block is preserved (for potential return to Edit mode).

**Select Mode → Edit Mode (via Return):**
1. Multi-block selection is active in Select mode.
2. User presses `Return`.
3. Mode switches to Edit mode.
4. Cursor is placed in anchor block at remembered position (or block end if not remembered).
5. Multi-block selection is cleared.

---

### 11.4 Shared Overlay And Dialog Conventions

Sinota distinguishes three overlay families:
- **Palette overlays:** command- or target-pickers such as Command List and Quick Open
- **Workflow dialogs:** multi-control dialogs that collect input and validate it before confirmation
- **Confirm dialogs:** small confirmation-focused dialogs with minimal interaction surface

These shared rules apply across all overlay families unless a more specific
spec section explicitly narrows them.

**Navigation model**
- Workflow dialogs with more than one interactive control use `Up` / `Down` as
  the primary focus traversal keys.
- Focus traversal is linear from top to bottom across all focusable controls in
  the dialog.
- `Tab` and `Shift+Tab` do not have a generic "next/previous field" meaning in
  workflow dialogs.
- `Tab` may be assigned only to control-local semantics such as path
  completion; if a focused control has no meaningful `Tab` action, `Tab` is a
  no-op.
- Palette overlays remain list-centric: typing updates the active query/filter,
  and list navigation uses list-navigation keys rather than workflow-style
  field traversal.

**Shared single-line text input**
- Single-line text-entry surfaces in overlays and dialogs MUST reuse a shared
  text-input component/state model rather than reimplementing ad hoc per
  dialog.
- This shared component applies to all single-line overlay inputs, including
  but not limited to:
  - Quick Open query input
  - Command List filter input
  - Workspace-switcher path input
  - Rename-page input
  - Move-to-workspace target-path input
  - Single-Page Search field
  - Table-editor cell input while Cell-Edit mode is active
- The shared component exposes at least:
  - the current text value
  - a movable cursor position within that text
  - insert-at-cursor behavior
  - backward delete (`Backspace`)
  - forward delete (`Delete`)
  - cursor movement via `Left` / `Right`
  - jump-to-start / jump-to-end via `Home` / `End`
- Text insertion always happens at the current cursor position, not implicitly
  at the end of the field.
- Cursor movement, `Backspace`, and `Delete` step by grapheme cluster, as in
  page editing (§4.3). The cursor never rests inside a grapheme cluster, and
  the rendered cursor cell and horizontal scrolling of the field use the
  cluster's terminal display width.
- Dialog-specific behavior may extend the shared component, for example path
  completion on `Tab`, but must not replace the shared editing semantics.
- Full text selection is not required for v1 of this component; consistent
  cursor movement and insertion semantics are required.
- Overlay text-entry cursors MUST use a steady, style-rendered block cursor at
  the logical insertion point, matching the non-blinking page-edit cursor model
  instead of relying on the terminal's blinking cursor.
- Ordinary text entry in overlays MUST use Sinota's effective global standard
  text color (`visual.text_color`, with terminal-default fallback) rather than
  an overlay-specific ordinary-text color field.
- Overlay text-entry cursors MUST derive their emphasis color from that same
  effective global standard text color rather than from any separate
  cursor-specific or overlay-text-specific theme field.
- When the cursor covers an existing character cell, the rendered glyph MUST
  remain readable via a contrasting foreground color.

**Status bar vs. dialog help**
- The global status bar is the canonical place for keyboard-action hints.
- Status-bar hints list only currently available actions and their keys; they
  do not contain explanatory prose.
- Dialog-local help boxes are optional and are used only for meaning,
  consequence, warning, or process explanation.
- Dialog-local help text must not duplicate shortcut instructions that are
  already represented in the global status bar.

**Escape semantics**
- `Esc` means "go back one overlay level".
- In a normal dialog state, `Esc` closes the current dialog.
- In a nested confirmation state rendered within an existing dialog, `Esc`
  leaves only that nested confirmation state and returns to the previous dialog
  state with preserved input where applicable.
- Startup-only dialogs may define `Esc` as application quit when there is no
  earlier interactive UI state to return to.

## 12. Command List Dialog (Command Palette)

**Purpose:** Provide a quick, executable list of commands currently available
in the active context. The dialog is command-centric, primarily derived from
the active keymap, but MAY also include executable commands that intentionally
have no default key binding.

The Command List is a **palette overlay** and follows the shared palette rules
from §11.4.

### 12.1 Activation
- **Open:** `F1` (primary default binding) or `?` (permanent Select-mode alias;
  app action `OpenCommandList`)
- **Close:** `Esc` or `?` (toggle)
  - If a non-empty filter query is active, the first `Esc` clears the filter
    and keeps the dialog open.
  - `Esc` closes the dialog only when no active filter query remains.

### 12.2 Content
- The dialog MUST always render exactly four sections, in this order:
  - `Global`
  - `Selektionsmodus`
  - `Editiermodus`
  - `Visualmodus`
- Section titles MUST be localized via i18n.
- A section header is non-selectable.
- Command rows are selectable and scrollable.
- Rows are grouped by effective command availability:
  - `Global`: commands whose availability is not restricted to one of the
    ordinary Edit, Select, or Visual modes.
  - A non-global command appears in the section for the currently active mode
    when it is executable there. A command available in more than one but not
    all modes still appears at most once in the currently applicable section.
  - Visual-only commands appear only in `Visualmodus`.
- The dialog is **command-centric**, not binding-centric:
  - each visible command appears at most once
  - all active keys of the same command are rendered in the same row
  - the same command MUST NOT appear multiple times just because it has several
    configured keys
- Commands MAY appear with no active key binding in the effective context when
  Sinota intentionally exposes them through the dialog as rarely used commands.
- Such rows MUST render an empty `Keys` column and remain selectable.
- Commands that are state-dependent (e.g., link actions) are shown only when
  they are available in the current state.
- The dialog lists only commands that are executable in the current runtime
  context. Commands unavailable in the current mode/view/state MUST NOT be
  shown as rows.
- Printable-character text insertion is not listed.

### 12.3 Interaction
- Opening the dialog resets:
  - filter query to empty
  - selection to the first selectable command row, if any
- The list has a row selection/highlight state for command rows.
- Section headers and spacer rows are non-selectable.
- `↑` / `↓` move selection to the previous/next selectable command row.
- `PageUp` / `PageDown` scroll the visible list while keeping selection on a
  visible selectable row when possible.
- While the dialog is open:
  - printable characters append to the filter query immediately
  - `/` is treated like any other printable filter character
  - `Backspace` removes the previous filter character
  - `Delete` removes the character after the input cursor
  - `Left` / `Right` move the filter-input cursor
  - `Home` / `End` move the filter-input cursor to start/end
  - `Ctrl+Home` / `Ctrl+End` jump to the top/bottom of the command list while
    keeping selection on a visible selectable row when possible
  - `Esc` clears the filter query and leaves the dialog open when the query is
    non-empty
  - `↑` / `↓` continue to navigate the filtered command rows
  - `Enter` executes the selected command row
- Filtering is live:
  - visible command rows update immediately as the query changes
  - filtering is applied within the existing section structure
  - all four section headers remain visible in their fixed order even when a
    section has zero matching command rows
  - if the current selection disappears after filtering, selection moves to the
    first remaining selectable row
  - if no command matches, the dialog shows a dedicated localized "no matching
    command" hint and has no selectable row
- `Enter` on a selected command row:
  - closes the dialog
  - dispatches the same resolved command/app action that the row represents in
    the current context
- `Enter` when no selectable row exists is a no-op.
- Scrolling:
  - `↑` / `↓`: Scroll by one line
  - `PageUp` / `PageDown`: Scroll by one page
  - `Ctrl+Home` / `Ctrl+End`: Jump to top/bottom of the list

### 12.4 Rendering
- Rendered as a centered overlay dialog.
- The dialog frame uses the shared `visual.overlays` border style and border
  color configuration.
- The dialog shows a filter input line above the command list content.
- The filter input line uses a localized label and displays the current query.
- Section headers use a dedicated visual style.
- A single blank separator row is shown before each section header except the
  first (`Global`) header.
- Command entries use: `Keys  Label`
- The currently selected command row uses a dedicated highlight style.
- Multiple active keys of a command are rendered comma-separated in the `Keys`
  column in configured order.
- When a non-empty filter yields no matching command rows, all four section
  headers remain visible in their fixed order and a localized no-results hint
  is shown beneath the section structure; there is no selectable command row.
- The dialog shows a vertical scrollbar when content exceeds visible height.
- The scrollbar shows arrow caps (`↑` / `↓`) and a proportional thumb:
  - Thumb size reflects the ratio of visible rows to total rows.
  - At top/bottom scroll bounds, the thumb reaches the corresponding track end.
- The dialog size adapts to terminal dimensions when opened, showing as many
  entries as fit; remaining entries are accessible by scrolling.
- While the dialog stays open, live filtering MUST NOT resize the dialog frame.
  Filtering only changes the visible list content inside the existing dialog
  bounds.

### 12.5 Status Bar Hint Scope & Ordering
- The status bar MUST show only hints relevant to the current mode.
- Hints are derived from effective commands and sorted by mode-specific
  priority.
- The status bar is **command-centric**:
  - each visible command appears at most once
  - a command with multiple active keys is shown as a single hint entry
  - the help command MUST NOT appear multiple times when more than one key is
    configured for it
- Priority values are defined per mode (Edit vs Select), so the same command
  may appear at different positions depending on mode.
- Per command, the status bar SHOULD show the first configured key and MAY show
  a second alternative key when width permits.
- Status-bar key hints SHOULD use compact modifier abbreviations to conserve
  horizontal space; in particular, `Ctrl/Strg` is shown as `C`, `Alt` as `A`,
  and `Shift/Umschalt` as `S`.
- Printable shortcut hints MUST remain character-oriented in every UI surface:
  - status bar: compact modifier labels, literal printable characters
  - help dialog / command list: long modifier labels, literal printable characters
  - examples: `C+Z`, `?`, `C+T` in the status bar; `Ctrl+Z`, `?`, `Ctrl+T` in the help dialog
- Commands without active keys in the effective context are not shown.
- If no explicit keymap-help hint is present, a fallback `Commands: F1` hint is
  shown.
- If an Alert Box warning/error is active, the effective `DismissAlerts`
  binding MUST be promoted to the highest-priority visible hint so the close
  shortcut remains discoverable while the alert is open.

### 12.6 Pending Sequences
- A non-complete effective key sequence enters pending state. Pending state has
  no timeout.
- The pending sequence ends when a valid sequence completes, an invalid
  continuation is entered, `Esc` is pressed, or the runtime context changes so
  the pending candidates are no longer valid.
- An invalid continuation cancels the complete pending sequence and is consumed;
  it MUST NOT be reprocessed as text input or as a separate command.
- The first `Esc` while pending cancels only the sequence. A later `Esc` follows
  the ordinary underlying context behavior.
- Pending presentation is command-centric and derived from the effective keymap
  sequence tree:
  - the status bar shows the complete pending prefix compactly
  - a non-focusable Which-Key overlay shows every immediately valid next key and
    its localized command or namespace label
  - after another valid prefix key, both surfaces update to the deeper path
  - user overrides and disabled defaults are reflected without hard-coded
    `Ctrl+K` presentation data
- The Which-Key overlay does not accept selection, navigation, mouse input, or
  text input. It disappears with pending state.
- If terminal geometry cannot display every candidate, the overlay shows as many
  as fit plus a visible overflow indicator. After cancelling the sequence, F1
  remains the complete command-discovery path.

---

## 13. Extensibility Hooks

- Input mapped to Commands, not direct mutations
- Keymaps configurable
- Mouse events follow same command dispatch pattern as keyboard events

---

## 14. Page Lifecycle Dialogs

### 14.1 Rename Page Dialog
- The rename dialog is a compact single-input dialog.
- Opens with current page display name prefilled.
- Applies to normal pages only.
- The dialog frame and field frame use the shared `visual.overlays` border
  style and border color configuration.
- The input field uses the shared single-line text-input component from §11.4.
- The user may move the input cursor via `Left` / `Right` and `Home` / `End`,
  insert text at the cursor position, and use `Backspace` / `Delete` with
  ordinary single-line input semantics.
- For journal pages, rename action is disabled or no-op with localized hint.
- Validation runs on each input change:
  - New name must pass page-name character rules (`spec/95-persistence.md` §7.1).
  - Canonical target key must not collide with the key of another page.
- An unchanged name cannot be confirmed. A change of case only can.
- If validation fails:
  - Confirm action is disabled.
  - Dialog remains open.
  - A localized inline error/hint is shown in the dialog.
- User can always cancel the dialog.

### 14.2 Delete Page Dialog
- The delete dialog is a compact confirmation dialog.
- Opens as explicit confirmation dialog for current page.
- Applies to normal pages and journal pages.
- The dialog frame and confirmation-message frame use the shared
  `visual.overlays` border style and border color configuration.
- Confirmation text and button labels are localized.
- User can always cancel the dialog.

### 14.3 Move Page To Workspace Dialog
- The move-to-workspace dialog is a workflow dialog and follows the shared
  workflow rules from §11.4.
- Opens with the most recently submitted target-workspace path prefilled when
  available; otherwise the target-workspace path input is empty.
- Applies to normal pages only.
- The dialog frame and field frame use the shared `visual.overlays` border
  style and border color configuration.
- The dialog asks for the target workspace path, not for a target page name.
- The target-workspace input uses the shared single-line text-input component
  from §11.4.
- The user may move the input cursor via `Left` / `Right` and `Home` / `End`,
  insert text at the cursor position, and use `Backspace` / `Delete` with
  ordinary single-line input semantics.
- The dialog shows a second row below the path input with a localized boolean
  widget that controls whether the current workspace keeps a placeholder page
  after the move.
- The placeholder-retention widget defaults to `off` only when no remembered
  prior choice exists.
- Reopening the dialog restores the most recently used placeholder-retention
  choice instead of resetting it on each open.
- If the path input opens with a remembered prefill, the first printable
  character typed by the user replaces the full prefilled value instead of
  appending to it.
- Relative input paths are resolved against the parent directory of the
  current workspace.
  - Example:
    - current workspace: `/home/user/Notizen/Privat`
    - dialog input: `Sensibel`
    - resolved target workspace: `/home/user/Notizen/Sensibel`
- Validation runs on each input change:
  - The input must resolve to a non-empty normalized target workspace path.
  - The target workspace path must not equal the current workspace path.
  - The resolved target workspace must not already contain a normal page that
    would collide with the moved page's destination file path.
  - If the resolved target workspace does not exist yet, the dialog must show a
    localized creation hint and require explicit user confirmation before the
    workspace directory layout may be created.
  - Linked pages whose destination file already exists in the resolved target
    workspace are shown in the linked-page tree as unavailable collision rows:
    they start unchecked, cannot be checked by row toggle or select-all, and
    display a localized inline collision hint.
- If validation fails:
  - Confirm action is disabled.
  - Dialog remains open.
  - A localized inline error/hint is shown in the dialog.
  - Long localized hints may wrap across multiple lines.
  - The dialog may grow downward to fit wrapped hint text, preserving the
    dialog's top edge when terminal height allows.
  - If terminal height is insufficient, hint height is capped and the linked
    page tree may shrink according to normal dialog layout constraints.
- On confirm:
  - If the target workspace already exists, Sinota ensures the target workspace
    directory layout exists as before.
  - If the target workspace does not exist, Sinota creates the directory layout
    only after the user has explicitly confirmed the creation hint in the
    dialog.
  - The current normal page is written to the target workspace's configured
    `pages/` directory.
  - The moved page keeps its current display name, canonical page key, and
    Markdown content.
  - Workspace-local Markdown image assets referenced by moved pages are also
    transferred so existing relative image references keep working in the
    target workspace.
    - Assets referenced only by moved pages are removed from the source
      workspace after successful transfer.
    - Assets still referenced by remaining source-workspace pages are copied to
      the target workspace but retained in the source workspace.
  - If the placeholder-retention widget is `off`, the current normal page is
    removed from the current workspace/document after the destination write
    succeeds.
    - After removal, Sinota first tries to restore the most recent valid
      back-history target instead of opening an arbitrary remaining page.
    - The moved-away page must not become a forward-history target through this
      fallback.
    - Moved-away pages must also be removed from the current workspace's Quick
      Open recent-target list, because they are no longer valid local targets.
    - If no valid back-history target remains, Sinota falls back to opening a
      remaining page or the default page as before.
  - If the placeholder-retention widget is `on`, the current page remains in
    the current workspace with the same display name and canonical key, but its
    local Markdown content is replaced by exactly one normal root block
    containing the configured placeholder text.
  - Placeholder text defaults to a localized message that includes the
    submitted target workspace path.
  - The target workspace is not opened automatically by this command.
- For journal pages, move-to-workspace action is disabled or no-op with a
  localized hint.
- User can always cancel the dialog.

### 14.4 Localization Requirement
- All static UI text in these dialogs MUST be localizable:
  - Dialog titles
  - Field labels/placeholders
  - Validation errors
  - Confirm/cancel button labels
  - Any non-blocking status messages triggered by these dialogs
