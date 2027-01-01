# QuickOpen Content Search

## Depends on
  - `spec/20-editor-interaction.md` (QuickOpen §10)
  - `spec/50-command-model.md` (Command execution)
  - `spec/60-content-formatting.md` (Block content)

---

## 1. Goals & Non-Goals

### 1.1 Goals
- Search in page names (prefix and substring matching)
- Search in page aliases from `alias::` properties (prefix and substring matching)
- Discover page tags from `tags::` properties without requiring the explicit `property:` query prefix
- Search in block contents (substring matching)
- Display both page name matches and block content matches in a unified scrollable list
- Include journal pages in search results
- Navigate to journal pages via Journal Stream (jump to date)
- Provide context preview for block matches (showing surrounding text)
- Maintain fast, responsive search experience (< 100ms for typical queries)

### 1.2 Non-Goals
- Local search within current page (separate future initiative)
- Regex or fuzzy matching
- Case-sensitive search toggle
- Search history or saved searches beyond the empty-query recent-target list defined in this spec
- Advanced query syntax (AND/OR/NOT operators)
- Search in page properties or metadata beyond the explicit exceptions in this spec:
  `alias::` for page-result lookup and `tags::` for page-tag value discovery

---

## 2. Terminology

### 2.1 Search Result Types
- **Pinned Page:** A user-pinned normal page shown ahead of recent targets when the query is empty
- **Recent Target:** A previously activated Quick Open target shown when the query is empty
- **Page Match:** A page whose name matches the search query (prefix or substring)
- **Alias Match:** A page whose `alias::` value matches the search query (exact/prefix/substring)
- **Virtual Namespace Target Match:** A virtual namespace page target (for example `project`)
- **Virtual Tag Target Match:** A virtual tag page target (for example `tag:meeting`)
- **Page Tag Value Match:** A `tags::` page-property value that opens the
  existing `property:tags/<value>` browse target
- **Block Match:** A block whose text content contains the search query
- **Journal Page Match:** A journal page whose date matches the search query
- **Hybrid Results:** Combined display of page, journal, and block matches

### 2.2 Result Ranking
Results are ranked by relevance:
1. **Tier 0:** Exact page-name or exact alias match
2. **Tier 1:** Prefix page-name or prefix alias match
3. **Tier 2:** Substring page-name or substring alias match
4. **Tier 3:** Virtual tag target match
5. **Tier 4:** Page tag value match
6. **Tier 5:** Exact word match in block content (query matches word boundary)
7. **Tier 6:** Substring match in block content

---

## 3. User Interface

### 3.1 Dialog Size (Fixed)

Quick Open is a **palette overlay** and follows the shared palette/dialog
conventions from `spec/20-editor-interaction.md` §11.4.

**Vertical Size (Height):**
- **Fixed:** 80% of terminal height
- **Minimum:** 15 lines (fallback for very small terminals)

**Horizontal Size (Width):**
- **Fixed:** 80% of terminal width
- **Minimum:** 60 characters (fallback for very small terminals)

**Example:**

Fixed size dialog (80% x 80%) with scrollable unified list:
```
┌─ Search ──────────────────────────────────────────┐  ← 80% width
│ navigation█                                       │  ← Cursor visible
├───────────────────────────────────────────────────┤
│ PAGES (5)                                         │
│ > Navigation History                              │
│   Navigation Basics                               │
│   Navigation Guide                                │
│   Navigation API                                  │
│   Navigation Tests                                │
│                                                   │
│ BLOCKS (47)                                       │
│ Architecture                                      │  ← Page header (italic)
│ • Implements browser-like navigation with history │
│   tracking and forward/backward commands          │
│                                                   │
│ README                                            │  ← Page header (italic)
│ • Use Alt+Left/Alt+Right navigation keys to move  │
│   through your browsing history                   │
│                                                   │
│ 2024-01-15                                        │  ← Journal date (italic)
│ • Today I implemented the navigation feature that │
│   allows users to browse their knowledge base     │
│                                                   │ ▲
│ ▼ 44 more blocks (↓ to scroll)                   │ █
│                                                   │ ▼
└───────────────────────────────────────────────────┘
     ↑ 80% height
```

