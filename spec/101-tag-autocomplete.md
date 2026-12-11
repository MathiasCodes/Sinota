# Tag Autocomplete

## Depends on
  - 20-editor-interaction.md (edit-mode input flow)
  - 40-rendering-pipeline.md (inline popup rendering in viewport)
  - 50-command-model.md (command/input handling)
  - 60-content-formatting.md (tag syntax and highlight precedence)
  - 98-internationalization.md (popup labels)

---

## 1. Goals & Non-Goals

### Goals
- Tag auto-complete while typing `#...` in Edit mode
- Inline popup under the cursor with fast, case-insensitive matching against existing block tags
- Predictable insertion that completes to `#tag` without trailing whitespace
- Support Unicode tag text, including umlauts and other non-ASCII letters/digits
- Reuse the existing in-memory tag index for fast suggestions
- Provide a localized `New tag` row when no known tags match

### Non-Goals
- Select-mode autocomplete
- Automatic navigation to `tag:<...>` targets while typing
- Fuzzy matching, regex, or usage-based ranking
- Creating or persisting tags outside ordinary text insertion
- File-system scanning during suggestion generation

---

## 2. Trigger & Activation

### 2.1 When the Popup Opens
- **Mode requirement:** Edit mode only.
- **Trigger:** When the user types `#` at a valid tag-start position.
- **Valid tag-start positions:**
  - Block start
  - Immediately after whitespace
- **Input-only:** Cursor movement into existing `#...` text never opens the popup.
- **Selection rule:** If a character selection is active, typing `#` does **not** open the popup.
- Typing `#` after non-whitespace text does **not** open the popup.
- The popup stays active while the cursor remains inside an active tag entry.

### 2.2 Active Tag Entry
- The popup is tied to the closest active tag entry to the left of the cursor.
- An active tag entry:
  - begins with `#`,
  - starts at block start or immediately after whitespace,
  - has no terminating boundary between that `#` and the cursor.
- The **query** is the text between `#` and the cursor.
- If the cursor leaves this span, the popup closes.

### 2.3 Query States
- **Empty query:** Show the known-tag suggestion list, limited by available viewport height.
- **Non-empty query with matches:** Show the filtered suggestion list.
- **Non-empty query with no matches:** Show a single localized add-new-tag entry using i18n key `dialogs.autocomplete.new_tag`.

---

## 3. Data Source & Matching

### 3.1 Tag Source
- Use the in-memory tag index for fast lookup.
- Suggestion source is the set of existing inline block tags already present in the document-backed in-memory tag index.
- Each suggestion uses the stored display-form spelling for that canonical tag
  key.
- Page-property values such as `tags:: ...` are not suggestion entries for this popup.
- Suggestions are lookup-only and must not mutate the index by themselves.
- No file-system scanning during suggestions.

### 3.2 Matching
- Matching is case-insensitive against canonical tag keys.
- Matching tiers:
  1. Exact match
  2. Prefix match
- Ties within the same tier sort alphabetically by canonical tag key.
- When multiple visible casing variants have existed for the same canonical tag,
  the suggestion text uses the first-seen stored display form.

### 3.3 Exact Match
- An **exact match** is case-insensitive equality between the query and a known canonical tag key.
- Exact-match detection affects selection order only.
- Even with an exact match, ordinary typing remains allowed; selecting a suggestion only replaces the active query span.

---

## 4. Selection & Keyboard Behavior

### 4.1 Default Selection
- When the list is shown, the first selectable entry is selected.
- On every query change, selection resets to the first selectable entry.

### 4.2 Navigation
- `Up/Down` moves selection within the list.
- Selection wraps at list bounds.

### 4.3 Accept / Close
- **Enter:** Accept selected entry and insert it into the active tag span.
- **Esc:** Close popup, no insertion.
- **Space:** Close popup after inserting the space normally.
- **Backspace:** Refresh query; if the cursor leaves the active tag span, close popup.
- **Second `#`:** Close popup immediately after inserting `#`; this preserves ordinary typing and allows highlight syntax to continue.
- Any cursor movement outside the active tag span closes the popup.

---

