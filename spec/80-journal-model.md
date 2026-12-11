# Journal Model & Daily Workflow

## Depends on
  - 20-editor-interaction.md (Enter/Split behavior at day boundaries)
  - 60-content-formatting.md (page naming)
  - 61-indexing-links-backlinks.md (backlinks integration)

---

## 1. Goals & Non-Goals

### Goals
- Make Journal a first-class workflow
- Provide predictable daily page creation and naming
- Enable fast navigation between days
- Integrate journal pages with page links/backlinks seamlessly

### Non-Goals
- Calendar UI
- Journal-specific time tracking or a separate journal time database; optional
  block-local `time::` lines on journal pages follow the same generic source
  contract as normal pages (`spec/184-task-time-tracking.md`)
- Scheduled tasks
- Automatic templates for new journal days; manual template insertion is
  specified in `spec/179-block-templates.md`

---

## 2. Definitions

### 2.1 Journal Day
A **Journal Day** is a page keyed by a calendar date.

- A Journal Day has a canonical page name derived from date
- It behaves like a normal page, but is auto-created and easy to navigate

### 2.2 Time Zone
All journal operations MUST use the user's local time zone.

For this project:
- Default expectation: Europe/Berlin
- Implementation must not hardcode; it must be configurable

---

## 3. Naming & Identity

### 3.1 Canonical Journal Page Name
Journal pages use ISO-like date naming:

- Canonical Key: `YYYY_MM_DD`
  - Example: `2025_12_19`

Rules:
- Zero-padded month/day
- Always Gregorian calendar

### 3.2 Display Name
Display name is derived from a configurable template and is used for UI only.

- `journal_title_template` uses strftime format (see `spec/95-persistence.md`)
- Default: `%Y-%m-%d`
- The display name is not used for identity, parsing, or lookup
- When a journal page is opened in isolated SinglePage mode, the page header MUST use this display name

Journal identity always uses the canonical date key (`YYYY_MM_DD`).

### 3.3 Linking to Journal Pages
Journal pages are also normal pages and can be linked via:
- `[[2025-12-19]]` (preferred input)
- `[[2025_12_19]]` (also accepted)

Both formats MUST resolve to the same canonical journal key (`YYYY_MM_DD`) during indexing and lookup.

> **Rationale:** The canonical key and filename stay underscore-based (`YYYY_MM_DD`) to avoid broad churn without sufficient gain. Accepting both separators in links improves UX and interoperability with external editors.

Canonicalization rules from backlink spec apply:
- lookup case-insensitive (though numeric)
- trim/normalize whitespace

---

## 4. Journal Page Structure

### 4.1 Root Blocks
Each journal page has an ordered list of root blocks.

### 4.2 Default First Block
On creation, the page SHOULD contain one empty root block so the user can start typing immediately.

---

## 5. Creation & Opening Rules

### 5.1 Open Today
Command: `OpenTodayJournal` (to be mapped later)

Behavior:
- Determine current local date (timezone-aware)
- If journal page exists: open it
- Else: create it and open it

### 5.2 Open Specific Date
Command: `OpenJournalDate(date)`

Behavior:
- If exists: open it
- Else: create it and open it

### 5.3 Creation is Idempotent
Creating a journal page for a date MUST be safe to run multiple times without duplicating content.

---

## 6. Navigation Between Days

### 6.1 Previous / Next Day
Commands:
- `JumpToPreviousDay`
- `JumpToNextDay`

Behavior:
- From current journal date D:
  - Previous opens D-1
  - Next opens D+1

### 6.2 Non-Journal Context
If current page is not a journal page:
- `JumpToPreviousDay` opens yesterday relative to today
- `JumpToNextDay` opens tomorrow relative to today

---

## 7. Interaction Semantics at Boundaries

### 7.1 Enter at End of Last Block (Journal)
Given:
- Cursor at end of last root block of the journal page
When:
- Enter (SplitBlock semantics)
Then:
- A new root block is created below within the same day (normal behavior)

