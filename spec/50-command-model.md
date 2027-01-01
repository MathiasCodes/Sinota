# Command Model & Keymap

## Depends on
  - 20-editor-interaction.md (behavior)
  - 30-text-buffer.md (transactions, grapheme safety)
  - 40-rendering-pipeline.md (cursor + mapping requirements)
## Related
  - 85-git-integration.md (Git commands in Selection mode)
  - 179-block-templates.md (`InsertTemplate`)

---

## 1. Goals & Non-Goals

### Goals
- Separate **input (keys)** from **behavior (commands)**
- Make Arrow-First behavior the default
- Ensure every user action is a deterministic **Command**
- Enable testing at the command layer (headless editor core)

### Non-Goals
- Recording macros
- Multiple cursors
- Block-level soft-delete/trash safety net for accidental delete recovery

---

## 2. Command Layer Overview

### 2.1 Principle
All state changes MUST happen through executing a `Command`.

Input events (keys) are translated into Commands via a `Keymap`.

Pipeline:
1. Read terminal event
2. Map event to `Command` (or None)
3. Execute command in editor core (headless)
4. Rendering reads state and draws

### 2.2 Runtime Integration of UI-Initiated Core Commands

Every productive UI entry point that executes a core `Command` uses one shared
application-runtime execution boundary. The boundary captures the current active
view state with the actual runtime viewport scroll offset before execution;
performs command logging and timing; calls `CommandExecutor::execute`; consumes
the result's cache invalidations; reconciles both pane viewport/prepared-row
snapshots and pane-local searches when a successful execution actually changes
the shared document; applies returned scroll restoration; synchronizes the wrap
cache and active search; and performs common render/change bookkeeping. A
result's explicit `shared_document_mutation` value takes precedence over the
command's conservative static classification when present; when absent, retain
the existing static fallback. Failed executions and results explicitly reporting
no mutation must not spuriously reconcile both panes.

This boundary is shared by keyboard command dispatch, Quick Open, autocomplete,
lifecycle-dialog confirmation, and mouse-initiated core commands. An entry
point remains responsible for its own target selection, context preparation,
dialog/popup state, Quick Open recent-target persistence, Git operations, and
other surface-specific effects. Successful commands retain their existing
navigation, error, search, rendering, and persistence semantics except where a
regression proves a violation of the existing view-state or shared-document
contract. Direct non-`Command` helpers and background/startup processing are
not silently reclassified as core commands; any document mutation they perform
still requires equivalent explicit runtime reconciliation.

The integration boundary must preserve the current pane-role versus screen-slot
distinction and each pane's independent scroll, history, and search. It does not
redesign `PaneState`, the target-keyed `ViewStateStore`, legacy active-view
fields, render-state projection, or the primary/reference render snapshots.

---

## 3. Command Taxonomy

Commands are grouped by purpose.

### 3.1 Navigation & Selection Commands
- `MoveLeft`
- `MoveRight`
- `MoveUp`
- `MoveDown`
- `MoveWordLeft`
- `MoveWordRight`
- `Home` (visual line start)
- `End` (visual line end)
- `DocumentHome`
- `DocumentEnd`
- `MoveToBlockStart`
- `MoveToBlockEnd`
- `MoveToDocumentStart`
- `MoveToDocumentEnd`
- `SelectPrevBlock` (blockwise; skips headers/spacing)
- `SelectNextBlock` (blockwise; skips headers/spacing)
- `SelectPageUp` (Select mode; approx. one viewport up)
- `SelectPageDown` (Select mode; approx. one viewport down)
- `MoveSelectionUp` (Select mode; move selected block/group up structurally)
- `MoveSelectionDown` (Select mode; move selected block/group down structurally)
- `ClearSelection`
- `EnterEditFromSelection` (place cursor at block end)
- `EnterSelectionMode` (from Edit; retains block as selected)
- `OpenTaskSourceFromSelection` (TasksOverview: open selected task source block)

### 3.2 Editing Commands
- `InsertText(String)`
- `DeleteBackward` (Backspace semantics)
- `DeleteForward` (Del semantics)
- `DeleteWordBackward`
- `DeleteWordForward`
- `SplitBlock` (Enter semantics)
- `CycleTaskStatus` (task workflow marker cycle)
- `InsertHardLineBreak` (`Ctrl+J` primary; `Shift+Enter` best-effort alias)
- `DeleteSelectionSubtree` (structural delete of selected block + subtree)
  - If this would leave the owning normal page or journal-day page without root
    blocks, one new empty root block is created immediately and becomes the new
    selection/focus target.

### 3.3 Structure (Outliner) Commands
- `IndentBlock`
- `OutdentBlock`
- `MoveBlockUp` (optional)
- `MoveBlockDown` (optional)

### 3.4 History Commands
- `Undo`
- `Redo`

### 3.5 Application Commands (optional)
- `Quit`
- `OpenCommandList` (Command List / palette dialog)
- `OpenQuickOpen` (opens page search palette with full-text search)
- `OpenConfigFile` (open the effective global `config.toml` in an external editor)
- `OpenSearch` (reserved for future cross-page full-text outside current view contexts)
- `OpenPageSearch` (opens the view-local search field for supported targets)
- `FindNextMatch` (advances within active view-search results)
- `FindPreviousMatch` (moves backward within active view-search results)
- `OpenTasksOverview` (open virtual tasks page)
- `DismissAlerts` (dismiss active warning/error Alert Box)

**QuickOpen Behavior:**
- Searches in page names (prefix and substring matching)
- Shows matching virtual tag targets in a dedicated `Tags` section ahead of block-content results
- Shows matching page `tags::` values in a dedicated `Page Tags` section,
  opening the existing `property:tags/<value>` browse target
- Searches in block contents (substring matching)
- **Includes journal pages**
- Empty query shows recent targets instead of ordinary search results
- Non-empty queries always offer creating a new page unless the trimmed query exactly matches an existing page name
- Quick Open selection clamps at the first/last selectable result instead of wrapping
- Block hits stay single-line in the results list and show extended context in a dedicated detail area
- Displays results in unified scrollable list with section headers
- Fixed dialog size: 80% × 80% of terminal
- See `spec/68-quickopen-content-search.md` for details

**View Search Behavior:**
- Available in `SinglePage`, `BlockExcerpt`, and `JournalStream`.
- Opens a compact interactive search field in the top-right viewport corner.
- Uses case-insensitive plain substring matching.
- Highlights all matches and tracks one active match.
- Active match is recomputed live as the query changes.
- `FindNextMatch` / `FindPreviousMatch` wrap through the current match set.
- `SinglePage` search covers rendered page content, including rendered backlink
  blocks; backlink matches are navigated in-place inside the current view
  instead of opening the backlink source page.
- `BlockExcerpt` search covers the excerpt root block and descendants only.
- `JournalStream` search covers all real journal-page content blocks present in
  the in-memory `Document`, not only the current loaded stream range.
- `JournalStream` search excludes virtual date headers, rendered backlink
  sections, and non-journal pages.
- Activating a `JournalStream` match outside the current loaded range extends the
  stream to include the matched date, focuses the matched block, and reveals the
  match without creating missing journal files.
- The search field uses a 40%-viewport minimum width and shows a compact
  `active/total` counter while the query is non-empty.
- Search commands are no-op success when view search is unavailable or no active
  query/match exists.

### 3.6 Journal Stream Commands
- `OpenJournalStream` — Open Journal Stream centered on today (or current journal date)
- `OpenJournalAtDate(NaiveDate)` — Open Journal Stream at specific date
  - Switches to Journal Stream mode if not already there
  - Scrolls to journal page for the given date
  - Sets cursor to first block of that date's page
  - Used by QuickOpen when selecting journal page results
