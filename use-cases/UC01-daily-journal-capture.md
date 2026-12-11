# UC01: Daily Journal Capture

## Summary

The user starts the application, captures thoughts or tasks in today's journal page, and exits with confidence that everything is persisted.

## Actors

- **Primary:** Knowledge worker who wants to quickly capture notes

## Preconditions

- `sinota` is installed and available in PATH
- Terminal is available
- Optional: Data directory exists with previous entries

## Postconditions

### Success

- File `{data_dir}/YYYY-MM-DD.md` exists
- File contains all captured blocks with correct hierarchy
- Next start on same day: content is restored

### Failure

- No file written
- Next start: empty journal page (data lost)

## Main Scenario (Happy Path)

| Step | User Action | System Response | Status |
|------|-------------|-----------------|--------|
| 1 | Starts `sinota` | Application initialises components | ✅ |
| 2 | — | Opens today's journal page (`YYYY-MM-DD`) | ✅ |
| 3 | — | Cursor is positioned in first (empty) block | ✅ |
| 4 | Types text | Text appears in block | ✅ |
| 5 | Presses Enter | New block is created, cursor moves there | ✅ |
| 6 | Types more text | Text appears in new block | ✅ |
| 7 | Repeats steps 5-6 | Additional blocks are created | ✅ |
| 8 | Presses Ctrl+Q | Application saves and shuts down | ✅ |
| 9 | — | Terminal is restored to original state | ✅ |

## Extensions

### 4a. User corrects typo

1. User presses Backspace → character is deleted ✅
2. User presses Ctrl+Z → undo restores previous state ✅

### 4b. User deletes at block end

1. Cursor is at block end and a next block exists
2. User presses Delete → current block merges with the next block, cursor stays at merge point ✅

### 4c. User deletes word-wise

1. Cursor is in a word or after whitespace
2. Ctrl+Backspace → deletes the word to the left (including preceding whitespace) ✅
3. Ctrl+Delete → deletes the word to the right (including following whitespace) ✅

### 4d. User navigates word-wise / line home/end

1. Ctrl+Left/Right → cursor jumps word-wise ✅
2. Home/End → cursor to start/end of current visual line ✅
3. Ctrl+Home/Ctrl+End → cursor to document start/end ✅

### 5a. User structures with indentation

1. After Enter: Tab → block is indented ✅
2. Shift+Tab → block is outdented ✅

### 8a. Crash or Ctrl+C

1. Terminal is restored (panic hook) ✅
2. Recent changes may be lost (last auto-save is preserved)

## Gap Analysis

| ID | Description | Effort | Status |
|----|-------------|--------|--------|
| L1 | `save_document()` not called on quit | Small | ✅ Closed |
| L2 | No configured data directory (`~/.sinota/` or similar) | Small | ✅ Closed |
| L3 | `load_document()` not called on startup | Small | ✅ Closed |
| L4 | No auto-save after each structural change | Medium | ✅ Closed (idle-timeout) |

## Acceptance Criteria

- [x] `sinota` starts and displays today's journal page
- [x] User can type text and create blocks with Enter
- [x] After Ctrl+Q, file `{data_dir}/YYYY-MM-DD.md` exists
- [x] On restart same day: entries are restored
- [x] On restart different day: new empty journal page opens

## Related Specifications

- `spec/80-journal-model.md` — Journal page naming and creation
- `spec/90-application-lifecycle.md` — Startup and shutdown sequences

## Implementation Notes

**Status: P1–P5 Complete (2025-12-20)**

Code that supports this use case:

- `src/core/persistence.rs`: `save_document()`, `load_document()`, `get_data_dir()`, `ensure_data_dir()`
- `src/main.rs`: `run_app()` — integrated with persistence and auto-save

Changes implemented:

1. ✅ Data directory: `$HOME/sinota/data/` (cross-platform)
2. ✅ `load_document()` called at startup, injected into `CommandExecutor`
3. ✅ `save_document()` called before `restore_terminal()` on quit
4. ✅ Auto-save: idle-timeout (5 seconds after last change)