### 3.2 Input Field

**Title:** "Search" (localized: "Suche" in German)

**Cursor:** Visible cursor at current input position (rendered as `█`)

**Placeholder:** None (input field always shows current text)

**Editing behavior:**
- The Quick Open query field uses the shared single-line text-input component
  from `spec/20-editor-interaction.md` §11.4.
- The user may move the query cursor via `Left` / `Right` and `Home` / `End`,
  insert text at the cursor position, and use `Backspace` / `Delete` with
  ordinary single-line input semantics.

### 3.3 Display Format

**Page Results:**
- Display name only
- Sorted alphabetically within tier
- Includes journal pages (formatted as date, e.g., "2024-01-15")

**Block Results:**
- Grouped by page with page header (italic style)
- Page header: Page title (for normal pages) or journal date (for journal pages)
- Main results list shows a single-line block preview only
- Selected block result additionally shows extended context in a dedicated detail area below the list
- Search term highlighted when the terminal/theme supports it

### 3.4 Unified Scrollable List

**Structure:**
- All results (pages, inline tag targets, page tag values, synthetic create row,
  and blocks) appear in one scrollable visual list
- Grouped by type with section headers
- Section headers are not selectable
- The scrollable list uses stable single-line selectable rows
- When the current selection is a block result, an additional non-scrollable detail panel below the list shows more context for that block
- The block-detail panel should be noticeably larger than the initial compact version; current target height is about 10 lines when space permits

**Scrolling Behavior:**
- Arrow keys (↑/↓) navigate through all results
- Selection skips section headers
- Scrolling is based on rendered visual rows, not only on raw result indices
- Section headers and the synthetic create row participate in viewport layout and must stay synchronized with selection visibility
- When moving selection by `↑` / `↓`, the selected row must already be visible as soon as it becomes reachable; advancing "past the end" to reveal hidden rows is not allowed
- Scrollbar on right side shows scroll position
- When more results exist than can be displayed:
  - **Bottom indicator:** `▼ N more below (↓ to scroll)` (when not at end)
- Selection clamps at the boundaries:
  - `↑` on the first selectable row keeps the first row selected
  - `↓` on the last selectable row keeps the last row selected
- Smooth scrolling: One line at a time

**Section Headers:**
- **PINNED:** Shows count: `PINNED (N)` and appears before `RECENT` when pinned pages exist
- **PAGES:** Shows count: `PAGES (N)`
- **TAGS:** Shows count: `TAGS (N)` and appears between `PAGES` and `BLOCKS` when matching virtual tag targets exist
- **PAGE TAGS:** Shows count: `PAGE TAGS (N)` and appears after `TAGS`
  and before `CREATE`/`BLOCKS` when matching `tags::` page-property values
  exist for an ordinary non-empty query
- **CREATE:** A localized create-new row appears after `Pages`/`Tags` results and before `Blocks` whenever the trimmed non-empty query is not an exact existing page-name match
- **BLOCKS:** Shows count: `BLOCKS (N)`
- **Page Headers (within BLOCKS):** Page title or journal date (italic style)
  - Not selectable
  - Groups blocks from the same page together
  - Separated by blank lines between page groups

**Scrollbar:**
- Rendered on right edge of results area
- Uses the standard overlay scrollbar rendering with viewport-aware thumb placement
- Shows current scroll position and total scrollable area
- The thumb reaches the bottom end of the track as soon as the last visual result row is visible within the viewport

---

## 4. Search Behavior