No automatic "jump to next day" occurs.

## 8. Indexing & Backlinks Integration

### 8.1 Journal Pages in Page Registry
Journal pages MUST be registered in the page registry like any other page.

### 8.2 Backlinks
If any block references `[[YYYY-MM-DD]]` or `[[YYYY_MM_DD]]`, backlinks MUST work exactly like for normal pages.
Both link forms MUST normalize to the canonical journal key (`YYYY_MM_DD`).

### 8.3 Daily Index Updates
Edits within the journal page update indices using the incremental method in `spec/61-indexing-links-backlinks.md`.

---

## 9. Persistence & Storage Layout

### 9.1 Page Storage
Journal pages SHALL be stored as regular pages with key `YYYY_MM_DD` (canonical format with underscores).

Storage format is defined in `spec/95-persistence.md`:
- One file per page (Markdown format)
- Stored in `<workspace>/journals/` (directory name configurable via `journal_directory`)
- Filename is always `%Y_%m_%d.md`
- Optional year subdirectory when `journal_year_subdir = true`
  - `journals/YYYY/YYYY_MM_DD.md`
  - Otherwise: `journals/YYYY_MM_DD.md`

**Note:** The display name is derived from `journal_title_template` and may differ
from the canonical key. Journal identity and navigation must use the canonical date.

### 9.2 Ordering
Within a journal page, root blocks are ordered by creation / insertion order.

---

## 10. Acceptance Tests

### J1 – Open Today Creates Page
Given:
- Today is 2025-12-19 (local time)
- No page exists
When:
- OpenTodayJournal
Then:
- Page named 2025_12_19 exists with one empty root block
- Cursor placed in first block

### J2 – Previous Day Navigation
Given:
- Current journal page is 2025_12_19
When:
- JumpToPreviousDay
Then:
- Open 2025_12_18 (create if missing)

### J3 – Journal Link Backlinks
Given:
- A block contains "See [[2025-12-19]]"
When:
- Index updated
Then:
- backlinks_for_page("2025_12_19") includes that block id

### J4 – No Auto Jump On Enter
Given:
- Cursor at end of last block of 2025_12_19
When:
- Enter
Then:
- New block created within 2025_12_19 (same page)

---

## 11. Journal Stream View

The Journal Stream provides a continuous, scrollable view of all journal entries across multiple days.

### 11.1 Concept

Unlike Single Page mode (one day at a time), Journal Stream mode displays:
- Multiple consecutive journal days in one view
- Newest entries at the top, oldest at the bottom
- Visual date separators between days
- Seamless navigation and editing across day boundaries

### 11.2 Opening Journal Stream

Command: `OpenJournalStream` or the user-facing keymap command `open_journal_stream`
mapped to `ToggleJournalStream`

Behavior when entering Journal Stream mode:
1. Determine "Today" (current calendar date from operating system)
2. Set `anchor_date` to Today
3. Load initial set of journal entries (7 entries):
   - Entry 1: Today (always shown, create page if not exists)
   - Entries 2-7: The 6 most recent days before Today that have files on disk
   - If fewer than 6 files exist, show fewer entries (minimum: Today only)
4. Set `loaded_range.end` to Today
5. Set `loaded_range.start` to the oldest of the loaded days
6. **Persist Today's page immediately** if it was created (save to disk)
7. Apply view-state restore for JournalStream:
   - If a stored JournalStream view state exists: restore mode/selection/cursor,
     `preferred_visual_x`, and `scroll_top` (see `spec/20-editor-interaction.md`).
   - If no stored state exists: enter Edit mode and place cursor in the first block
     of Today's journal.

**Important:** "Today" is determined **each time** the stream is opened, not just at application startup.

**Rationale for immediate persistence:**
- Ensures Today's page exists on disk for subsequent navigation
- Prevents Today from "disappearing" during navigation if only held in memory
- Provides consistent behavior: Today is always available as a file

