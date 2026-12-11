# UC04: Journal Stream View

## Summary

The user views and edits multiple journal days in a continuous, scrollable stream instead of switching between single pages.

## Actors

- **Primary:** Knowledge worker who wants to review and edit recent journal entries across multiple days

## Preconditions

- `sinota` is running
- At least one journal page exists
- User is viewing a journal page or navigates to the journal stream

## Postconditions

### Success

- Multiple days are displayed in a continuous stream
- User can navigate seamlessly across day boundaries
- Edits are persisted to the correct journal page
- User can return to single-page mode

### Failure

- Stream fails to load older days
- Edits are saved to wrong page
- Performance degrades with large date ranges

## Main Scenario (Happy Path)

| Step | User Action | System Response | Status |
|------|-------------|-----------------|--------|
| 1 | Views today's journal page | Single page mode active | [ ] |
| 2 | Presses Ctrl+J | Switches to Journal Stream mode | [ ] |
| 3 | — | Displays today + previous 7 days | [ ] |
| 4 | — | Date headers visible between days | [ ] |
| 5 | Uses arrow keys to navigate up | Cursor moves through blocks, crossing day boundaries | [ ] |
| 6 | — | Date headers are skipped during navigation | [ ] |
| 7 | Types text in older day's block | Text appears in block | [ ] |
| 8 | — | Correct journal page is marked for save | [ ] |
| 9 | Presses Ctrl+Up | Jumps to first block of previous day | [ ] |
| 10 | Navigates past oldest loaded day | Older days are loaded automatically | [ ] |
| 11 | Presses Ctrl+J | Returns to single-page mode | [ ] |
| 12 | — | Shows page containing cursor | [ ] |

## Extensions

### 5a. User navigates to empty day

1. User moves to a day that exists but has no content
2. System creates one empty block for that day
3. Cursor is placed in the empty block

### 7a. User splits block in stream

1. User presses Enter mid-block
2. Block is split within the same journal page
3. New block appears in stream below current block

### 7b. User attempts merge across day boundary

1. Cursor is at start of first block of a day
2. User presses Backspace
3. System does NOT merge with previous day's last block
4. Cursor stays at current position (day boundary preserved)

### 10a. No more days exist

1. User navigates past oldest available journal page
2. System shows message or stops at boundary
3. No crash, graceful handling

### 12a. User opens non-journal page

1. User opens a page via link or Quick Open
2. System exits Journal Stream mode
3. Target page opens in single-page mode

## Gap Analysis

| ID | Description | Effort | Status |
|----|-------------|--------|--------|
| G1 | ViewMode enum not implemented in core | Medium | [ ] |
| G2 | Block-to-page mapping needed for stream | Medium | [ ] |
| G3 | DateHeader rendering not implemented | Small | [ ] |
| G4 | Lazy loading logic missing | Medium | [ ] |
| G5 | Day-jump navigation commands missing | Small | [ ] |
| G6 | Toggle command not implemented | Small | [ ] |

## Acceptance Criteria

- [ ] Ctrl+J toggles between single-page and stream mode
- [ ] Stream displays multiple days with date headers
- [ ] Cursor navigation crosses day boundaries seamlessly
- [ ] Date headers are skipped during navigation
- [ ] Editing in stream updates correct journal page
- [ ] Backspace at day boundary does NOT merge across days
- [ ] Older days load automatically when navigating up
- [ ] Ctrl+Up/Down jumps to previous/next day
- [ ] Performance: initial load < 100ms, keystroke < 16ms

## Related Specifications

- `spec/40-rendering-pipeline.md` — Sections 11-16 (View Modes, Stream rendering)
- `spec/50-command-model.md` — Section 3.6, 9 (Stream commands, mode context)
- `spec/80-journal-model.md` — Sections 11-17 (Stream view, navigation, editing)

## Implementation Notes

**Status: Not Started**

Core components to implement:

- `ViewMode` enum in core state
- `JournalStream` struct for loaded range tracking
- `DateHeader` in `VisualRow` enum
- Block-to-page mapping in stream context
- Lazy loading triggers in navigation

