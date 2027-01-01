# Navigation History

## Depends on
  - `spec/20-editor-interaction.md` (ViewState, ViewTarget)
  - `spec/50-command-model.md` (Command execution, keybindings)
  - `spec/65-link-navigation.md` (Link navigation)
  - `spec/80-journal-model.md` (Journal navigation)

---

## 1. Goals & Non-Goals

### 1.1 Goals
- Provide browser-like back/forward navigation through visited pages
- Preserve cursor position, scroll position, and view mode for each history entry
- Support navigation in both SinglePage and JournalStream view modes
- Keep an independent back/forward history for each Split View pane
- Limit history size to prevent unbounded memory growth
- Clear forward history when user makes a new navigation action (standard browser behavior)

### 1.2 Non-Goals
- Persisting history across application restarts
- History visualization (list of visited pages)
- History search or filtering
- Per-page undo/redo stacks (separate initiative)
- Mouse-based back/forward buttons

---

## 2. Terminology

### 2.1 History Entry
A **history entry** is a snapshot of the user's navigation state at a specific point in time.
- **ViewTarget:** The page or view mode (SinglePage or JournalStream)
- **ViewState:** Editor mode, cursor position, scroll position, preferred visual X
- **Timestamp:** When the entry was created (for debugging/future features)

### 2.2 History Stack
The **history stack** consists of two separate stacks:
- **Back stack:** Previous navigation states (most recent at the end)
- **Forward stack:** Future navigation states (when user has navigated back)

In Split View, each pane owns one such back/forward stack pair. Ordinary
navigation, back, and forward commands update only the active pane's history.
Explicit reference-opening commands update the targeted reference pane's history
without changing focus. Focus changes and reference-pane scrolling do not create
history entries. See `spec/165-split-view-reference-pane.md`.

---

## 3. History Stack Behavior

### 3.1 Push to History
A new history entry is created when the user navigates to a different view target:

**Triggers:**
- `OpenPageByName` - Opening a page by name
- `OpenTodayJournal` - Opening today's journal
- `OpenJournalDate` - Opening a specific journal date
- `FollowLink` - Following a page link or block reference
- `ToggleJournalStream` - Toggling between SinglePage and JournalStream
- `OpenJournalAtDate` / `JumpToJournalDate` - Opening a journal day, or a block on it, in
  JournalStream: from Quick Open, a tag or query result, or the Tasks Overview. Within
  JournalStream this creates an entry only if the cursor or selection is on a different day; in
  a day's Backlinks section, that day counts. Opening a day creates at most one entry.

**Behavior:**
1. Save current view state (ViewTarget + ViewState)
2. Push to back stack
3. Clear forward stack (new navigation invalidates forward history)
4. If back stack exceeds max size (50), remove oldest entry

**Not triggers:**
- Navigation within the same page (MoveUp, MoveDown, etc.)
- Editing operations (InsertText, DeleteBackward, etc.)
- JumpToPreviousDay / JumpToNextDay (within JournalStream)

### 3.2 Navigate Back
When user executes `NavigateBack`:

**Preconditions:**
- Back stack is not empty

**Behavior:**
1. Save current view state
2. Push current state to forward stack
3. Pop most recent entry from back stack
4. Restore ViewTarget and ViewState from popped entry
5. Return restored scroll_top for UI integration

**Edge case:**
- If back stack is empty: No action, command succeeds silently

### 3.3 Navigate Forward
When user executes `NavigateForward`:

**Preconditions:**
- Forward stack is not empty

**Behavior:**
1. Save current view state
2. Push current state to back stack
3. Pop most recent entry from forward stack
4. Restore ViewTarget and ViewState from popped entry
5. Return restored scroll_top for UI integration

**Edge case:**
- If forward stack is empty: No action, command succeeds silently

---

## 4. Data Structures

### 4.1 HistoryEntry
```rust
pub struct HistoryEntry {
    pub target: ViewTarget,
    pub state: ViewState,
    pub timestamp: chrono::DateTime<chrono::Utc>,
}
```

For `ViewTarget::JournalStream`, the stored `ViewState` must carry enough
stream-context data to restore the exact stream instance on back/forward
navigation, including the saved `anchor_date` and `loaded_range`, not just the
cursor/selection payload.

### 4.2 NavigationHistory
```rust
pub struct NavigationHistory {
    back_stack: Vec<HistoryEntry>,
    forward_stack: Vec<HistoryEntry>,
    max_size: usize,
}
```

**Methods:**
- `new(max_size: usize) -> Self`
- `push(&mut self, entry: HistoryEntry)` - Push to back stack, clear forward stack
- `navigate_back(&mut self, current: HistoryEntry) -> Option<HistoryEntry>`
- `navigate_forward(&mut self, current: HistoryEntry) -> Option<HistoryEntry>`
- `can_go_back(&self) -> bool`
- `can_go_forward(&self) -> bool`
- `clear(&mut self)` - Clear both stacks

---

## 5. Integration with Existing Code

### 5.1 Reuse ViewState and ViewTarget
- Reuse the existing `ViewState` struct (`src/core/view_state.rs`)
- Use existing `ViewTarget` enum (SinglePage, JournalStream)
- Reuse `save_current_view_state()` and `restore_view_state_for()` methods

### 5.2 Command Execution
Navigation commands that trigger history push:
- `execute_open_page_by_name()` - Before switching to new page
- `execute_open_today_journal()` - Before switching to today's journal
- `execute_open_journal_date()` - Before switching to specific date
- `execute_follow_link()` - Before following link
- `execute_toggle_journal_stream()` - Before toggling view mode
- `execute_open_journal_at_date()` / `execute_jump_to_journal_date()` - Before switching to the
  day in JournalStream

### 5.3 CommandExecutor Integration
Add `navigation_history` field to `CommandExecutor`:
```rust
pub struct CommandExecutor {
    // ... existing fields ...
    pub navigation_history: NavigationHistory,
}
```

---

## 6. Keyboard Bindings

### 6.1 Default Bindings
- **Alt+Left** → NavigateBack (ordinary Edit, Select, and Visual modes)
- **Alt+Right** → NavigateForward (ordinary Edit, Select, and Visual modes)

### 6.2 Rationale
- Common in many applications (browsers, IDEs, file managers)
- Does not conflict with existing bindings
- Easy to remember (left = back, right = forward)

---

## 7. Acceptance Criteria

**AC-NH1:** Navigate back restores previous page and cursor position
**AC-NH2:** Navigate forward restores next page after navigating back
**AC-NH3:** New navigation clears forward history
**AC-NH4:** History limit prevents unbounded growth (max 50 entries)
**AC-NH5:** Back/forward work in both SinglePage and JournalStream modes
**AC-NH6:** Edge cases handled gracefully (back at start, forward at end)
**AC-NH7:** Keyboard bindings work in ordinary Edit, Select, and Visual modes (Alt+Left, Alt+Right)
**AC-NH8:** Returning to Tasks Overview restores the prior task selection when
still present, otherwise the task now at the same selectable task position
(falling back to the last remaining task or none if the list is empty)
**AC-NH9:** After opening a journal day or a block on it from Quick Open, one Back returns to
the previous page, or to the previous day within JournalStream, with its cursor and scroll
position; Forward opens the day again

---