### 11.3 Toggling Stream Mode

Command: `ToggleJournalStream` (exposed in `keymap.toml` as `open_journal_stream`)

Behavior:
- If in Single Page mode viewing a journal page: switch to Journal Stream (Today is re-determined)
- If in Journal Stream mode: switch to Single Page mode for the day containing the cursor
- If in Single Page mode viewing a non-journal page: open Journal Stream for Today

When toggling, apply view-state storage/restore rules from `spec/20-editor-interaction.md`
for both the source and destination targets.

### 11.4 Exiting Journal Stream

The user exits Journal Stream by:
- Opening a non-journal page (via link or Quick Open)
- Using `ToggleJournalStream` command
- Quitting the application (stream state not persisted)

### 11.5 Day Visibility and Loaded Range

**Today Semantics:**
- "Today" always refers to the current calendar date from the operating system
- Today is the newest possible day in the stream (no future days are shown)
- Today is always shown when entering the stream, even if no file exists
- Today may scroll out of view when navigating to older days

**Day Visibility Rules:**
- Only days within `loaded_range` are shown
- Only days with files on disk are shown (exception: Today is always shown)
- Days without files are skipped entirely (no date header, no blocks)
- Future days (date > Today) are never shown, even if files exist

**Loaded Range:**
- `loaded_range.end` is always `anchor_date` (Today when stream was opened)
- `loaded_range.start` is the oldest loaded day (extends when scrolling down)
- All days in the range remain loaded (no automatic unloading)
- The range only grows, never shrinks (until stream is exited)

---

## 12. Navigation in Journal Stream

### 12.1 Standard Navigation

Standard navigation commands work within the stream:
- MoveUp/Down: navigate visual lines, crossing day boundaries seamlessly
- MoveLeft/Right: navigate within blocks, crossing to adjacent blocks at boundaries
- Home/End: move within visual line
- DocumentHome/DocumentEnd: jump to first/last block in loaded stream

**Navigation Boundaries:**
- Upward navigation stops at the first block of `anchor_date` (Today when stream was opened)
- Downward navigation triggers lazy loading when reaching the last loaded day
- Today is the topmost possible position (no future days exist)

### 12.2 Lazy Loading on Downward Navigation

When the cursor reaches the last block of the oldest loaded day:
- Automatically load the next 7 days that have files on disk
- Extend `loaded_range.start` to include the newly loaded days
- Continue navigation seamlessly into the newly loaded content
- All previously loaded days remain in memory

**Loading Strategy:**
- Load the next 7 days with files, regardless of how far back in time this goes
- If fewer than 7 files exist, load all remaining files
- If no more files exist, stop at the current oldest day

> **Rationale:** Mouse-wheel lazy loading uses viewport proximity (not cursor position) for scroll extension checks; explicit wheel-direction hints are direction-locked with no opposite-direction fallback in tie cases, avoiding surprising jumps near boundaries. Extending the loaded range does NOT create missing journal pages or files, preventing unintended file churn.

### 12.3 Day-Level Navigation

New commands for quick day jumps:

Command: `JumpToPreviousDay`
- From current position, jump to first block of previous (older) day in stream
- If at oldest loaded day, trigger lazy load and then jump
- Keybinding suggestion: `Ctrl+Up`

Command: `JumpToNextDay`
- From current position, jump to first block of next (newer) day in stream
- Cannot jump beyond `anchor_date` (Today when stream was opened)
- Keybinding suggestion: `Ctrl+Down`

### 12.4 Jump to Date

Command: `JumpToJournalDate(date)`
- Load the specified date into the stream (if not already loaded)
- Place cursor in first block of that day
- Extend `loaded_range` if necessary to include the target date

Date jump is already reachable through Quick Open (`Ctrl+P`) by selecting a
journal page or journal block result. Journal Stream search does not introduce a
separate date-jump dialog.

### 12.5 Navigation and Date Headers

