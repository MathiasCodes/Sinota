# Page Link Auto-Complete

## Depends on
  - 20-editor-interaction.md (edit-mode input flow)
  - 40-rendering-pipeline.md (overlay rendering in viewport)
  - 50-command-model.md (command/input handling)
  - 65-link-navigation.md (page link semantics)

---

## 1. Goals & Non-Goals

### Goals
- Page link auto-complete while typing `[[...` in Edit mode
- Inline popup under cursor with fast, case-insensitive substring matching
- Predictable insertion that completes to `[[Page Title]] ` (with trailing space)
- Support creation of virtual pages (no file creation on insert)
- Always exclude journal pages from suggestions
- Include page aliases (`alias::`) as additional suggestion entries

### Non-Goals
- Select mode auto-complete
- Block reference or HTTP auto-complete
- Fuzzy matching, regex, or ranking by usage
- Full localization coverage beyond currently translated UI labels
- File creation on insert
- Journal page suggestions

---

## 2. Trigger & Activation

### 2.1 When the Popup Opens
- **Mode requirement:** Edit mode only.
- **Trigger:** When the user types the second `[` so the text becomes `[[`.
- **Input-only:** Cursor movement into existing `[[...]]` never opens the popup.
- **Selection rule:** If a character selection is active, typing `[` wraps the selection and does **not** open the popup.
- The popup stays active while the cursor remains **inside an active page-link entry**.

### 2.2 Active Page-Link Entry
The popup is tied to the **closest unclosed `[[`** to the left of the cursor.
- Find the nearest `[[` before the cursor with no `]]` between that `[[` and the cursor.
- The **query** is the text between `[[` and the cursor.
- If the cursor leaves this span (moves before the `[[` or after a closing `]]`), the popup closes.

### 2.3 Query States
- **Empty query:** Show a single line with the text `Search for page`.
- **Non-empty query:** Show a suggestion list.

---

## 3. Data Source & Matching

### 3.1 Page Source
- Use the in-memory page index (page keys/titles) for fast lookup.
- Compose suggestions from unified page candidates:
  - Existing pages (real page entries)
  - Virtual page targets from the link index (backlink-tracked `[[...]]` targets without real page entries)
- Virtual page suggestions should use first-seen link text casing for display
  (for example `[[Beispiel]]` renders as `Beispiel` in suggestions).
- Include alias values from `alias::` properties on normal pages.
- Exclude virtual targets that already exist as real pages.
- Exclude virtual targets whose only backlink source is the block currently being edited (the block containing the active `[[` entry). Such a target exists solely because of the link being typed, not as an independently-referenced virtual page.
- Exclude journal pages entirely from the suggestion pool.
- No file-system scanning during suggestions.
- Virtual candidates are lookup-only and must not create/rename/delete persisted pages by themselves.

### 3.2 Matching (Case-Insensitive Substring)
- Matching is performed against both page title and aliases (no regex, no fuzzy).
- Comparison is case-insensitive using canonicalized lookup keys.
- Alias values are split by comma and trimmed for lookup only.
- Example: query `pro` matches `Project Notes` and alias `Pro`.
- Suggestion entries may contain both page titles and alias values.

### 3.3 Exact Match
- An **exact match** is case-insensitive equality between query and page title or alias.
- Used to decide whether to show the "Create new page" entry.

---

## 4. Sorting & List Composition

### 4.1 Sorting Rules (Encapsulated)
Sorting must be encapsulated in a single helper so future tuning is localized.

**Primary:**
1. Exact title/alias matches
2. Titles/aliases that **start with** the query (case-insensitive)
3. Titles/aliases that **contain** the query (case-insensitive)

**Secondary:**
- Same tier: `Existing` candidates sort before `Virtual` candidates.
- Alphabetical order by title (case-insensitive, stable)
- If multiple pages share a matching alias, keep deterministic order and show status-bar warning

### 4.2 "Create new page" Entry
- If query is non-empty **and** no exact match exists, the **last entry** is:
  - localized label from i18n key `dialogs.autocomplete.create_new_page`
- Selecting this entry inserts the query as-is (no canonicalization).
- This does not create a file; it only inserts a link to a virtual page.

### 4.3 Alias Entry Styling
- Suggestion entries that are alias values (not page titles) are rendered in *italic*.
- Page-title entries keep normal text style.

### 4.4 Visual Separator Above "Create new page"
- If the list contains at least one normal suggestion **and** a `Create new page` entry,
  render a separator line directly above the create entry.
- If `Create new page` is the only list entry, no separator line is rendered.
- The separator line is decorative and is **not selectable**.

---

## 5. Selection & Keyboard Behavior

### 5.1 Default Selection
- When the list is shown, the **first entry is always selected**.
- On every query change, selection resets to the first entry.
- Non-selectable separator lines are always skipped.