- `ToggleJournalStream` — Internal journal-stream toggle used by the built-in
  `open_journal_stream` keymap command and by navigation flows that need to
  return from Journal Stream to the current day page
- `JumpToPreviousDay` — Jump to first block of previous day in stream
- `JumpToNextDay` — Jump to first block of next day in stream
- `JumpToJournalDate(NaiveDate)` — Jump to specific date in stream
  - Switches to Journal Stream mode if not already there
  - Used when opening a block on a journal day, for example from Quick Open
- `JumpToTodayAndEdit` — Jump to today's journal, first block, and enter Edit mode
- `ExtendStreamUpward` — Load older days into stream (usually triggered automatically)
- `ExtendStreamDownward` — Load newer days into stream (usually triggered automatically)

### 3.7 Link Commands
- `FollowLink` — Follow the link under the Edit cursor (page link, block
  reference, or HTTP link). It has no Select-mode behavior and no backlinks-row
  exception; a selected row is followed with the Select-mode link commands below,
  which apply to rendered backlinks rows exactly as to ordinary blocks.
- `OpenFirstLink` — Open first link in selected block (Select mode)
- `OpenLinkAtIndex(index)` — Open indexed link in selected block (Select mode, index `0..=9`)
- `CopyBlockReference` — Copy block reference to clipboard (promotes ID to permanent)
- `OpenActionableTarget` — Open the one actionable target exposed by the active
  cursor or selected virtual/source-backed row, preserving deterministic
  ambiguity outcomes during target lookup. An ordinary selected content block
  does not imply first-link selection.
- `OpenActionableTargetInReferencePane` — Resolve exactly the same target as
  `OpenActionableTarget`; replace only the inactive/reference pane for a
  pane-capable target, and follow the specified no-op rule for external targets.

`OpenActionableTarget` and `OpenActionableTargetInReferencePane` share one pure,
read-only resolver. PCK-10 resolves only an Edit-mode link exactly under the cursor.
Select-mode surfaces return `NoTarget` until their fixed PCK-11 family is migrated;
Visual mode, ordinary selected content, Block Excerpt content, and focused input
owners also have no actionable target.

The resolver result is exhaustive and uses these distinct variants:

- `NoTarget`;
- `ExistingPage { query, selected_match }`;
- `AmbiguousPage { query, selected_match }`;
- `MissingPage { query, create_origin }`;
- `ExistingBlock { block_id, page_key }`;
- `MissingBlock { block_id }`;
- `PropertyValueTarget { property_key, property_value }`;
- `External { url }`;
- `Video { url }`.

`selected_match` is the complete deterministic `PageQueryMatch`. `create_origin`
is the complete `PageOrigin`, including mount alias and canonical relative path for
a link whose source page is mounted. Resolution performs no document, pane,
history, alert, cache, index, undo, redo, or process-launch mutation. Active or
reference execution begins only after the typed result is complete.

`PropertyValueTarget` is narrowly available only for a valid selected value-group
row in `PropertyKeyTarget`. It carries the canonical property key and value and
opens the corresponding derived `PropertyValueTarget` in the requested destination
pane in forced Select mode, without a selected block or source reveal. It never
materializes a Markdown page. A valid selected source-page row in
`PropertyValueTarget` resolves as `ExistingPage` with a complete existing
`PageQueryMatch`; active execution follows the explicit Select carry-over rule in
`spec/20-editor-interaction.md`, while reference execution opens an unselected
`SinglePage` without reveal. Both property outcomes update only the destination
pane history, preserve global undo/redo, and report no shared-document mutation.

The two registry resolver descriptors materialize directly to the corresponding
core `Command` variants. They do not introduce a parallel application action or
`KeyAction` dispatch route. Legacy `FollowLink` and `FollowLinkInReferencePane`
reuse the same resolver and outcome executors in Edit mode; Select-mode indexed
link commands remain separate.

Both actionable-target commands are conservatively classified as commands that
can mutate the shared document because `MissingPage` materializes a page and root
block. Their `CommandResult` additionally reports whether that execution actually
mutated the shared document. The command pipeline uses the runtime result to gate
dirty tracking, link-index synchronization, cache invalidation, and both-pane
document-reference normalization.

`MissingPage` reports the created page in `InvalidationSet.affected_pages` and the
created root block as a block invalidation. Dirty tracking uses that explicitly
reported page before any editor-mode fallback, so reference materialization cannot
incorrectly dirty the active source page. Link-index synchronization rebuilds the
page registry and block links after materialization. All other outcomes report no
shared-document mutation.

Application dispatch consumes the same runtime mutation result for pane viewport,
search, and cache reconciliation; it must not fall back to the conservative static
classification after execution. Thus only successful `MissingPage` performs
shared-document post-processing in both the core and application pipelines.

Command List availability is destination-specific for external/video outcomes.
`OpenActionableTarget` remains visible because active execution launches the target.
`OpenActionableTargetInReferencePane` is omitted when the exact outcome is
`External` or `Video`. This applies to both configured bindings and unbound registry
entries. A directly configured reference binding remains executable as a defensive
silent no-op.

The public registry exposes the finite indexed actions as `open_link_1` through
`open_link_10`, mapping to `OpenLinkAtIndex(0)` through
`OpenLinkAtIndex(9)`. Each has its own localized Command List row and standard
`Ctrl+K`/`Alt` bindings. `OpenFirstLink` remains a distinct public command.

### 3.8 Mouse Commands
- `ClickToPosition { block_id: BlockId, char_offset: usize }` — Position cursor or select block at document position

**ClickToPosition Behavior:**
- **Edit Mode:** Move cursor to specified position
- **Select Mode:** Select the block at specified position
- **Journal Stream:** Same as SinglePage (works across all days)
- **Edge Cases:**
  - Invalid block_id → command fails
  - char_offset beyond block length → clamp to block length
  - char_offset inside a character → start of that character

### 3.9 Selection Commands

**Character-Wise Selection (Edit Mode):**
- `ExtendSelectionLeft` — Extend/shrink character selection left by one grapheme (Shift+←)
- `ExtendSelectionRight` — Extend/shrink character selection right by one grapheme (Shift+→)
- `ExtendSelectionUp` — Extend/shrink character selection up by one visual line (Shift+↑)
- `ExtendSelectionDown` — Extend/shrink character selection down by one visual line (Shift+↓)
- `DeleteSelection` — Delete selected characters (Delete or Backspace with active selection)
- `ReplaceSelection(String)` — Replace selected characters with typed text
- `ClearCharSelection` — Clear character selection without mode change

**Multi-Block Selection (Select Mode):**
- `ExtendBlockSelectionUp` — Extend/shrink multi-block selection to the previous selectable sibling in the current sibling container (Shift+↑)
- `ExtendBlockSelectionDown` — Extend/shrink multi-block selection to the next selectable sibling in the current sibling container (Shift+↓)
- `DeleteMultiBlockSelection` — Delete all selected blocks including children
  - If this would leave an affected normal page or journal-day page without root
    blocks, one new empty root block is created immediately on that page.
- `MoveSelectionUp` / `MoveSelectionDown` — Move the selected block or selected structural root block group structurally; multi-block movement stays container-local

### 3.10 Clipboard Commands
- `CopySelection` — Copy selected text in Edit mode
- `CutSelection` — Copy selected text in Edit mode and delete selection
- `PasteFromClipboard` — Paste clipboard text or image in Edit mode
- `CopyCodeBlockToClipboard` — Copy inline or fenced code from the current
  Edit/Select block via `spec/70-clipboard-integration.md` §5