Date headers are visual-only and are skipped during navigation:
- Cursor never lands on a date header
- Up/Down automatically skip over headers
- Block count calculations exclude headers

### 12.6 Navigation and Backlinks Sections

In Journal Stream, day-local backlinks sections are rendered inline under their host day.

- A backlink row may reference a block that is also visible elsewhere in the same stream.
- Navigation and cursor placement MUST therefore distinguish:
  - `MainContent`
  - `Backlinks { host_page_key }`
- Moving from day content into its backlinks section switches context to
  `Backlinks { host_page_key = current_day }`.
- Moving from the backlinks section back into regular day content switches context
  back to `MainContent`.
- Context only affects visual targeting/navigation disambiguation; editing always
  mutates the underlying `block_id`.

> **Rationale:** Stream cursor targeting resolves by `(block_id, stream_context)` because `block_id` alone is ambiguous when the same block appears in both main content and a backlinks section.

### 12.7 Global Journal Search

Command: `OpenPageSearch` while in Journal Stream (`Ctrl+F` by default)

Journal Stream search is a global search over journal entries in the current
workspace:
- Search scope is all real journal-page content blocks present in the in-memory
  `Document`, not only dates in the current Journal Stream `loaded_range`.
- Matching is plain, case-insensitive substring matching.
- Match order follows stream order: newest journal date to oldest journal date,
  and document order within each day.
- Date headers are visual-only and are not searchable.
- Rendered backlinks sections are excluded from Journal Stream search. They are
  virtual repetitions of blocks from other pages, not journal-entry content.
- Non-journal pages are excluded.
- Page properties and browse metadata are excluded.

When the active search match belongs to a date outside the current
`loaded_range`:
- Extend the Journal Stream range to include the matched date.
- Focus the matched block and move the cursor/selection to the active match
  according to the current editor mode.
- Reveal the active match in the viewport.
- Do not create missing journal files for dates that do not already exist.
- Do not materialize empty dates between Today and the matched date; only dates
  that have journal pages, plus Today when applicable, are rendered.

Search operates on the in-memory `Document` instead of reading journal files from
disk. This keeps search aligned with unsaved in-memory edits, file-watcher
imports/reloads, block identities, and existing navigation commands.

Non-goals for the first Journal Stream search implementation:
- No persistent on-disk search index.
- No regex or case-sensitive toggle.
- No separate date-jump UI; use Quick Open for date jumps.
- No search over virtual backlinks sections in Journal Stream.

---

## 13. Editing in Journal Stream

### 13.1 Block Ownership

Every block in the stream belongs to exactly one journal page.
The system tracks this via `find_page_of_block()`.

### 13.2 Text Editing

InsertText, DeleteBackward, DeleteForward, DeleteWord*:
- Operate on the current block as normal
- The owning page is identified and marked for persistence
- Invalidation is block-level (no full stream invalidation)

### 13.3 Structural Editing

SplitBlock (Enter):
- Creates new block in the same page as current block
- New block appears below current block in the stream
- Block order within the page is updated correctly

MergeWithPrevious (Backspace at block start):
- If previous block is in the same day: merge as normal
- If previous block is in a different day: **no merge** (preserves day boundaries)
- This prevents accidental merging across days

MergeWithNext (Delete at block end):
- Same rule: no merge across day boundaries

### 13.4 Indent/Outdent

Indent and Outdent operate within day boundaries:
- Cannot indent a block to become child of a block in a different day
- Cannot outdent past the root level of the current day

### 13.5 Creating Blocks in Empty Days

If navigating to a day with no blocks:
- Automatically create one empty root block (as with OpenJournalDate)
- Place cursor in that block

---

## 14. Performance Requirements for Journal Stream

### 14.1 Memory Budget

Loaded journal pages:
- All loaded days remain in memory (no automatic eviction)
- Future optimization: evict days outside cursor neighborhood when > 60 days loaded
- The `anchor_date` concept is retained to support future memory management

### 14.2 Initial Load Performance