### 4.1 Query Processing
1. Trim whitespace from query
2. Convert to lowercase for case-insensitive matching
2a. Fold quotation marks: `"`, `„`, `“` and `”` match each other, and `'`,
   `‚`, `‘` and `’` match each other. Folding applies equally to the query
   and to page names, aliases and block text in §4.3 and §4.7. It does not
   change the create-new offer (§4.6), tag matching (§4.4) or page tag value
   matching (§4.5).
3. **If query is empty:**
   - Show all persisted pinned pages first in a dedicated `Pinned` section
   - Show up to 10 entries from the persisted Quick Open recent-target history
   - Exclude pinned pages from the `Recent` section so the same normal page is never shown twice in the empty-query view
   - Sort entries by most recent activation first
   - Do not show block-content results
   - Do not synthesize a create-new-page result
4. **If query is non-empty:**
   - Show page matches first
   - Show matching virtual tag targets in a dedicated `Tags` section before block results
   - Show matching page `tags::` property values in a dedicated `Page Tags`
     section before the create row and block results
   - Show a create-new-page row whenever the trimmed query does not exactly match an existing page name
   - Show block-content results after pages, tags, page tags, and the optional create row

### 4.2 Empty-Query Recent-Target History
Quick Open maintains a separate recent-target history for empty-query behavior.

**History semantics:**
- The recent-target history is distinct from browser-like back/forward navigation history.
- The recent-target history is persisted per workspace.
- The recent-target history lives in the workspace-local UI-state file
  `.sinota/ui_state.toml`.
- Entries are deduplicated by target identity.
- Re-activating an existing target moves it to the front.
- The persisted history may store more than 10 entries, but Quick Open shows at most 10.
- Recommended persisted capacity: 50 entries.
- Pinned pages are stored separately from recent-target history and preserve their own order.
- Missing or unreadable recent-target state falls back to an empty recent list
  for that workspace without affecting pinned-page state or workspace startup.

**Included target kinds:**
- Normal pages
- `TasksOverview`
- Virtual tag targets
- Virtual namespace targets
- Virtual property key targets (`PropertyKeyTarget`)
- Virtual property value targets (`PropertyValueTarget`), including the
  `property:tags/<canonical-value>` target opened from a `PageTagValue` result

**Excluded target kinds:**
- Journal pages
- Block search results as standalone history entries
- Pinned pages are not recorded as a separate recent-target kind; pinning only applies to normal non-journal pages
- `PageTagValue` is a non-empty-query result family, not a separate recent-target
  kind; activating it records the resulting `PropertyValueTarget`

### 4.2.1 Empty-Query Pinned Pages
- Quick Open persists a workspace-local ordered list of pinned normal pages
- The pinned-page list lives in the workspace-local UI-state file
  `.sinota/ui_state.toml`
- Pinned pages appear before recent targets in a dedicated `Pinned` section when the query is empty
- If a pinned page also exists in recent-target history, it is shown only in the `Pinned` section
- Pinning a page that is already pinned is a no-op
- Unpinning a page removes it from the pinned list but does not remove it from recent-target history
- Pinned pages preserve explicit user order rather than being auto-sorted alphabetically
- While a pinned page row is selected, the user can move it up or down within the pinned list
- Journal pages, virtual targets, create rows, and block matches cannot be pinned
- Recommended persisted capacity: 50 pinned pages
- Pinning, unpinning, and reordering must persist the updated pinned-page list
  as part of the same successful UI-state update so the latest order survives
  restart and workspace switching
- When a workspace is opened successfully at startup or after `SwitchWorkspace`,
  Quick Open restores that workspace's pinned-page list from the workspace-local
  UI-state file before the overlay is first shown
- Missing pinned-page state falls back to an empty pinned list for that
  workspace
- If the pinned-page section is unreadable, Sinota falls back to an empty
  pinned list for that workspace without affecting recent-target restoration or
  workspace startup
- Invalid pinned entries that no longer resolve to pinnable normal pages are
  ignored during restore instead of aborting the whole pinned-page list