- `CopyBlockSelection` — Copy selected blocks in Select mode
- `CutBlockSelection` — Copy selected blocks in Select mode and delete them
- `PasteBlocksFromClipboard` — Paste clipboard Markdown as new blocks in Select mode
- `IndentMultiBlockSelection` — Indent all selected blocks (Tab with multi-block selection)
- `OutdentMultiBlockSelection` — Outdent all selected blocks (Shift+Tab with multi-block selection)

**Behavior Notes:**
- Character-wise selection crossing block boundary (Shift+↑/↓) triggers mode transition to Select mode with both blocks selected.
- Multi-block selection operations validate constraints (e.g., indent/outdent rules) for **all** selected blocks before applying changes.
- If any block fails validation, **no blocks are modified**.
- Esc in Edit mode with character selection clears selection but remains in Edit mode.
- In Edit mode, non-shift navigation commands clear an active character selection before performing their normal movement; Shift-modified navigation continues to extend selection.
- Return in Select mode with multi-block selection returns to Edit mode at anchor block.
- `CopyCodeBlockToClipboard` is non-mutating and distinct from ordinary Copy.
  It works in Edit and single-block Select contexts, chooses the code under
  the Edit cursor first, then falls back to block-local code selection; it
  never copies the whole block or alters the existing indexed-link slots.

**Clipboard Image Paste:**

`PasteFromClipboard` detects clipboard content type and handles images automatically:

1. **Detection order:**
   - Check for image data in clipboard (via `arboard::Clipboard::get_image()`)
   - If image present → save to configured assets directory and insert Markdown reference
   - On Linux, if backend image access fails/returns none, best-effort `wl-paste` MIME fallback
     may be attempted (`image/png`, `image/jpeg`, `image/webp`, `image/bmp`)
   - If no image → fall back to text paste (existing behavior)
   - Text paste reads CLIPBOARD first; on Linux, when backend text is empty/unavailable,
     best-effort CLI fallback may be attempted in order: CLIPBOARD first, then PRIMARY

2. **Image save workflow:**
   - Generate unique filename: `pasted-YYYY-MM-DD-HHMMSS-<4hex>.png`
   - Create assets directory if not exists (configurable via `persistence.assets_directory`)
   - Encode image as PNG and save to `<workspace>/<assets_directory>/<filename>`
   - Insert Markdown image reference at cursor: `![image](<assets_directory>/<filename>)`

3. **Error handling:**
   - Clipboard text-read failure → Status bar alert, no crash
   - Directory creation failure → Status bar alert, no crash
   - Image encoding failure → Status bar alert, no crash
   - File write failure → Status bar alert, no crash
   - All errors fall back gracefully without data loss

4. **Configuration:**
   - `persistence.assets_directory` — Directory for pasted images (default: `assets`)

5. **Alt-text:**
   - Default alt-text is `image` for accessibility compliance

### 3.11 Page Lifecycle Commands
- `OpenRenamePageDialog` — Opens a rename dialog prefilled with current page name
- `ConfirmRenamePage { new_name: String }` — Executes rename with global link-target rewrite
- `OpenDeletePageDialog` — Opens a delete confirmation dialog for current page
- `ConfirmDeletePage` — Executes delete using configured delete strategy
- `OpenMovePageToWorkspaceDialog` — Opens a dialog for entering the target workspace path
- `ConfirmMovePageToWorkspace { target_workspace_path: PathBuf, keep_placeholder_page: bool, placeholder_text: Option<String> }` — Moves the current normal page into another workspace

**Rename Behavior:**
- Allowed only for normal pages (journal pages are excluded)
- Validation is live in dialog: invalid name or key conflict keeps confirm disabled
- On confirm, all page-link targets referencing old page key are rewritten globally:
  - `[[Old Name]]` -> `[[New Name]]`
  - `[Label]([[Old Name]])` -> `[Label]([[New Name]])`
- Rewrite scope includes content blocks and property blocks
- Label text in Markdown links is preserved; only link target changes
- Rewrite is limited to recognized page-link syntax (no plain-text replace)
- The rewrite includes the block texts held by the Undo and Redo steps recorded
  before the rename, so that neither brings back a link to the old name
- In a rewritten block the cursor keeps its place in the text; a cursor inside a
  rewritten link moves behind the link. Selected table rows stay selected. A
  character selection in that block is cleared. This also applies to the cursor and
  selection which these steps restore
- Command is non-undoable

**Delete Behavior:**
- Allowed for normal and journal pages
- Deletes page file via configured strategy (system trash by default; a failed trash move fails the delete, no hard-delete fallback)
- In-memory page/blocks are removed from the document after successful delete
- Command is non-undoable

**Move-To-Workspace Behavior:**
- Allowed only for normal pages
- The dialog accepts absolute paths and relative paths
- Relative paths are resolved against the parent directory of the current workspace
- The dialog remembers the most recently submitted target path for the current
  session and prefills it on the next open
- The first printable character typed into a remembered prefill replaces the
  whole prefilled value
- On confirm, Sinota writes the current page's Markdown content into the target
  workspace's configured `pages/` directory
- Workspace-local assets referenced through Markdown image syntax in moved
  pages are transferred as needed so existing relative image references keep
  working in the target workspace
- If `keep_placeholder_page` is `false`, Sinota removes the page from the
  current workspace/document and restores the most recent valid back-history
  target if one exists
- If `keep_placeholder_page` is `true`, Sinota keeps the page in the current
  workspace/document and replaces its local content with exactly one root block
  containing `placeholder_text`
- When `keep_placeholder_page` is `true`, `placeholder_text` must be present
- The command fails without side effects when:
  - the target path resolves to the current workspace
  - the target workspace already contains the destination page file
  - a selected linked page would collide with an existing destination page file
    or another selected page's destination path
  - the target workspace does not exist and the user has not explicitly
    confirmed target workspace creation
  - the target workspace cannot be created or written after any required
    creation confirmation
  - the file of a moved page holds a change made outside Sinota which is not
    loaded (`96-file-reload.md` §4.3)
- The target workspace is not opened automatically
- Command is non-undoable

### 3.12 Template Commands
- `InsertTemplate` — Opens the template picker and inserts the chosen
  template relative to the active block; availability, placement,
  placeholders and focus follow `spec/179-block-templates.md` §4
- Insertion is one undoable transaction

---

## 4. Execution Contract

### 4.1 Command Execution Result
Executing a command returns the existing core result (field types shown for
contract clarity):

```
CommandResult {
  invalidations: InvalidationSet
  success: bool
  restored_scroll_top: Option<usize>
  table_editor_data: Option<Box<TableEditorData>>
  shared_document_mutation: Option<bool>
}
```

`invalidations` contains block, viewport and layout invalidations, plus
`affected_pages` for page-membership changes:
- `Invalidation::Block(block_id)`
- `Invalidation::Viewport`
- `Invalidation::Layout`

`success` distinguishes successful execution from failure. The optional
`restored_scroll_top` carries a scroll-restoration value for runtime integration;
the relevant runtime path applies it where appropriate. `FocusOtherPane` instead
preserves the renderer-owned viewport snapshot of the newly activated pane and
does not directly set its scroll offset from this result. `table_editor_data`
carries a parsed table-editor payload for the UI runner.
For successful commands, `shared_document_mutation = Some(true)` reports a
shared-document mutation and `Some(false)` reports its absence. `None` uses the
command's conservative static mutation classification; failure does not trigger
both-pane document-mutation reconciliation. See §2.2 for runtime integration.

A command which opens or enters a page, day or block, and changes the document only if it
has to create a page or block or expand a collapsed ancestor, reports whether it did so.
Opening a page or entering Edit mode is no edit: the page is not marked for saving.

Focus changes (cursor moves to a different block) MUST enqueue invalidation for:
- previous focused block: switch to non-focused render mode (DisplayMapping + display wrap)
- new focused block: switch to focused raw render mode (raw wrap)