Opening Journal Stream:
- Target: < 100ms for initial 7-entry load
- Hard limit: < 200ms
- Loading 7 entries may span a large time range if files are sparse

### 14.3 Incremental Load Performance

Loading additional days (lazy loading):
- Target: < 50ms for 7 additional entries
- Must not block UI; load asynchronously if needed
- Triggered when cursor reaches oldest loaded day

### 14.4 Keystroke Budget

All editing operations in Journal Stream:
- Same budget as Single Page mode: target < 16ms, hard limit < 50ms
- No additional overhead for stream mode beyond initial page lookup

### 14.5 Wrap Cache Sharing

Blocks maintain their wrap cache regardless of view mode:
- Same block displayed in Single Page or Stream uses same cache entry
- Cache key remains `(block_id, wrap_width, revision)`

### 14.6 Stream Collection Cache Locality

If the runtime caches collected Journal Stream block lists by loaded date range:
- invalidation MUST be local to the affected journal dates or overlapping cached ranges
- unrelated non-journal edits MUST NOT clear cached journal ranges
- layout/theme-only changes do not invalidate block collection results
- implementations SHOULD bound stream-cache growth with explicit entry limits or eviction

---

## 15. Persistence in Journal Stream

### 15.1 Save Behavior

When editing in Journal Stream:
- Only the affected page is saved (not all loaded pages)
- Auto-save triggers for the modified page
- Other loaded pages remain unchanged

### 15.2 Load Behavior

When loading days into stream:
- Each day is loaded from its own page file
- Days without files are skipped (exception: Today is created and persisted if needed)
- Corrupt files are handled gracefully (skip with warning)
- Future days (date > Today) are never loaded, even if files exist

**Today Page Creation:**
- When Today's page doesn't exist on disk, it is created in memory AND saved to disk immediately
- This ensures Today is always available for navigation and doesn't "disappear" during use
- The page is created with at least one empty root block

### 15.3 Stream Startup State

Journal Stream state is intentionally not persisted across application sessions.
On every normal startup with a resolved workspace:
- User starts in Journal Stream mode
- Today is re-determined at startup
- The stream is anchored at Today
- The loaded range is recalculated from Today using the initial load behavior
- The cursor starts in the first block of today's journal page

Sinota MUST NOT restore a previous Journal Stream cursor position, scroll
position, loaded range, or previously active view mode from an earlier
application session. This keeps startup predictable and journal-centered.

---

## 16. Acceptance Tests (Journal Stream)

### JS1 – Open Journal Stream with Sparse Days
Given:
- Journal pages exist for 2025_12_29, 2025_12_28, 2025_12_19, 2025_12_18, 2025_12_16
- Today is 2025-12-31 (no file exists yet)
When:
- ToggleJournalStream
Then:
- ViewMode is JournalStream
- anchor_date is 2025-12-31
- 6 days are visible: 2025-12-31, 2025-12-29, 2025-12-28, 2025-12-19, 2025-12-18, 2025-12-16
- Days 2025-12-30, 2025-12-27, 2025-12-26, etc. are NOT shown (no files)
- Cursor is in first block of 2025-12-31
- loaded_range is (2025-12-16 to 2025-12-31)

### JS2 – Today Always Shown on Stream Open
Given:
- No journal pages exist
- Today is 2025-12-31
When:
- ToggleJournalStream
Then:
- ViewMode is JournalStream
- 2025_12_31 is shown (page created automatically)
- Cursor is in first block of 2025_12_31
- loaded_range is (2025-12-31 to 2025-12-31)

### JS3 – Navigate Across Days
Given:
- In Journal Stream with 2025_12_31, 2025_12_29, 2025_12_28 loaded
- Cursor in first block of 2025_12_31
When:
- MoveDown repeatedly until crossing to 2025_12_29
Then:
- Cursor lands in first block of 2025_12_29
- Date header between days is skipped
- 2025_12_31 remains visible (still in loaded_range)