**Type fidelity:**
- Recent-target entries must preserve the original target kind.
- Virtual targets must be restored as the same virtual target type when reopened.
- Reducing virtual targets to normal page-name semantics or ordinary `PageKey` semantics is not allowed.

### 4.3 Page Matching
- Match against display name and aliases (canonicalized)
- Alias source: `alias::` properties on normal pages, split by comma and trimmed for lookup
- Include virtual namespace targets when link-index context is available
- **Tier 0:** Exact match (display name or alias)
- **Tier 1:** Prefix match (display name or alias)
- **Tier 2:** Substring match (display name or alias)
- **Include journal pages**. The date of a journal day matches in both forms,
  `YYYY-MM-DD` and `YYYY_MM_DD`, whatever `journal_title_template` is: `2024-01` is a
  prefix match and `2024-01-15` an exact match. This also holds for a day that is only
  linked and has no page yet.
- Exclude default page
- Exclude journal page properties as alias source
- Sort alphabetically within tier. For a query that is a date, the journal day comes first.
- If multiple pages match in the same tier, tie-break by alphabetical display name
- Ambiguous alias/name collisions show status-bar warning, results remain deterministic

### 4.4 Tag Target Matching
- Matching virtual tag targets are rendered separately from ordinary page results
- A virtual tag target match is any `tag:<canonical-tag>` result returned by the page-query resolver
- Matching is still case-insensitive and uses the existing canonical tag-target resolution rules
- Tag targets appear in their own `Tags` section between `Pages` and `Blocks`
- Tag targets outrank all block-content matches, regardless of page/block tier
- Sort tag targets alphabetically by display name within the `Tags` section

### 4.5 Page Tag Value Matching
- Matching page tag values are rendered separately from virtual tag targets and
  ordinary property results.
- A page tag value match is any `tags::` value on a normal page whose canonical
  value matches the ordinary Quick Open query by exact, prefix, or substring
  matching.
- Journal page `tags::` values are excluded from page tag value discovery,
  matching the existing property browse index scope.
- Matching is case-insensitive and uses the existing property-value
  canonicalization rules for `tags::`.
- Page tag values appear in their own `Page Tags` section after `Tags` and
  before `Create`/`Blocks`.
- Page tag values open the existing virtual property value target
  `property:tags/<canonical-value>`.
- Page tag values do not create or resolve `tag:<value>` targets and do not
  alter inline block-tag semantics.
- Page tag value rows should display the best known human-facing value spelling
  when available, while preserving the canonical value for navigation.
- Sort page tag values by tier first (exact, prefix, substring), then
  alphabetically by canonical value.
- Page tag values are discoverable from ordinary non-empty queries. Explicit
  `property:` queries continue to use the existing `PROPERTIES` section.

### 4.6 Create-New Offer
- For any trimmed non-empty query, Quick Open offers creating a new page unless the query exactly matches an existing page name
- "Exact existing page-name match" compares against the existing page display name canonically, not against aliases and not against virtual targets
- The create row is selectable
- The create row uses the trimmed query text as the page title
- A query that is a valid date (`YYYY-MM-DD` or `YYYY_MM_DD`) means the journal day, as in
  links (`spec/65-link-navigation.md` §2.1). The row is offered exactly if that day has no
  page, also if a normal page of that name exists, and it creates the journal day. Quick
  Open never creates a normal page with a date as its name.
- The create row may coexist with page, tag, page-tag, namespace, alias,
  journal, or block matches

### 4.7 Block Matching
- Search in all blocks across all pages
- Case-insensitive substring matching
- Exclude empty blocks
- **Include blocks in journal pages**
- Exclude blocks in default page

### 4.8 Block Text Display
1. The main results list displays a compact single-line preview for each block match
2. The detail panel shows extended content for the currently selected block result and should use the available panel height as well as possible
3. The detail panel may wrap text naturally inside its own area
4. Search term highlighted within the preview/detail text (if terminal supports it);
   with quote folding (§4.1), the highlight covers the original characters,
   whose UTF-8 length may differ from the query's