### 4.2 Transactions
Every command that mutates state MUST create exactly one **Transaction** as defined in 30-text-buffer.md.

Coalescing rule:
- Sequential `InsertText` MAY be coalesced (time window + same block). The block of
  a transaction is the one whose text it changes, also after Undo and Redo
- Structural commands MUST NOT be coalesced:
  - SplitBlock, Merge (DeleteBackward at block start), Indent/Outdent

Undo and Redo target rule:
- Undo and Redo MUST change exactly the blocks recorded in the transaction. Where the
  cursor or selection is when they run, and which view is open, MUST NOT influence
  which blocks change or how.
- The opposite step, which Undo puts on the redo stack and Redo on the undo stack, MUST
  be derived from the recorded step and the state of its blocks at that moment. It MUST
  NOT be rebuilt from the command and the current cursor or selection.
- Undo followed by Redo, and Redo followed by Undo, MUST therefore restore the text,
  hierarchy and order of these blocks, for any number of steps.
- A block which Undo or Redo removes and a later Redo or Undo restores MUST return with
  the ID, ID kind (temporary or permanent), block type, text and collapsed state it had
  immediately before that removal. This includes changes without a transaction, such as
  the permanent ID assigned by `CopyBlockReference`.

Typographic quote exception (`spec/190-typographic-quotes.md` §4): an
`InsertText` of `"` that is replaced by typographic quotation marks creates two
transactions, the straight result and the replacement. Neither coalesces with
any neighbouring transaction, including after undo and redo.

Non-undoable lifecycle and navigation exceptions:
- `ConfirmRenamePage`, `ConfirmDeletePage`, and `ConfirmMovePageToWorkspace` do not create undo/redo transactions.
- They are executed as one-shot persistence/lifecycle operations.
- A successful `ConfirmDeletePage` or `ConfirmMovePageToWorkspace` removes the undo and
  redo steps of every page whose blocks it removed, also if a placeholder page stays
  (`95-persistence.md` §10.2, history-pruning rule). Undo and Redo MUST NOT bring blocks
  of such a page into a later page of the same name. A page moved into a mounted
  workspace stays in the document and keeps its history. If the command fails, both
  stacks stay unchanged.
- If rename fails at any step, the operation must abort without partial in-memory rewrite.
- A successful `ConfirmRenamePage` keeps both history stacks. Undo and Redo of
  steps recorded before the rename MUST apply to the renamed page and MUST restore
  block texts with the rewritten links (§3.11).
- A successful `MissingPage` outcome produced by `FollowLink`,
  `FollowLinkInReferencePane`, `OpenFirstLink`, `OpenLinkAtIndex`,
  `OpenActionableTarget`, or `OpenActionableTargetInReferencePane` is a narrow
  non-undoable navigation exception. It creates the page and root block without a
  transaction and leaves both undo and redo stacks empty after navigation.
- No other outcome of those commands mutates the shared document or creates a
  transaction.

Delete transaction symmetry requirements (URH):
- `DeleteSelectionSubtree` and `DeleteMultiBlockSelection` MUST record deltas that preserve
  enough structure metadata to restore the exact deleted set (block content, hierarchy,
  sibling order, and page-root ownership).
- Undo for these commands MUST restore the exact deleted set, including root ownership on the
  original page for previously-root blocks.
- Redo after such undo MUST deterministically re-delete the same block set.
- An empty replacement root block which a deletion or `CutBlockSelection` creates on a page
  belongs to its transaction: Undo removes it, and Redo restores it with the same ID, so
  that later steps recorded for it still apply.
- Implementations MUST avoid asymmetric undo/redo behavior where first undo works but redo is a
  no-op or restores content unexpectedly.

> **Rationale:** When deleting a root block, it MUST be removed from `page.root_blocks` before calling `remove_block`. Relying on `remove_block` alone was rejected — it leaves dangling root references in the page structure.

### 4.3 Command Implementation Pattern

**Rule: Every mutating command MUST record its own transaction.**

**Correct pattern:**
```rust
pub(super) fn execute_command(&mut self) -> CommandResult {
    // 1. Save state BEFORE mutation
    let before_state = self.document.clone();
    let before_mode = self.editor_mode.clone();

    // 2. Perform mutation
    // ... modify document, cursor, etc. ...

    // 3. Record transaction with CORRECT command
    self.record_transaction(Command::TheActualCommand, before_state, before_mode);

    // 4. Return result
    CommandResult::success(invalidations)
}
```

**Anti-Pattern (FORBIDDEN):**
```rust
pub(super) fn execute_command_a(&mut self) -> CommandResult {
    // ❌ WRONG: Delegates to another mutating command
    self.execute_command_b(data)
    // This records a transaction for CommandB, not CommandA!
}
```

**Why delegation fails:**
- Transaction recording happens inside each `execute_*` method
- Delegation causes the wrong command to be recorded in the undo stack
- Undo/Redo relies on the correct command being stored
- User expects to undo `CommandA`, but system tries to undo `CommandB`

**Allowed patterns:**
- ✅ Helper functions that don't mutate state (read-only)
- ✅ Helper functions that perform partial mutations (called before `record_transaction`)
- ✅ Reusing logic through non-mutating helper functions
- ❌ Calling other `execute_*` methods that record transactions

**Checklist for new mutating commands:**
1. Add command to `mutates_document` list in `execute()` method
2. Extend `create_delta_from_command()` to handle the command
3. Implement `execute_*()` method with transaction recording
4. Write unit tests for command + undo + redo
5. Never delegate to other mutating commands

**Special case: Commands with inverted delta semantics**

Some commands (like `PasteBlocksFromClipboard`) have inverted delta semantics:
- Normal case: `DeleteBlocks` delta stores deleted blocks → `apply_delta` restores them
- Inverted case: `DeleteBlocks` delta stores inserted blocks → `apply_delta` should delete them

For such commands, special handling is required in `execute_undo()` and `execute_redo()`:
1. Check if command needs post-apply delta creation (e.g., `PasteBlocksFromClipboard`)
2. Skip `create_delta_from_command()` before `apply_delta()` (use placeholder)
3. After `apply_delta()`, reuse the applied delta as the inverse delta
4. This works because `apply_delta()` checks if blocks exist to determine the operation:
   - If blocks exist → Delete them (undo of insert)
   - If blocks don't exist → Restore them (undo of delete or redo of insert)