### JS4 – Edit in Stream Updates Correct Page
Given:
- In Journal Stream
- Cursor in a block belonging to 2025_12_29
When:
- InsertText("test")
Then:
- Block text updated
- 2025_12_29.md is marked for save
- 2025_12_31.md is not affected

### JS5 – No Merge Across Day Boundaries
Given:
- In Journal Stream
- Cursor at start of first block of 2025_12_29
- Previous block belongs to 2025_12_31
When:
- DeleteBackward (Backspace)
Then:
- No merge occurs
- Cursor stays at start of block
- Both days remain separate

### JS6 – Lazy Load on Downward Navigation
Given:
- In Journal Stream with 2025_12_31, 2025_12_29, 2025_12_28 loaded
- Journal pages exist for 2025_12_19, 2025_12_18, 2025_12_16, 2025_12_15, 2025_12_14
- Cursor at last block of 2025_12_28 (oldest loaded day)
When:
- MoveDown (or navigate down to trigger lazy load)
Then:
- Next 7 days with files are loaded: 2025_12_19, 2025_12_18, 2025_12_16, 2025_12_15, 2025_12_14, ...
- loaded_range.start extends to include newly loaded days
- Cursor continues navigation into newly loaded content
- Previously loaded days (2025_12_31, 2025_12_29, 2025_12_28) remain loaded

### JS7 – SplitBlock in Stream
Given:
- In Journal Stream
- Cursor in middle of a block belonging to 2025_12_29
When:
- SplitBlock (Enter)
Then:
- Block is split within 2025_12_29 page
- New block appears in stream below current block
- Stream order remains correct

### JS8 – Toggle Stream Mode Re-determines Today
Given:
- Viewing single page 2025-12-29
- System date changes to 2025-12-31 (simulated)
When:
- ToggleJournalStream
Then:
- anchor_date is 2025-12-31 (newly determined)
- 2025-12-31 is shown at top of stream
- Cursor is in first block of 2025-12-31

### JS9 – Cannot Navigate Above Today
Given:
- In Journal Stream with anchor_date = 2025-12-31
- Cursor in first block of 2025-12-31
When:
- MoveUp
Then:
- Cursor stays in first block of 2025-12-31
- No upward navigation beyond Today

### JS10 – No Future Days Shown
Given:
- Journal pages exist for 2025-12-31, 2026-01-01, 2026-01-02
- Today is 2025-12-31
When:
- ToggleJournalStream
Then:
- Only 2025-12-31 is shown
- 2026-01-01 and 2026-01-02 are NOT shown (future dates)

### JS11 – Day Jump Navigation
Given:
- In Journal Stream with multiple days
- Cursor in 2025-12-29
When:
- JumpToPreviousDay
Then:
- Cursor moves to first block of 2025-12-28 (or next older day with file)

### JS12 – Global Journal Search Jumps To Unloaded Match
Given:
- Journal Stream is open with Today and recent days loaded
- A matching block exists in an older journal page outside `loaded_range`
When:
- `OpenPageSearch` is opened with the matching query
- The older match becomes active via query entry or `FindNextMatch`
Then:
- `loaded_range` is extended to include the older journal date
- The matched block is focused at the match start
- The viewport reveals the match
- No missing intermediate journal files are created

### JS13 – Journal Search Excludes Virtual Backlinks
Given:
- Journal Stream renders a backlinks section containing text from a non-journal page
- No real journal-page content block contains that text
When:
- `OpenPageSearch` searches for that text
Then:
- No Journal Stream search match is returned
- The backlinks row is not focused by search navigation

---

## 17. Open Questions (Deferred)
- Localized journal names (e.g., "19.12.2025") as display only
- Templates applied automatically per day or weekday (e.g., headings,
  prompts); manual insertion exists (`spec/179-block-templates.md`)
- Auto-move completed tasks to next day
- Week/Month pages
- Collapsible days in stream

---

## End of Spec