---

## 5. Navigation Behavior

### 5.1 Selecting Results
- Arrow keys navigate through all selectable results (recent targets, pages,
  tags, page tags, create row, blocks)
- Selection skips section headers and non-selectable block page-header rows
- Selection does not wrap at list boundaries
- While Quick Open is open, the status bar shows overlay-scoped action hints instead of ordinary editing hints
- Those overlay-scoped status-bar hints remain compact action hints only and do
  not include explanatory prose
- The available action hints always include `Enter` (open selected result) and `Esc` (close Quick Open)
- When the current selection is a pinned page, the status bar shows `Move Up` and/or `Move Down` actions ahead of pin/unpin and generic open/close hints whenever movement in that direction is possible
- When the current selection resolves to a pinnable normal page that is not pinned, the status bar shows a `Pin Page` action ahead of the generic open/close hints
- When the current selection resolves to an already pinned page, the status bar shows an `Unpin Page` action ahead of the generic open/close hints
- Default overlay shortcuts:
  - `Alt+p` pins the selected normal page
  - `Alt+u` unpins the selected pinned page
  - `Alt+Up` moves the selected pinned page one position upward
  - `Alt+Down` moves the selected pinned page one position downward
- Visual indicator shows selected item (cyan highlight)
- When opened with an empty query, selection starts on the first recent-target entry if one exists
- If no recent-target entries exist, no selection is active
- For non-empty queries, selection starts on the first selectable row in the unified visual list

### 5.2 Opening Page Results
- **Enter on normal page result:** Open page
  - If page exists: Navigate to page (switch to `ViewMode::SinglePage`)
  - Exact existing page-name matches continue to open the existing page
- **Enter on virtual target result:** Reopen the same target kind
- **Enter on page tag value result:** Open `property:tags/<canonical-value>` as
  a virtual property value target, listing pages with that page tag
- **Enter on create-new row:** Create a page with the trimmed query as its title; for a date
  (§4.6), create the journal day and open it like a journal page result (§5.3)
- **Enter on empty-query recent-target result:** Reopen the selected target
- **Enter on empty query with no recent-target entry:** No-op success; do not create a new page

### 5.3 Opening Journal Page Results (New)
- **Enter on journal page result:** Navigate to journal stream at date
  - Execute `OpenJournalAtDate { date }` command
  - Switch to `ViewMode::JournalStream`
  - Scroll to journal page for that date
  - Set cursor to first block of that date's page
  - Back returns to the previous view (`67-navigation-history.md` §3.1)

### 5.4 Opening Block Results
- **Enter on block result:** Navigate to page and position cursor on block
  - If block is in normal page: Switch to page, position cursor
  - If block is in journal page: Switch to journal stream, scroll to date, position cursor
  - If block is a property line of a journal page, which is not displayed: Position cursor on the first content block of that day (`20-editor-interaction.md` §2.5)
  - If any ancestor of the matched block is collapsed: Expand collapsed ancestors so the matched block is visible
  - Set editor mode to Edit
  - Position cursor at start of matched block
  - Scroll viewport to show the block

---

## 6. Implementation Architecture

### 6.1 Data Structures

**QuickOpenResult (Extended):**
```rust
pub enum QuickOpenResult {
    RecentTarget {
        // exact target identity, including virtual target kind
    },
    Page {
        display_name: String,
        page_key: PageKey,
        tier: u8,  // 0 = exact name/alias, 1 = prefix name/alias, 2 = substring name/alias
    },
    Tag {
        display_name: String,
        page_key: PageKey,
    },
    PageTagValue {
        display_name: String,
        property_value: String,
        tier: u8,  // 0 = exact value, 1 = prefix value, 2 = substring value
    },
    PropertyKey {
        display_name: String,
        property_key: String,
        tier: u8,  // 0 = exact key, 1 = prefix key, 2 = substring key
    },
    PropertyValue {
        display_name: String,
        property_key: String,
        property_value: String,
        tier: u8,  // 0 = exact value, 1 = prefix value, 2 = substring value
    },
    CreateNewPage {
        title: String,
    },
    Block {
        page_name: String,
        page_key: PageKey,
        block_id: BlockId,
        text: String,  // Full block text (without children)
        tier: u8,  // 5 = word match, 6 = substring match
    },
}
```