### 5.2 Navigation
- `Up/Down` moves selection within the list.
- Selection wraps at list bounds:
  - `Up` on first entry selects the last entry.
  - `Down` on last entry selects the first entry.

### 5.3 Accept / Close
- **Enter:**
  - If a list entry is selected, accept it and insert the link.
  - If the query is empty (placeholder only), close popup and allow normal Enter behavior.
- **Esc:** close popup, no insertion.
- **`]`:** close popup immediately after inserting `]`; no auto-insert of the second `]`.
- **Backspace with empty query:** close popup once the cursor leaves the `[[` span.

---

## 6. Insertion Behavior

### 6.1 Insert Existing Suggestion
- Replace the active entry **query span** (between `[[` and the cursor) with:
  - `<Selected Suggestion Text>` (page title or alias)
- If a closing `]]` is not present immediately after the cursor, insert `]]`.
- Place the cursor **after** the closing `]]` (no trailing space).

### 6.2 Insert New Page (Create Entry)
- Replace the active entry **query span** (between `[[` and the cursor) with:
  - `<Query As Typed>`
- If a closing `]]` is not present immediately after the cursor, insert `]]`.
- Place the cursor **after** the closing `]]` (no trailing space).

---

## 7. Popup Layout

- The popup is rendered **below the cursor**.
- The list height uses the **remaining vertical space** up to the separator line above the status bar.
- If there is no vertical space, the popup renders nothing (state remains active).
- If the popup overlaps a visible inline image, redraw correctness follows `spec/102-inline-image-overlay-redraw.md`.

---

## 8. Acceptance Tests

### A1 — Opens on `[[`
Given: Edit mode and user types `[[`
Then: Popup opens and shows `Search for page`

### A2 — Empty Query Placeholder
Given: Query empty
Then: Popup shows only `Search for page` and no selection list

### A3 — Case-Insensitive Substring Matching
Given: Pages `Project Notes`, `My Proposal`, `Daily`
When: Query `pro`
Then: Suggestions include `Project Notes` and `My Proposal`, exclude `Daily`

### A4 — Sorting
Given: Query `pro` and pages `Project`, `Approach`, `My Proposal`
Then: `Project` (prefix) appears before `Approach` and `My Proposal` (contains)
And: Within each group, alphabetical order applies

### A4b — Alias Suggestions Included
Given: Page `Project Notes` has `alias:: PN, Project`
When: Query `pn`
Then: Alias `PN` appears in suggestions
And: `Project Notes` may also appear as page-title suggestion
And: Alias entries are rendered in italic

### A4c — Alias Conflict Warning
Given: Two pages share alias `Alpha`
When: Query `alpha`
Then: Suggestions remain deterministic
And: Status bar warning is shown for ambiguous alias

### A4d — Virtual Candidate Visibility
Given: A page contains a link `[[Virtual Target]]` and no real page `Virtual Target` exists
When: Query `virtual`
Then: Suggestions include `Virtual Target` as a selectable entry

### A4e — Existing Before Virtual on Tier Tie
Given: Existing page `Shared Team` and virtual target `shared copy`
When: Query `shared`
Then: `Shared Team` appears before `shared copy`

### A5 — Create New Entry
Given: Query `Alpha` with no exact match
Then: Last selectable entry is localized `Create new page`
And: If other suggestions exist, a separator line is rendered above this entry
And: The separator line cannot be selected by keyboard navigation
When: User presses Enter
Then: Insert `[[Alpha]]`

### A6 — Accept Existing Suggestion
Given: Query `proj` and page `Project Notes`
When: User presses Enter
Then: Insert `[[<selected suggestion>]]` and cursor is after the closing `]]`

### A7 — Close on `]`
Given: Popup active
When: User types `]`
Then: Popup closes and no automatic second `]` is inserted

### A8 — Excludes Journals
Given: Journal page `2026-01-08`
When: Query `2026`
Then: Journal page is not in suggestions
And: virtual journal targets (e.g. `[[2026-01-08]]` with no page entry) are also excluded

### A9 — Reset Selection on Query Change
Given: List visible and user moves selection
When: User types another character
Then: Selection resets to first entry

### A9b — Wrap Navigation
Given: List visible and first entry selected
When: User presses `Up`
Then: Last selectable entry becomes selected
And: pressing `Down` from last selectable entry selects first entry

### A10 — No Open on Cursor Move
Given: An existing `[[Page]]` link in text
When: User moves the cursor into the link without typing
Then: Popup does not open

### A11 — No Open with Active Selection
Given: A character selection in Edit mode
When: User types `[` (even if the text becomes `[[`)
Then: Popup does not open

### A12 — Virtual Candidate Guardrail
Given: Suggestions include both existing and virtual candidates
Then: Existing candidates are ranked before virtual candidates in same-tier ties
And: accepting a virtual candidate only inserts `[[...]]` text
And: no page file is created/renamed/deleted as a side effect

---

## End of Spec