**Example:** `PasteBlocksFromClipboard`
- Undo delta: `DeleteBlocks { blocks: [inserted] }` → Deletes them (exist)
- Redo delta: `DeleteBlocks { blocks: [inserted] }` (same) → Restores them (don't exist)
- Second undo delta: `DeleteBlocks { blocks: [inserted] }` (same) → Deletes them (exist again)

### 4.4 Determinism
For the same initial state and same command stream:
- Resulting document state MUST be identical
- This is a requirement for reproducible tests

### 4.5 Performance & Non-Regression Constraints
- Transaction capture MAY be optimized to avoid full `Document` cloning in hot paths, but
  command semantics and undo/redo behavior MUST remain identical.
- Each mutating command records its own transaction identity and must
  not rely on mutating-command delegation.
- Optimization changes in the command layer MUST keep existing command contracts stable:
  same input state + same command stream => same resulting state and cursor/mode outcome.
- Acceptance requires targeted regression tests for optimized commands and full undo/redo
  validation on affected paths.

### 4.6 Command Availability And Rejection Feedback

**Availability predicate.** Whether a command is executable in the current
context is decided by exactly one predicate. The predicate is evaluated from the
command's declared availability conditions and the live capabilities derived from
the current executor state. It MUST have exactly four consumers:

- the Command List, which offers only available commands;
- the `Ctrl+K` overlay, which shows a continuation only when at least one
  available command exists below it (§5.2); and
- the status bar, which offers a registry-backed hint only when its action is
  available; and
- command dispatch, which evaluates the predicate before executing a command that
  has a registry entry.

A terminal paste event (`spec/70-clipboard-integration.md` §5.5) is an additional
dispatch *entry point*, not an additional consumer. It is mapped to its registry
paste command and then evaluated by the same command dispatch consumer above,
including rejection feedback.

No consumer may maintain a second, independently derived availability model.
Core-level context guards remain as defensive checks. Every core context guard of
a command that has a registry entry MUST be represented by a declared
availability condition so that guard and predicate cannot diverge.

A command without a registry entry is excluded from that duty. Such a command has
no declaration site, so the predicate never evaluates it and no divergence is
possible. It is unreachable through the Command List and the `Ctrl+K` overlay, and
it is never dispatched as a registry command. It is issued only by a dialog, an
autocomplete overlay, an internal call site, or a fixed input route outside the
registry, such as the printable-character route to `InsertText` (§5.4). Those
routes stay unchanged and are not made subject to the predicate. Its core context
guards stay purely defensive. Registry membership is decided by §6.3.2 and is not
widened to satisfy this rule.

**Availability versus no-op.** A command is unavailable only when its required
context is absent. A command that is executable but has no effect in the current
state is available and MUST NOT be filtered. Examples of no-ops that stay
available: a Git command without a participating Git root (`spec/85-git-integration.md`
§6.1), and cursor or editing commands at a document, block, or line boundary.

**Rejection feedback.** When dispatch rejects a command because the predicate
reports it unavailable, the application MUST emit a short flash message naming
the command and stating that it is not available in the current context. The
message uses the existing flash message area and its standard auto-dismiss
behavior as described in `spec/90-application-lifecycle.md` §3. Its text comes
from the locale catalog and embeds the command's localized short name. Rejection
feedback MUST NOT be emitted for no-op outcomes of available commands.

Rejected commands make no state change, record no transaction, and emit no alert.

---

## 5. Default Keymap (Standard, mode-aware)

### 5.1 Interaction Grammar

The standard keymap combines direct conventional editor bindings with one
explicit application-command prefix. Ordinary Select mode has no built-in
command on an unmodified alphabetic key.

Direct global and editing bindings:

| Key | Action |
| --- | --- |
| `F1` | Open executable Command List |
| `?` | Open Command List in Select mode (permanent alias) |
| `Ctrl+P` | Open Quick Open |
| `Ctrl+F` | Open View Search where supported |
| `F3` / `Shift+F3` | Next / previous search match |
| `Ctrl+Q` | Quit |
| `Ctrl+Z` / `Ctrl+Y` | Undo / Redo |
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | Contextual text or block Copy / Cut / Paste |
| `Alt+C` / `Alt+X` / `Alt+V` | Contextual Copy / Cut / Paste (permanent, terminal-neutral) |
| `Ctrl+Insert` | Copy (permanent alias) |
| `Ctrl+J` | Insert hard line break in Edit mode |
| `Shift+Enter` | Insert hard line break when distinctly reported (permanent alias) |
| `Ctrl+T` | Cycle task status in Edit or Select context |
| `Ctrl+O` | `OpenActionableTarget` |
| `Delete` | Delete forward in Edit; delete selected subtree in Select |
| `Backspace` | Delete backward in Edit; unbound no-op in Select |
| `Ctrl+Backspace` / `Alt+Backspace` | Delete previous word in Edit |
| `Ctrl+Delete` | Delete next word in Edit |

Ordinary arrows, Shift+arrows, Home/End, Ctrl+Home/End, PageUp/PageDown,
Enter, Esc, Tab, and Shift+Tab retain the mode-aware behavior defined in
`spec/20-editor-interaction.md`. Additional direct navigation bindings are:

- `Alt+Up` / `Alt+Down` -> structural block movement in Select mode.
- `Ctrl+Up` / `Ctrl+Down` -> previous / next Journal day.
- `Ctrl+Left` / `Ctrl+Right` -> word movement in Edit mode.

Table Editor navigation and local mnemonic bindings remain exactly as defined in
`spec/136-table-editor.md`; in particular, Table Navigation `Esc` still saves and
closes.

### 5.2 `Ctrl+K` Command Layer

`Ctrl+K` is active in ordinary Edit, Select, and Visual surfaces. It is inactive
while a focused dialog, palette, or Table Editor owns input. Each continuation is
shown only when its command or deeper namespace has at least one effective action
in the current context, decided by the availability predicate in §4.6.

| Sequence | Action |
| --- | --- |
| `Ctrl+K a` | Dismiss active Alert Box |
| `Ctrl+K b` | Copy selected block reference |
| `Ctrl+K c` | Close Reference Pane |
| `Ctrl+K d` | Open page-delete confirmation |
| `Ctrl+K e` | Open Block Excerpt |
| `Ctrl+K g c` | Git Commit and Push |
| `Ctrl+K g p` | Git Pull with Rebase |
| `Ctrl+K g f` | Git Fetch |
| `Ctrl+K i` | Open template picker (`spec/179-block-templates.md`) |
| `Ctrl+K j` | Open Journal Stream, or jump to Today while already in it |
| `Ctrl+K k` | Copy code from the current block (Edit or single-block Select) |
| `Ctrl+K m` | Open Move Page to Workspace dialog |
| `Ctrl+K o` | Open current View Target in Reference Pane |
| `Ctrl+K p` | Go to page properties |
| `Ctrl+K r` | Open Rename Page dialog |
| `Ctrl+K s` | Open Table Editor when its precondition is met |
| `Ctrl+K t` | Open Tasks Overview |
| `Ctrl+K w` | Open Workspace Switcher |
| `Ctrl+K Enter` | `OpenActionableTargetInReferencePane` |
| `Ctrl+K Tab` | Focus other pane |
| `Ctrl+K Up` / `Ctrl+K Down` | Scroll inactive Reference Pane |
| `Ctrl+K Left` / `Ctrl+K Right` | Navigation History Back / Forward |
| `Ctrl+K 1` ... `Ctrl+K 9`, `Ctrl+K 0` | Open indexed link 1 ... 10 |

Git sequences are available in ordinary Edit, Select, and Visual surfaces. Their
existing operation, confirmation, error, and persistence semantics do not change.

### 5.3 Permanent Convenience Aliases

- `Alt+Left` / `Alt+Right` -> Navigation History Back / Forward.
- `Alt+1` ... `Alt+9`, `Alt+0` -> indexed link 1 ... 10 in Select mode.
- `Alt+C` / `Alt+X` / `Alt+V` -> the same contextual Copy / Cut / Paste commands
  as `Ctrl+C` / `Ctrl+X` / `Ctrl+V` (`spec/70-clipboard-integration.md` §6).
- `?`, `Shift+Enter`, `Ctrl+Insert`, and `Alt+Backspace` as listed in §5.1.

The following former defaults are intentionally not retained: `Ctrl+0` through
`Ctrl+6` Split View bindings; `Alt+J/O/F/D`; the case-only `Alt+T` pair; `F2`,
`F5`, and `F6`; ordinary Select-mode `c`, `t`, `C`, `p`, and `F`; Select-mode
Backspace deletion; uppercase `Ctrl+Z` as Redo; `Alt+Enter`,
`Alt+Shift+Left/Right`, and `Alt+.`. No legacy standard-keymap profile exists.
Users may recreate technically unambiguous former bindings through `keymap.toml`.

`OpenConfigFile` has no built-in default and remains executable through the
Command List when applicable.

### 5.4 Terminal Compatibility

- Primary defaults do not require Kitty Keyboard Protocol, `modifyOtherKeys`, or
  another enhanced keyboard protocol.
- `Ctrl+digit`, modified-letter case distinctions, `Ctrl+Shift+letter`, and
  modified Enter are not sole standard access paths.
- Windows Terminal may emit Ctrl+Enter as Ctrl+J; `Ctrl+J` is the canonical hard
  line-break path. `Shift+Enter` is a best-effort alias.
- Some terminals emit Ctrl+Backspace through control-byte aliases. Normalization
  keeps `Ctrl+Backspace` and `Alt+Backspace` available without assigning
  unmodified Select-mode Backspace behavior.
- In disambiguate mode, Ctrl+C is not intercepted as SIGINT, so standard
  Ctrl+C/X/V work directly. This does not apply where the terminal claims the key
  as its own action: Windows Terminal, for example, consumes `Ctrl+V` as a
  terminal paste action, so the application never receives that key event. Such
  terminal paste gestures reach the application as paste events instead on
  POSIX platforms (`spec/70-clipboard-integration.md` §5.5). On Windows no paste
  event is available, so such a gesture degrades to the printable-character
  route described in `spec/70-clipboard-integration.md` §5.5, and a paste command
  must be reachable through a binding the terminal does not claim; `Alt+V` is
  that binding, and `Alt+C` / `Alt+X` cover Copy / Cut for the same reason
  (`spec/70-clipboard-integration.md` §6).

Printable characters in Edit mode continue to dispatch `InsertText(<char>)` when
no effective command or pending sequence consumes them. That route stays the
fallback for terminal paste only where bracketed paste is unavailable; where a
paste event is delivered, the paste path of
`spec/70-clipboard-integration.md` §5.5 applies instead.

## 6. Keymap Interface

### 6.1 Key Representation
Input events are normalized into a platform-agnostic type:

```
KeyEvent {
  code: KeyCode
  modifiers: KeyModifiers
}
```

### 6.2 Keymap API
A keymap provides:

- `fn map(event: KeyEvent, ctx: KeymapContext) -> Option<Command>`

`KeymapContext` may include:
- focused block id (Edit)
- selection state: `None | Selected(BlockId)`
- mode: `Edit | Select`
- keymap state (default single state)

Multiple bindings per Command:
- Keymaps MAY map several `KeyEvent` variants to the same `Command` to cope with
  terminal differences (for example `Ctrl+J` and distinctly reported
  `Shift+Enter` for `InsertHardLineBreak`).
- Terminal Backspace control forms such as `U+0008` and `U+007F` are canonical
  input-normalization identities as defined in §6.3.4, not additional default
  bindings. Distinguishable Delete events remain distinct.
- Sinota SHOULD expose a public key diagnosis mode that shows the raw event,
  normalized key, and user-configurable key token for the current terminal.

### 6.3 Keymap Configuration
Key bindings are configurable via a separate `keymap.toml` file (see
`spec/15-configuration.md`). The configuration is **command-centric**: users
assign one or more keys to a command, and the UI presents effective keys per
command.

Sinota exposes exactly one built-in public keymap concept: the built-in
**standard keymap**. The configuration file can replace or disable command keys,
but Sinota does not expose multiple named base schemes such as "arrow-first" or
"vim".

If `keymap.toml` does not exist or cannot be parsed, the built-in standard
keymap is used.

#### 6.3.1 Command-Centric Format

```toml
[keymap]
disable_defaults = false

[commands.open_quick_open]
keys = ["Ctrl+P", "Space p"]

[commands.open_help]
keys = ["F1", "?"]

[commands.select_prev_block]
keys = ["Up", "k"]

[commands.select_next_block]
keys = ["Down", "j"]

[commands.follow_link]
keys = ["Enter", "l"]
when = { mode = ["select"], has_link = true }
```

Supported global fields:
- `disable_defaults = true | false`

Supported command fields:
- `keys = ["..."]` — ordered list of active keys for the command
- `disabled = true | false` — disable the command for the scope of this entry
- `when = { ... }` — optional context restriction

The key list is **ordered**. The first key is the primary key shown first in the
help dialog and status bar.

#### 6.3.2 Stable Command IDs

Each configurable command and app action MUST expose a stable `command_id` in
lowercase `snake_case`.

Examples:
- `open_quick_open`
- `open_help`
- `quit`
- `open_journal_stream`
- `move_up`
- `move_down`
- `follow_link`
- `insert_newline`

Command labels shown in the UI are localized and are **not** derived from the
raw `command_id`.

The structured registry contains every stable named user action that is
configurable or intentionally executable from the Command List, including
unbound actions and configurable Table Editor commands. Each entry contains one
stable ID, localized short/long labels, inherent availability, Command List
visibility, built-in sequences, optional namespace metadata, and an executable
action descriptor that resolves or constructs the concrete editor command or app
action for the current context.

Internal helpers, runtime events, arbitrary text insertion, and dynamically
generated actions without stable user identity are excluded. A parameterized
runtime command receives public entries only for finite product-defined actions,
as with the ten indexed-link commands. Registry membership and Command List
visibility are separate properties.

The registry also owns a namespace catalog. Each namespace has a stable
lowercase `snake_case` `namespace_id` and localized short label. A command entry
may reference an ordered namespace path. For an effective prefix-only node,
Which-Key uses the localized namespace label only when all descendants at that
depth share the same next `namespace_id`; otherwise it uses the localized generic
`Commands …` fallback. User key remapping moves this semantic metadata with the
commands, so labels are never bound to a hard-coded key prefix. User-defined
namespace labels are not user-configurable.

The standard registry declares exactly two semantic namespaces:

- `git` for `git_commit`, `git_pull_rebase`, and `git_fetch`, which are the three
  descendants of the shared `Ctrl+K g` prefix;
- `table_editor` for `open_table_editor` and the 19 configurable Table Editor
  Navigation commands.

Every other command has an explicit empty namespace path. Direct command-layer
leaves do not gain a namespace from their command ID, implementation family, or
documentation section. Expanding this catalog or assigning another command to a
namespace is a product-spec change, not a registry implementation fallback.
The planned optional time-tracking feature (`spec/184-task-time-tracking.md` §5)
adds `time_tracking` as a third localised semantic namespace for its three
commands when that feature is implemented; it does not change the current
delivered registry or assign other commands to the namespace.

Runtime matching, conflict checking, Command List rows, status hints, Which-Key
candidates, and generated command/keymap reference documents derive from this
registry plus effective user overrides. Canonical product specs remain manually
maintained and authoritative.

#### 6.3.3 Context Restrictions

`when = { ... }` restricts the command entry to matching runtime contexts.

Supported fields:
- `mode = ["edit" | "select" | "visual"]`
- `view = ["single" | "journal" | "tasks_overview"]`
- `selection = ["none" | "some"]`
- `has_link = true | false`
- `page_kind = ["normal" | "journal" | "virtual"]`
- `table_editor = "any" | "active" | "inactive"`

Omitted `table_editor` means `"any"`. `"any"` overlaps both explicit states;
`"active"` and `"inactive"` are disjoint. A user restriction cannot broaden a
command's inherent registry availability.

If `when` is omitted, the command entry applies in every runtime context where
the command is otherwise valid.

#### 6.3.4 Key Syntax
Key strings are case-insensitive for modifiers:
- Modifiers: `Ctrl`, `Alt`, `Shift`
- Named keys: `Enter`, `Backspace`, `Tab`, `Esc`, `Escape`, `Delete`, `Insert`,
  `Home`, `End`, `PageUp`, `PageDown`, `Up`, `Down`, `Left`, `Right`, `Space`,
  `F1`..`F12`
- Single printable characters are allowed as literal keys

Printable character bindings use **character-oriented semantics** except for the
case normalization rules below:
- A printable key string denotes the emitted character, not the keyboard-layout
  dependent physical key combination used to type it.
- Examples:
- `"?"` means the literal question-mark character, not `Shift+ß`
- `"F"` means uppercase `F`, not `Shift+f`
- `"€"` means the literal euro sign, not `AltGr+e`
- Layout-generated printable input such as AltGr characters MUST match the same
  literal printable key string (for example `"€"`).
- `Shift` MUST NOT be combined with printable-character key tokens in
  `keymap.toml`; use the literal character form instead.
- `Ctrl` and `Alt` MAY still prefix printable characters when the intended
  shortcut semantically includes those modifiers.
- `Shift` remains valid with non-printable keys such as `Shift+Enter`,
  `Shift+Tab`, or `Shift+Up`.

Multi-key sequences are written as a single string with spaces between keys:
- `"Space p"`
- `"Ctrl+K Ctrl+P"`
- `"Ctrl+K g c"`

Every configured sequence MUST contain at least one key. User-configured
sequences may contain any finite number of keys. Built-in standard sequences
contain at most three keys.

Case normalization:
- ASCII letters carrying `Ctrl` or `Alt` are case-insensitive. Adding Shift or
  changing character case MUST NOT create a second binding identity.
- After the first key of a multi-key sequence has established pending state,
  unmodified alphabetic continuation keys are case-insensitive and display in
  canonical lowercase form.
- Unmodified printable keys outside pending continuation state remain literal
  and case-sensitive, preserving local dialog bindings such as Table Editor
  `r` / `R`.

Terminal input normalization occurs before keymap matching and is not represented
as extra standard bindings. Native Backspace, control character `U+0008`, and
`U+007F` when delivered as a Backspace form normalize to canonical Backspace
while preserving distinguishable modifiers. An explicitly reported `Ctrl+h`
character is not reinterpreted as Backspace. Distinct `Ctrl+Delete` remains
`Ctrl+Delete`. `Esc` and `Escape` are configuration spellings for one key;
`Shift+Enter` and `Alt+Backspace` are real documented bindings rather than hidden
normalization aliases.

#### 6.3.5 Effective Merge Rules
- If `disable_defaults = false`, Sinota starts with the built-in standard keymap.
- If `disable_defaults = true`, Sinota starts with no key assignments.
- If a user entry defines `keys = [...]` for a command, that list replaces the
  built-in keys for that command within the matching context.
- If a user entry defines `disabled = true`, the command has no active keys
  within the matching context.
- If no user entry exists for a command, the built-in standard keys remain
  active unless `disable_defaults = true`.

This model is intentionally command-centric; it does **not** rely on ordered
`[[bindings]]` rows or user-visible base profiles.

#### 6.3.6 Conflict Rules
- A key sequence may resolve to only one command within the same effective
  context.
- An executable sequence and a longer executable sequence for which it is a
  strict prefix conflict in the same effective context.
- Reusing the same key across disjoint contexts is allowed.
- Conflict comparison uses normalized modified-letter and continuation-letter
  identity.
- Every user entry in a connected identical-sequence or strict-prefix conflict
  set is rejected; declaration order and `command_id` never select a winner.
- A user entry conflicting with another command's effective built-in binding is
  rejected and the built-in binding remains.
- Rejected entries are treated as absent. Their own defaults remain when defaults
  are enabled and remain unbound when defaults are disabled. Validation repeats
  after restoring defaults until the effective keymap is stable.
- Conflicts inside the built-in standard keymap are registry/build failures.
- A rejected conflicting entry MUST NOT disable unrelated valid entries.
- Startup warnings from rejected conflicting entries MUST also be surfaced
  through the existing Alert Box so users can notice the rejection inside the UI.

#### 6.3.7 Matching Rules
- If no configured command matches, normal text insertion applies in Edit mode
  for printable characters, including AltGr input.
- Pending-sequence state is derived from the configured command map and exposed
  to the UI as a command-oriented effective sequence tree.
- Pending state has no timeout.
- A valid continuation either completes one command or advances to another
  non-complete prefix.
- An invalid continuation cancels and consumes the complete pending sequence; it
  is not reprocessed as another command or text input.
- The first `Esc` while pending cancels only the sequence. A later `Esc` follows
  ordinary context behavior.
- Changes to mode, view, selection, actionable/link availability, page kind,
  Table Editor state, active pane/target, or another registry availability input
  re-evaluate the entered prefix. Pending state survives with the filtered
  candidates when at least one valid continuation remains and cancels otherwise.
- Context changes never execute a command. If the entered prefix becomes a
  complete command only because context changed, pending state cancels instead.
- Focused dialogs, palettes, the Table Editor, and View Search own their input,
  cancel existing pending state, and do not enter the built-in `Ctrl+K` layer.
  Closing them does not restore the cancelled prefix.

#### 6.3.8 Error Handling
- Unknown commands are rejected with a warning.
- Invalid key syntax is rejected with a warning.
- Empty key lists are rejected with a warning.
- Unsupported `when` fields are rejected with a warning.
- Duplicate keys within the same command entry are rejected with a warning.
- If the entire file cannot be parsed, Sinota falls back to the built-in
  standard keymap.
- If the keymap file cannot be read or parsed, or if one or more command entries
  are rejected as invalid/conflicting during startup, Sinota MUST surface one
  startup warning in the existing Alert Box unless a higher-priority startup
  alert is already active.
- If multiple startup keymap warnings exist, the visible Alert Box message MUST
  indicate that additional warnings were suppressed.

---

## 7. Testing Model

### 7.1 Headless Tests
The editor core MUST be testable without terminal rendering by replaying command streams.

Example:
- Initialize document
- Execute: InsertText("h"), InsertText("i"), SplitBlock, InsertText("there")
- Assert blocks and cursor

### 7.2 Acceptance Tests
Command-level tests SHALL cover all acceptance criteria in:
- 20-editor-interaction.md
- 30-text-buffer.md
- 40-rendering-pipeline.md

---

## 8. Acceptance Tests

### C1 – Arrow Keys Work Always
Given:
- Any internal state
When:
- Arrow key events arrive
Then:
- They always map to movement commands

### C2 – SplitBlock Is Structural Transaction
Given:
- Cursor mid-block
When:
- Enter -> SplitBlock
Then:
- Exactly one transaction recorded
- Undo restores original block

### C3 – No Full Viewport Invalidate on Insert
Given:
- InsertText in focused block
When:
- Command executed
Then:
- invalidate includes Block(focused) but not Viewport

### C4 – OpenJournalStream Sets ViewMode
Given:
- Currently in Single Page mode
When:
- OpenJournalStream executed
Then:
- ViewMode changes to JournalStream
- anchor_date is set to today
- Cursor placed in today's journal first block

### C5 – ToggleJournalStream Bidirectional
Given:
- In Single Page mode on journal page 2025-12-19
When:
- ToggleJournalStream executed
Then:
- ViewMode changes to JournalStream
When:
- ToggleJournalStream executed again
Then:
- ViewMode changes back to SinglePage(2025-12-19)
- Cursor remains in same block

### C6 – JumpToPreviousDay Navigation
Given:
- In Journal Stream with multiple days loaded
- Cursor in block of 2025-12-19
When:
- JumpToPreviousDay executed
Then:
- Cursor moves to first block of 2025-12-18
- If 2025-12-18 not loaded, it is loaded first

### C7 – JumpToNextDay At Boundary
Given:
- In Journal Stream
- Cursor in newest loaded day (today)
When:
- JumpToNextDay executed
Then:
- No-op (cannot jump to future)
- Cursor stays in current position

### C8 – ExtendStreamUpward Trigger
Given:
- In Journal Stream with loaded_range starting at 2025-12-15
- Cursor approaches first block of 2025-12-15
When:
- MoveUp executed
Then:
- ExtendStreamUpward triggered automatically
- Additional days (2025-12-08 to 2025-12-14) loaded
- Cursor moves normally

### C9 – JumpToJournalDate Loads Range
Given:
- In Journal Stream with only recent week loaded
When:
- JumpToJournalDate(2025-11-01) executed
Then:
- 2025-11-01 (and surrounding days) loaded into stream
- Cursor placed in first block of 2025-11-01
- loaded_range updated to include new date

### C10 – Journal Stream Commands in Single Page Mode
Given:
- In Single Page mode (not journal)
When:
- JumpToPreviousDay executed
Then:
- No-op OR switches to Journal Stream first (implementation choice)
- Command MUST NOT crash or corrupt state

### C11 – Rename Conflict Blocks Confirm
Given:
- Page `Alpha` exists and page `Beta` exists
- User opens rename dialog for `Alpha`
When:
- User enters `Beta`
Then:
- Confirm action is disabled
- Dialog remains open with localized conflict hint
- User can still cancel dialog

### C12 – Rename Rewrites Global Page-Link Targets
Given:
- Page `Old Name` exists
- Other pages contain `[[Old Name]]` and `[Ref]([[Old Name]])` in both content and property blocks
When:
- `ConfirmRenamePage { new_name: "New Name" }` executes successfully
Then:
- All affected targets are rewritten to `New Name`
- Markdown labels (e.g. `Ref`) remain unchanged
- Non-page-link text is unchanged

### C13 – Delete Uses Strategy and Is Non-Undoable
Given:
- Current page is selected
When:
- `ConfirmDeletePage` executes
Then:
- Delete strategy follows config (`system_trash_auto` default, no hard-delete fallback)
- Page is removed from memory and persistence
- `Undo` does not restore the page

### C14 – CycleTaskStatus Preserves Task Text
Given:
- Block text `TODO Plan release`
When:
- `CycleTaskStatus` executes
Then:
- Block text becomes `DOING Plan release`
- Only the leading status token changes
- Remaining text `Plan release` is unchanged

### C15 – OpenTasksOverview Enters Select Mode
Given:
- Any current view target
When:
- `OpenTasksOverview` executes
Then:
- View target is `TasksOverview`
- Mode is Select
- Selection is first task row when available, otherwise none

### C16 – TasksOverview Enter Opens Source Block
Given:
- View target is `TasksOverview` with a selected task row
When:
- `OpenTaskSourceFromSelection` executes (or Enter key in context)
Then:
- For an ordinary-page source, view target changes to
  `SinglePage(source_page_key)`
- For a journal-page source, view target changes to `JournalStream` anchored to
  the source date
- Source block is selected/focused and Edit mode is entered
- Navigation history contains a return entry to `TasksOverview`

### C17 – TasksOverview Blocks Text Editing Commands
Given:
- View target is `TasksOverview`
When:
- `InsertText`, `SplitBlock`, `DeleteBackward`, `DeleteForward`, or word-delete commands execute
Then:
- Command result is unchanged/no-op and document text is not mutated

### C18 – DeleteSelectionSubtree Undo/Redo Is Symmetric
Given:
- Select mode with block `B` selected and `B` has descendants
When:
- `DeleteSelectionSubtree`, then `Undo`, then `Redo`
Then:
- Undo restores `B` and all deleted descendants at original positions
- Redo removes the same set again
- No extra blocks are deleted or restored

### C19 – Delete Undo Restores Root Ownership
Given:
- Page `P` contains root block `R`
When:
- `DeleteSelectionSubtree` removes `R`, then `Undo`
Then:
- `R` is again addressable as a root of page `P`
- Subsequent page-local commands can target `R` without ownership lookup failure

### C20 – Undo And Redo Of A Group Move Ignore The Selection
Given:
- Several sibling blocks were selected and moved with `MoveSelectionUp` or
  `MoveSelectionDown`
When:
- The cursor moves to another block, or other blocks are selected, before `Undo`,
  `Redo` or both
Then:
- `Undo` restores the order before the move and `Redo` the order after it, also when
  both are repeated
- No other block moves

### C21 – Redo After Emptying A Page Restores Later Text
Given:
- All blocks of a page were deleted or cut, and text was typed in the empty replacement
  block
When:
- All steps are undone, then redone
Then:
- Undo restores the page before the deletion, without a replacement block
- Redo restores the replacement block with its former ID and the typed text

### C22 – A Copied Block Reference Survives Undo And Redo
Given:
- A block was deleted, cut or pasted, and `CopyBlockReference` made its ID permanent while
  the block existed
When:
- Undo and Redo remove the block and restore it again
Then:
- The block still has its permanent ID, and saving writes its `id::` line

### C23 – Undo And Redo Keep Links Rewritten By A Rename
Given:
- A block with `[[Old Name]]` was edited, split, merged, moved or deleted
When:
- Page `Old Name` is renamed to `New Name`, before `Undo` or between `Undo` and `Redo`
Then:
- `Undo` and `Redo` restore the texts before and after the edit with `[[New Name]]`, also
  when repeated and after several renames
- The cursor they restore is at its former place in the text

---

## 9. View Mode Context for Commands

### 9.1 Mode-Dependent Behavior

Some navigation commands behave differently based on ViewMode:

| Command | Single Page | Journal Stream |
|---------|-------------|----------------|
| MoveUp at first block | No-op | Cross to previous day |
| MoveDown at last block | No-op | Cross to next day |
| JumpToPreviousDay | No-op or toggle stream | Jump within stream |
| JumpToNextDay | No-op or toggle stream | Jump within stream |
| DocumentHome | First block of page | First block of newest loaded day |
| DocumentEnd | Last block of page | Last block of oldest loaded day |
| SelectPageUp | Approx. one viewport up | Approx. one viewport up across stream rows |
| SelectPageDown | Approx. one viewport down | Approx. one viewport down across stream rows |

Tasks Overview command constraints:
- Allowed: navigation/select commands, `CycleTaskStatus`, `OpenTaskSourceFromSelection`,
  `OpenActionableTarget`, `OpenActionableTargetInReferencePane`, history
  navigation commands, `OpenTasksOverview`, and the grouping/completed-toggle
  and dedicated due/priority source-edit commands of `spec/180-task-cockpit.md`.
- Disallowed (must be no-op): direct text-edit and structural mutation commands.
  Due/priority commands are dedicated transactional source edits, not virtual
  text-editing commands.

Backlinks-section command constraints (while selection is on rendered backlinks rows):
- Allowed: navigation/select commands, `CycleTaskStatus`, `OpenFirstLink`,
  `OpenLinkAtIndex`, `OpenActionableTarget`,
  `OpenActionableTargetInReferencePane`, Enter source-block jump behavior, and
  history navigation.
- `FollowLink` is not allowed here; it is an Edit-mode cursor command (§3.7).
- Disallowed (must be no-op): direct text-edit and structural mutation commands.
- Enter source-block jump behavior does not force Edit mode; it uses normal view-target switching mode rules.

### 9.2 Mode Transitions

Commands that may trigger mode transitions:
- `OpenJournalStream` — Always sets JournalStream mode
- `ToggleJournalStream` — Toggles between modes
- `OpenPage(non-journal)` — Exits JournalStream, enters SinglePage

Commands that preserve current mode:
- All editing commands
- All navigation commands (except as noted)
- Undo/Redo

---

## 10. Open Questions (Explicitly Deferred)
- Command parameterization for “move by word”, etc.
- Macro recording
- Gesture/swipe support for day navigation on touch devices
- Keyboard shortcut for JumpToJournalDate with date picker

---

## End of Spec
