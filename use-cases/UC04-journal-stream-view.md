# UC04: Journal Stream View

## Summary

The user views and edits multiple journal days in a continuous, scrollable stream instead of switching between single pages. The newest day is at the top.

## Actors

- **Primary:** Knowledge worker who wants to review and edit recent journal entries across multiple days

## Preconditions

- `sinota` is running with an open workspace

## Postconditions

### Success

- Multiple days are displayed in a continuous stream
- User can navigate seamlessly across day boundaries
- Edits are persisted to the correct journal page
- User can leave the stream for a single page and return to it

### Failure

- Stream fails to load older days
- Edits are saved to wrong page
- Performance degrades with large date ranges

## Main Scenario (Happy Path)

| Step | User Action | System Response | Status |
|------|-------------|-----------------|--------|
| 1 | Starts `sinota`, or presses Ctrl+K j in another view | Opens the Journal Stream with today at the top | ✅ |
| 2 | — | Displays today and up to 6 most recent earlier days which have a page | ✅ |
| 3 | — | Date headers are visible between days | ✅ |
| 4 | Moves down with the arrow keys in Edit mode | Cursor moves through blocks, crossing into older days | ✅ |
| 5 | — | Date headers are skipped during navigation | ✅ |
| 6 | Types text in an older day's block | Text appears in block | ✅ |
| 7 | — | The journal page of that day is marked for save | ✅ |
| 8 | Presses Ctrl+Down | Jumps to the first block of the day below (older) | Partly, see G7 |
| 9 | Presses Ctrl+Up | Jumps to the first block of the day above (newer) | Partly, see G7 |
| 10 | Navigates towards the oldest loaded day | Older days are loaded automatically | ✅ |
| 11 | Presses Ctrl+K j | Jumps to the first block of today in Edit mode | ✅ |
| 12 | Opens a page via link or Quick Open | Leaves the stream and shows the page | ✅ |
| 13 | Presses Alt+Left | Returns to the stream at the previous position | ✅ |

## Extensions

### 1a. Today has no journal page

1. System creates today's page with one empty block ✅
2. Today is shown at the top of the stream ✅

### 7a. User splits block in stream

1. User presses Enter mid-block
2. Block is split within the same journal page ✅
3. New block appears in stream below current block ✅

### 7b. User attempts merge across day boundary

1. Cursor is at start of first block of a day
2. User presses Backspace
3. System does NOT merge with the last block of the day above ✅
4. Cursor stays at current position (day boundary preserved) ✅

### 10a. No more days exist

1. User navigates past oldest available journal page
2. System stops at the boundary ✅

### 12a. User opens a journal day in Quick Open

1. User selects the day, or types its date
2. System stays in the stream and places the cursor in the first block of that day ✅
3. If the day has no page or no block, System creates it with one empty block ✅
4. Alt+Left returns to the day on which the cursor was before ✅

## Gap Analysis

| ID | Description | Effort | Status |
|----|-------------|--------|--------|
| G1 | ViewMode enum not implemented in core | Medium | ✅ Closed |
| G2 | Block-to-page mapping needed for stream | Medium | ✅ Closed |
| G3 | DateHeader rendering not implemented | Small | ✅ Closed |
| G4 | Lazy loading logic missing | Medium | ✅ Closed |
| G5 | Day-jump navigation commands missing | Small | ✅ Closed |
| G6 | Toggle command not implemented | Small | ✅ Closed |
| G7 | Ctrl+Up/Down do nothing if the adjacent calendar day has no page | Small | Open, see `spec/progress/BACKLOG.md` |

## Acceptance Criteria

- [x] Ctrl+K j opens the stream from another view and jumps to today within the stream
- [x] Stream displays multiple days with date headers
- [x] Cursor navigation crosses day boundaries seamlessly
- [x] Date headers are skipped during navigation
- [x] Editing in stream updates correct journal page
- [x] Backspace at day boundary does NOT merge across days
- [x] Older days load automatically when navigating down
- [ ] Ctrl+Up/Down jumps to the day above/below, also across days without a page (G7)
- [ ] Performance: initial load < 100ms, keystroke < 16ms (benchmarks exist in `benches/journal_stream.rs`, but no check enforces the limits)

## Related Specifications

- `spec/40-rendering-pipeline.md` — Sections 11-16 (View Modes, Stream rendering)
- `spec/50-command-model.md` — Section 3.6, 9 (Stream commands, mode context)
- `spec/67-navigation-history.md` — Back and Forward
- `spec/80-journal-model.md` — Sections 11-16 (Stream view, navigation, editing)

## Implementation Notes

**Status: Implemented, except G7**

Code that supports this use case:

- `src/core/view_mode.rs`: `ViewMode::JournalStream`, `StreamBlock`, loaded date range
- `src/core/commands/journal/`: opening the stream, day jumps, loading older and newer days
- `src/core/commands/helpers/stream.rs`: automatic loading near the boundaries
- `src/ui/renderer/types.rs`: `StreamVisualRow::DateHeader`