**QuickOpenState (Modified):**
- `results: Vec<QuickOpenResult>` (now contains both Page and Block variants)
- `selected: usize` (index into results, works across both types)
- `scroll_offset: usize` (index into the rendered visual list, not just raw results)

### 6.2 Persistence Boundary
- Quick Open recent-target history is workspace-local UI state.
- Quick Open pinned pages are also workspace-local UI state.
- Both features use `.sinota/ui_state.toml` in the active workspace.
- The persisted representation must store enough information to restore the original target kind on reopen.
- Global `workspaces.toml` state is not used for Quick Open recent-target history.
- Global `workspaces.toml` state is not used for pinned pages.

### 6.3 Search Index
- Linear search through all blocks (acceptable for < 10,000 blocks)

---

## 7. Acceptance Criteria

**AC-QO1: Page Prefix Match (Tier 1)**
- Given: Page "Navigation History" exists
- When: Query is "nav"
Then: Matching page results include "Navigation History" in page results

**AC-QO-EMPTY1: Empty Query Shows Recent Targets**
- Given: The workspace recent-target history contains 12 eligible entries
- When: Quick Open is opened with empty input
- Then: The dialog shows the 10 most recently activated entries in descending recency order

**AC-QO-EMPTY2: Empty Query Excludes Journal Pages**
- Given: A journal page was previously opened
- When: Quick Open is opened with empty input
- Then: That journal page does not appear in the recent-target list

**AC-QO-EMPTY3: Empty Query Includes Virtual Targets**
- Given: `TasksOverview`, a virtual tag target, a virtual namespace target, a
  `PropertyKeyTarget`, and a `PropertyValueTarget` were previously activated
- When: Quick Open is opened with empty input
- Then: Those targets may appear in the recent-target list with their original target identity preserved

**AC-QO-EMPTY4: Typing Replaces Recent Targets With Search Results**
- Given: Quick Open is open with empty input and recent targets visible
- When: The user types a non-empty query
- Then: The recent-target list is replaced by the normal Quick Open search results

**AC-QO-EMPTY5: Clearing Query Restores Recent Targets**
- Given: Quick Open is showing normal search results for a non-empty query
- When: The query becomes empty again
- Then: The recent-target list is shown again

**AC-QO-EMPTY6: Reopening A Target Moves It To Front**
- Given: A target already exists in recent-target history
- When: That same target is activated again
- Then: The target appears once and moves to the front of the history

**AC-QO-EMPTY7: Empty Query Does Not Create New Page**
- Given: Quick Open is open with empty input and no recent-target entry is available
- When: The user presses Enter
- Then: No new page is created and the action is a no-op success
- Then: Page shown in PAGES section (Tier 1)

**AC-QO-EMPTY8: Page Tag Result Records Property Value Recent Target**
- Given: An ordinary-query `PageTagValue` result for canonical `tags:: meeting`
- When: The user opens it and reopens Quick Open with an empty query
- Then: The recent entry preserves `PropertyValueTarget { property_key: "tags",
  property_value: "meeting" }`, not a normal page, inline tag, or separate
  `PageTagValue` recent kind

**AC-QO-PIN-RESTORE1: Pinned Pages Survive Restart**
- Given: A workspace has a persisted pinned-page list in `.sinota/ui_state.toml`
- When: Sinota is restarted into that same workspace
- Then: Quick Open restores the pinned pages in their saved user order