## 5. Insertion Behavior

### 5.1 Insert Existing Suggestion
- Replace the active entry query span (between `#` and the cursor) with:
  - `<Selected Suggestion Text>`
- `<Selected Suggestion Text>` is the stored display-form spelling for the
  selected canonical tag key.
- Preserve the leading `#`.
- Place the cursor immediately after the inserted tag text.
- Do **not** insert trailing whitespace automatically.

### 5.2 Insert `New tag`
- Replace the active entry query span (between `#` and the cursor) with:
  - `<Query As Typed>`
- Preserve the leading `#`.
- Place the cursor immediately after the inserted tag text.
- Do **not** insert trailing whitespace automatically.

---

## 6. Popup Layout

- The popup is rendered below the cursor.
- The list height uses the remaining vertical space up to the separator line above the status bar.
- If there is no vertical space, the popup renders nothing while state remains active.
- The popup reuses the existing inline autocomplete visual treatment.
- If the popup overlaps a visible inline image, redraw correctness follows `spec/102-inline-image-overlay-redraw.md`.

---

## 7. Unicode & Boundaries

### 7.1 Allowed Tag Body Characters
- Allowed tag-body characters:
  - Unicode letters
  - Unicode digits
  - `_`
  - `-`
- This includes ASCII, umlauts, accented Latin characters, and non-Latin scripts.

### 7.2 Boundary Rules
- A tag starts only when `#` is typed:
  - at block start, or
  - immediately after whitespace.
- A tag ends at the first character that is not an allowed tag-body character.

---

## 8. Highlight Coexistence

- Highlight syntax `#text#` remains valid and has precedence once a valid closing `#` is present.
- Text between two `#` characters is recognized as a highlight **only** when:
  - a non-whitespace character appears immediately after the opening `#`, and
  - a non-whitespace character appears immediately before the closing `#`.
- Typing the second `#` while tag autocomplete is active closes the popup immediately and allows normal text insertion to proceed.

---

## 9. Internationalization

- All user-visible popup strings must use rust-i18n keys.
- Required keys:
  - `dialogs.autocomplete.new_tag`
- Existing page-link autocomplete keys remain unchanged.

---

## 10. Acceptance Tests

### A1 — Opens On `#` After Whitespace
Given: Edit mode and user types `#` after a space
Then: Popup opens and shows known tags

### A2 — Opens On `#` At Block Start
Given: Edit mode and cursor is at block start
When: User types `#`
Then: Popup opens and shows known tags

### A3 — Does Not Open Mid-Word
Given: Edit mode and text `abc|`
When: User types `#`
Then: Popup does not open

### A4 — No Open On Cursor Move
Given: Existing text contains `#project`
When: User moves the cursor into the tag without typing
Then: Popup does not open

### A5 — No Open With Active Selection
Given: A character selection in Edit mode
When: User types `#`
Then: Popup does not open

### A6 — Unicode Query Support
Given: Known tags `für`, `überblick`, `日本語`
When: Query is `ü`
Then: Suggestions include `für` and `überblick` as applicable

### A7 — Exact / Prefix Sorting
Given: Known tags `pro`, `project`, `proto`
When: Query is `pro`
Then: `pro` appears before `project`, and prefix matches are sorted alphabetically within their tier

### A8 — Insert Existing Tag
Given: Popup active with query `pro` and selected suggestion `project`
When: User presses Enter
Then: Text becomes `#project` and cursor is after `t`

### A9 — `New tag` Fallback
Given: Popup active with query `novel` and no known matching tag
Then: Popup shows localized add-new-tag action text
When: User presses Enter
Then: Text becomes `#novel`

### A10 — Close On Second `#`
Given: Popup active after typing `#tag`
When: User types another `#`
Then: Popup closes and the second `#` is inserted normally

### A11 — Highlight Whitespace Guard
Given: Text `# hi#` or `#hi #`
When: Inline parsing runs
Then: The text is not parsed as highlight

### A12 — Close On Leaving Span
Given: Popup active in an unfinished `#tag`
When: Cursor moves outside the tag span
Then: Popup closes

---

## End of Spec