**AC-QO-PIN-RESTORE2: Pinned Pages Restore After Workspace Switch**
- Given: Workspace A and workspace B have different persisted pinned-page lists
- When: The user switches from workspace A to workspace B successfully
- Then: Quick Open shows only workspace B's restored pinned-page list

**AC-QO-PIN-RESTORE3: Missing Pinned State Falls Back Cleanly**
- Given: The active workspace has no `.sinota/ui_state.toml` file or no pinned-page section
- When: Quick Open is opened with an empty query
- Then: The pinned section is omitted and startup plus workspace switching still succeed

**AC-QO-PIN-RESTORE4: Invalid Pinned Entries Are Ignored**
- Given: The pinned-page section contains one valid pinnable page and one invalid or non-pinnable entry
- When: Quick Open restores the pinned-page list
- Then: The valid pinnable page is shown and the invalid entry is ignored without aborting the whole restore

**AC-QO2: Page Substring Match (Tier 2)**
- Given: Page "Browser Navigation" exists
- When: Query is "nav"
- Then: Page shown in PAGES section (Tier 2, after prefix matches)

**AC-QO3: Tag Targets Appear Before Blocks**
- Given: A matching virtual tag target and a matching block-content result both exist
- When: Query is typed
- Then: The tag target appears in a `TAGS` section between `PAGES` and `BLOCKS`

**AC-QO-PAGE-TAG1: Ordinary Query Surfaces Page Tags**
- Given: A normal page has `tags:: Meeting`
- When: Query is `meet`
- Then: Quick Open shows `Meeting` in a `PAGE TAGS` section without requiring
  the query `property:tags/meet`

**AC-QO-PAGE-TAG2: Page Tag Opens Property Value View**
- Given: A page tag value row for canonical value `meeting` is selected
- When: User presses Enter
- Then: Sinota opens the virtual target `property:tags/meeting`
- Then: Sinota does not create or open `tag:meeting`

**AC-QO-PAGE-TAG3: Inline Tags And Page Tags Stay Distinct**
- Given: An inline block tag `#meeting` exists and a normal page has
  `tags:: Meeting`
- When: Query is `meeting`
- Then: Quick Open may show both `tag:meeting` in `TAGS` and `Meeting` in
  `PAGE TAGS`
- Then: Each row preserves its own target semantics when opened

**AC-QO-PROP1: Explicit Property Prefix Surfaces Property Targets**
- Given: The property browse index contains the key `status`
- When: Query is `property:st`
- Then: Quick Open shows `property:status` in a dedicated `PROPERTIES` section

**AC-QO-PROP2: Property Value Queries Surface Value Targets**
- Given: The property browse index contains `status:: Open`
- When: Query is `property:status/op`
- Then: Quick Open shows `property:status/open` in the `PROPERTIES` section

**AC-QO-PROP3: Property Results Stay Separate From Pages**
- Given: Query is `property:status`
- When: Quick Open renders matching results
- Then: Matching property targets appear in `PROPERTIES` and are not rendered as normal page rows

**AC-QO-PROP4: Property Result Open Stays Virtual**
- Given: `property:status/open` is selected in Quick Open
- When: User presses Enter
- Then: Sinota opens the corresponding property browse view and does not create a Markdown page file

**AC-QO4: Journal Pages Included**
- Given: Journal page "2024-01-15" exists
- When: Query is "2024"
- Then: Journal page shown in PAGES section

**AC-QO5: Navigate to Journal Page**
- Given: Journal page "2024-01-15" selected in QuickOpen
- When: User presses Enter
- Then: Journal stream opens, scrolled to 2024-01-15

**AC-QO6: Block Results Shown**
- Given: Block contains "browser-like navigation"
- When: Query is "navigation"
- Then: Block shown in BLOCKS section with context preview (Tier 3 or Tier 4)

**AC-QO7: Hybrid Results Displayed**
- Given: Page "Navigation" exists, block contains "navigation history"
- When: Query is "navigation"
- Then: Both page and block shown in unified scrollable list

**AC-QO8: Block Detail Display Correct**
- Given: Block text is "This is a test of browser-like navigation with history"
- When: Query is "navigation"
- Then: The result list shows a single-line preview and the detail panel shows extended context for the selected block

**AC-QO9: Navigate to Block in Normal Page**
- Given: Block match in normal page selected in QuickOpen
- When: User presses Enter
- Then: Page opens, cursor positioned at start of matched block

**AC-QO10: Navigate to Block in Journal Page**
- Given: Block match in journal page selected in QuickOpen
- When: User presses Enter
- Then: Journal stream opens, scrolled to date, cursor at matched block

**AC-QO18: Navigate to Block with Collapsed Ancestor**
- Given: Block match selected in QuickOpen where an ancestor is collapsed
- When: User presses Enter
- Then: Collapsed ancestors are expanded and cursor is positioned at the matched block

**AC-QO11: Scrolling Works for Many Results**
- Given: 50 total matches exist
- When: User presses ↓ repeatedly
- Then: Results scroll, scrollbar updates, and no reachable result remains hidden behind a stale viewport offset

**AC-QO12: Dialog Size Fixed**
- Given: QuickOpen opened
- When: Dialog is displayed
- Then: Dialog is 80% width × 80% height (minimum 60 chars × 15 lines)

**AC-QO13: Scrollbar Visible**
- Given: More results than fit in viewport
- When: Dialog is displayed
- Then: Scrollbar visible on right edge, shows scroll position

**AC-QO14: Input Cursor Visible**
- Given: QuickOpen opened
- When: User types "nav"
- Then: Cursor visible after last character in input field

**AC-QO15: Alias Exact Match**
- Given: Page "Project Alpha" has `alias:: Alpha`
- When: Query is "alpha"
- Then: Page appears as Tier 0 result

**AC-QO16: Alias Prefix/Substring Match**
- Given: Page "Project Alpha" has `alias:: Legacy Alpha`
- When: Query is "leg"
- Then: Page appears as Tier 1 result
- When: Query is "gac"
- Then: Page appears as Tier 2 result

**AC-QO17: Alias Conflict Warning**
- Given: Two pages share alias `Alpha`
- When: Query is "alpha"
- Then: Result ordering is deterministic (alphabetical display-name tie-break)
- And: Status bar warning is shown

**AC-QO19: Create Offer Coexists With Other Results**
- Given: The query is non-empty, does not exactly match an existing page name, and also matches existing page, tag, or block results
- When: Quick Open renders the result list
- Then: A selectable create-new row is still shown in the unified list

**AC-QO20: Exact Existing Page Suppresses Create Offer**
- Given: The trimmed query exactly matches an existing page name
- When: Quick Open renders the result list
- Then: No create-new row is shown

**AC-QO20a: A Date Means The Journal Day**
- Given: The journal day `2024_01_15` exists
- When: Query is "2024-01-15"
- Then: The journal day is the first result and no create-new row is shown
- Given: The journal day does not exist
- When: Query is "2024-01-15" and the user presses `Enter` on the create-new row
- Then: The journal day is created and the journal stream opens at it
- And: No normal page "2024-01-15" is created

**AC-QO21: Selection Clamps At Boundaries**
- Given: Quick Open has selectable results
- When: The first result is selected and the user presses `↑`
- Then: Selection remains on the first result
- When: The last result is selected and the user presses `↓`
- Then: Selection remains on the last result

---

## 8. Performance Considerations

### 8.1 Search Performance
- **Target:** < 100ms for typical query (< 10,000 blocks)
- **Strategy:** Linear search is acceptable for documents with fewer than 10,000 blocks

### 8.2 UI Responsiveness
- Search executes on every keystroke (like current page search)
- Results update immediately
- No debouncing needed for small documents

---
