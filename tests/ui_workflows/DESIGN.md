# Terminal Replay Framework Design

**Version:** 1.0  
**Created:** 2026-01-20  
**Status:** Design Phase

---

## 1. Overview

This document defines the design for a terminal replay framework that enables end-to-end workflow testing for Sinota. The framework allows recording and replaying user interactions as sequences of events, with automated verification of terminal output.

### 1.1 Motivation

**Current State:**
- 1191 unit and integration tests (headless core + UI components)
- 12 clipboard acceptance tests (Rust-based)
- No automated workflow testing for complex multi-step interactions

**Problem:**
- Complex user workflows require manual testing
- Difficult to verify multi-step interactions (e.g., create page → add link → follow link)
- No regression detection for complete user journeys
- Manual testing is time-consuming and error-prone

**Solution:**
- Terminal replay framework for automated workflow testing
- YAML-based test format for readability and maintainability
- Event recording and replay with automated assertions
- Deterministic, reproducible tests

### 1.2 Goals

**Primary Goals:**
1. Enable automated testing of complete user workflows
2. Provide clear, maintainable test format (YAML)
3. Support all input types (keyboard, mouse, resize)
4. Verify terminal output and application state
5. Fast execution (< 10 seconds for full suite)

**Non-Goals:**
- Interactive test recording (manual YAML authoring only)
- Visual pixel-perfect testing (text-based assertions only)
- Performance testing (covered by existing benchmarks)

---

## 2. Architecture

### 2.1 Components

```
┌─────────────────────────────────────────────────────────┐
│                    Test Runner                          │
│  - Discovers YAML test files                            │
│  - Executes tests sequentially                          │
│  - Reports results                                      │
└─────────────────────────────────────────────────────────┘
                          │
                          ▼
┌─────────────────────────────────────────────────────────┐
│                  YAML Test Parser                       │
│  - Parses YAML test files                               │
│  - Validates test structure                             │
│  - Converts to internal representation                  │
└─────────────────────────────────────────────────────────┘
                          │
                          ▼
┌─────────────────────────────────────────────────────────┐
│                   Replay Engine                         │
│  - Executes setup steps                                 │
│  - Replays events sequentially                          │
│  - Executes assertions after each event                 │
│  - Captures terminal buffer state                       │
└─────────────────────────────────────────────────────────┘
                          │
                          ▼
┌─────────────────────────────────────────────────────────┐
│              Application Under Test                     │
│  - CommandExecutor with Document                        │
│  - UI rendering pipeline                                │
│  - Terminal buffer (ratatui::Buffer)                    │
└─────────────────────────────────────────────────────────┘
```

### 2.2 Data Flow

```
YAML Test File
    │
    ├─> Parse YAML
    │       │
    │       ├─> Setup Steps (create document, open page, etc.)
    │       │
    │       └─> Test Steps
    │               │
    │               ├─> Event (KeyPress, MouseClick, Resize, Wait)
    │               │       │
    │               │       └─> Execute Event → Update State
    │               │
    │               └─> Assertion (BufferContains, CursorAt, ModeIs, PageIs)
    │                       │
    │                       └─> Verify State → Pass/Fail
    │
    └─> Test Result (Pass/Fail with details)
```

---

## 3. Event Types

### 3.1 KeyPress Event

**Purpose:** Simulate keyboard input

**Structure:**
```yaml
event:
  type: KeyPress
  key: "h"              # Character or special key name
  modifiers: []         # Optional: ["Ctrl", "Shift", "Alt"]
```

**Special Key Names:**
- `"Enter"`, `"Escape"`, `"Tab"`, `"Backspace"`, `"Delete"`
- `"ArrowUp"`, `"ArrowDown"`, `"ArrowLeft"`, `"ArrowRight"`
- `"Home"`, `"End"`, `"PageUp"`, `"PageDown"`
- `"F1"` through `"F12"`

**Examples:**
```yaml
# Simple character
- event: { type: KeyPress, key: "h" }

# Special key
- event: { type: KeyPress, key: "Enter" }

# With modifiers
- event: { type: KeyPress, key: "k", modifiers: ["Ctrl"] }

# Shift+Arrow
- event: { type: KeyPress, key: "ArrowRight", modifiers: ["Shift"] }
```

### 3.2 MouseClick Event

**Purpose:** Simulate mouse click

**Structure:**
```yaml
event:
  type: MouseClick
  x: 10                 # Column (0-based)
  y: 5                  # Row (0-based)
  modifiers: []         # Optional: ["Ctrl", "Shift", "Alt"]
```

**Examples:**
```yaml
# Simple click
- event: { type: MouseClick, x: 10, y: 5 }

# Ctrl+Click
- event: { type: MouseClick, x: 10, y: 5, modifiers: ["Ctrl"] }
```

### 3.3 Resize Event

**Purpose:** Simulate terminal resize

**Structure:**
```yaml
event:
  type: Resize
  width: 120            # Terminal width in columns
  height: 40            # Terminal height in rows
```

**Examples:**
```yaml
# Resize to 120x40
- event: { type: Resize, width: 120, height: 40 }

# Resize to small terminal
- event: { type: Resize, width: 40, height: 20 }
```

### 3.4 Wait Event

**Purpose:** Pause between events (for async operations or timing-sensitive tests)

**Structure:**
```yaml
event:
  type: Wait
  duration_ms: 100      # Duration in milliseconds
```

**Examples:**
```yaml
# Wait 100ms
- event: { type: Wait, duration_ms: 100 }

# Wait 1 second
- event: { type: Wait, duration_ms: 1000 }
```

**Note:** Wait events should be used sparingly. Most tests should be deterministic and not rely on timing.

---

## 4. Assertion Types

### 4.1 BufferContains Assertion

**Purpose:** Verify that specific text appears at a specific position in the terminal buffer

**Structure:**
```yaml
assert:
  type: BufferContains
  text: "hello"         # Text to search for
  position: [0, 0]      # [column, row] (0-based)
  case_sensitive: true  # Optional, default: true
```

**Examples:**
```yaml
# Exact text at position
- assert: { type: BufferContains, text: "hello", position: [0, 0] }

# Case-insensitive search
- assert: { type: BufferContains, text: "Hello", position: [0, 0], case_sensitive: false }
```

### 4.2 CursorAt Assertion

**Purpose:** Verify cursor position in terminal (visual position after rendering)

**Structure:**
```yaml
assert:
  type: CursorAt
  x: 5                  # Column (0-based)
  y: 0                  # Row (0-based)
```

**Examples:**
```yaml
# Cursor at column 5, row 0
- assert: { type: CursorAt, x: 5, y: 0 }

# Cursor at start of line 2
- assert: { type: CursorAt, x: 0, y: 2 }
```

**Note:** This verifies the actual terminal cursor position after rendering, including indentation, bullets, and wrapping.

### 4.3 VisualLineCount Assertion

**Purpose:** Verify number of visual lines in rendered output

**Structure:**
```yaml
assert:
  type: VisualLineCount
  count: 5              # Expected number of visual lines
```

**Examples:**
```yaml
# Verify 5 visual lines are rendered
- assert: { type: VisualLineCount, count: 5 }

# Verify empty page (0 lines)
- assert: { type: VisualLineCount, count: 0 }
```

**Note:** This counts all rendered lines including wrapped lines, headers, and spacing. Useful for verifying wrapping behavior and overall layout.

### 4.4 BlockVisibleAt Assertion

**Purpose:** Verify a specific block is visible at a terminal row

**Structure:**
```yaml
assert:
  type: BlockVisibleAt
  block_index: 0        # Block index (0-based, depth-first traversal)
  row: 2                # Expected terminal row (0-based)
```

**Examples:**
```yaml
# First block should be visible at row 2
- assert: { type: BlockVisibleAt, block_index: 0, row: 2 }

# Second block should be visible at row 5
- assert: { type: BlockVisibleAt, block_index: 1, row: 5 }
```

**Note:** This searches for the block's text in the rendered buffer at the expected row. Useful for verifying scrolling and viewport behavior.

### 4.5 ModeIs Assertion

**Purpose:** Verify current editor mode

**Structure:**
```yaml
assert:
  type: ModeIs
  mode: "Edit"          # "Edit", "Select", or "JournalStream"
```

**Examples:**
```yaml
# In Edit mode
- assert: { type: ModeIs, mode: "Edit" }

# In Select mode
- assert: { type: ModeIs, mode: "Select" }
```

### 4.6 PageIs Assertion

**Purpose:** Verify current page

**Structure:**
```yaml
assert:
  type: PageIs
  page: "Test Page"     # Page name
```

**Examples:**
```yaml
# On "Test Page"
- assert: { type: PageIs, page: "Test Page" }

# On journal page
- assert: { type: PageIs, page: "2026-01-20" }
```

### 4.7 BlockCount Assertion

**Purpose:** Verify number of **root blocks** on current page

**Structure:**
```yaml
assert:
  type: BlockCount
  count: 3              # Expected number of root blocks
```

**Examples:**
```yaml
# Page has 3 root blocks
- assert: { type: BlockCount, count: 3 }

# Page is empty
- assert: { type: BlockCount, count: 0 }
```

**Note:** This counts only root blocks, not child blocks. Use `BlockChildCount` to verify children.

### 4.8 BlockTextIs Assertion

**Purpose:** Verify exact text content of a specific block

**Structure:**
```yaml
assert:
  type: BlockTextIs
  block_index: 0        # 0-based index in depth-first traversal
  text: "First"         # Expected text content
```

**Examples:**
```yaml
# First block contains "First"
- assert: { type: BlockTextIs, block_index: 0, text: "First" }

# Second block is empty
- assert: { type: BlockTextIs, block_index: 1, text: "" }
```

**Note:** `block_index` refers to the position in depth-first traversal (root blocks first, then their children recursively).

### 4.9 BlockTextContains Assertion

**Purpose:** Verify block contains a substring

**Structure:**
```yaml
assert:
  type: BlockTextContains
  block_index: 0        # 0-based index in depth-first traversal
  text: "irst"          # Substring to search for
```

**Examples:**
```yaml
# First block contains "irst"
- assert: { type: BlockTextContains, block_index: 0, text: "irst" }
```

### 4.10 BlockParentIs Assertion

**Purpose:** Verify block's parent

**Structure:**
```yaml
assert:
  type: BlockParentIs
  block_index: 1        # 0-based index of block to check
  parent_index: 0       # 0-based index of expected parent (or null for root)
```

**Examples:**
```yaml
# Block 1 is a child of block 0
- assert: { type: BlockParentIs, block_index: 1, parent_index: 0 }

# Block 0 is a root block (no parent)
- assert: { type: BlockParentIs, block_index: 0, parent_index: null }
```

### 4.11 BlockChildCount Assertion

**Purpose:** Verify number of direct children

**Structure:**
```yaml
assert:
  type: BlockChildCount
  block_index: 0        # 0-based index of block to check
  count: 2              # Expected number of direct children
```

**Examples:**
```yaml
# Block 0 has 2 children
- assert: { type: BlockChildCount, block_index: 0, count: 2 }

# Block 1 has no children
- assert: { type: BlockChildCount, block_index: 1, count: 0 }
```

### 4.12 BlockDepth Assertion

**Purpose:** Verify indentation depth (0 = root, 1 = first level child, etc.)

**Structure:**
```yaml
assert:
  type: BlockDepth
  block_index: 2        # 0-based index of block to check
  depth: 1              # Expected depth (0 = root)
```

**Examples:**
```yaml
# Block 0 is a root block
- assert: { type: BlockDepth, block_index: 0, depth: 0 }

# Block 2 is indented once
- assert: { type: BlockDepth, block_index: 2, depth: 1 }

# Block 3 is indented twice
- assert: { type: BlockDepth, block_index: 3, depth: 2 }
```

### 4.13 CursorBlockIndex Assertion

**Purpose:** Verify which block the cursor is in (Edit mode only)

**Structure:**
```yaml
assert:
  type: CursorBlockIndex
  index: 1              # 0-based index in depth-first traversal
```

**Examples:**
```yaml
# Cursor is in first block
- assert: { type: CursorBlockIndex, index: 0 }

# Cursor is in second block
- assert: { type: CursorBlockIndex, index: 1 }
```

**Note:** Requires Edit mode. Fails in Select or Visual mode.

### 4.14 CursorByteOffset Assertion

**Purpose:** Verify cursor's byte offset within its block (Edit mode only)

**Structure:**
```yaml
assert:
  type: CursorByteOffset
  offset: 5             # Expected byte offset
```

**Examples:**
```yaml
# Cursor at start of block
- assert: { type: CursorByteOffset, offset: 0 }

# Cursor at position 5
- assert: { type: CursorByteOffset, offset: 5 }
```

**Note:** Requires Edit mode. Byte offset is 0-based.

### 4.15 SelectedBlockIndex Assertion

**Purpose:** Verify which block is selected (Select mode only)

**Structure:**
```yaml
assert:
  type: SelectedBlockIndex
  index: 2              # 0-based index in depth-first traversal
```

**Examples:**
```yaml
# Third block is selected
- assert: { type: SelectedBlockIndex, index: 2 }
```

**Note:** Requires Select mode with a block selected. Fails if no block is selected.

### 4.16 HasCharSelection Assertion

**Purpose:** Verify character selection exists (Edit mode only)

**Structure:**
```yaml
assert:
  type: HasCharSelection
  expected: true        # true if selection should exist, false otherwise
```

**Examples:**
```yaml
# Character selection exists
- assert: { type: HasCharSelection, expected: true }

# No character selection
- assert: { type: HasCharSelection, expected: false }
```

**Note:** Requires Edit mode. Checks if `char_selection` is Some or None.

---

## 5. YAML Test Format

### 5.1 Test Structure

```yaml
name: "Test name"
description: "Detailed description of what this test verifies"

setup:
  - action: CreateDocument
  - action: CreatePage
    page: "Test Page"
  - action: OpenPage
    page: "Test Page"

steps:
  - event: { type: KeyPress, key: "h" }
  - event: { type: KeyPress, key: "e" }
  - event: { type: KeyPress, key: "l" }
  - event: { type: KeyPress, key: "l" }
  - event: { type: KeyPress, key: "o" }
  - assert: { type: BufferContains, text: "hello", position: [0, 0] }
  - assert: { type: CursorAt, x: 5, y: 0 }
```

### 5.2 Setup Actions

**CreateDocument:**
```yaml
- action: CreateDocument
```

**CreatePage:**
```yaml
- action: CreatePage
  page: "Page Name"
```

**OpenPage:**
```yaml
- action: OpenPage
  page: "Page Name"
```

**CreateJournalEntry:**
```yaml
- action: CreateJournalEntry
  date: "2026-01-20"    # Optional, defaults to today
```

**OpenJournalStream:**
```yaml
- action: OpenJournalStream
```

### 5.3 Complete Example

```yaml
name: "Create journal entry and navigate"
description: "User creates a journal entry, adds text, and navigates to another page"

setup:
  - action: CreateDocument
  - action: CreateJournalEntry
    date: "2026-01-20"
  - action: OpenJournalStream

steps:
  # Type "hello"
  - event: { type: KeyPress, key: "h" }
  - event: { type: KeyPress, key: "e" }
  - event: { type: KeyPress, key: "l" }
  - event: { type: KeyPress, key: "l" }
  - event: { type: KeyPress, key: "o" }

  # Verify text and cursor
  - assert: { type: BufferContains, text: "hello", position: [0, 0] }
  - assert: { type: CursorAt, x: 5, y: 0 }
  - assert: { type: ModeIs, mode: "Edit" }

  # Press Enter to create new block
  - event: { type: KeyPress, key: "Enter" }
  - assert: { type: CursorAt, x: 0, y: 1 }
  - assert: { type: BlockCount, count: 2 }

  # Open QuickOpen with Ctrl+K
  - event: { type: KeyPress, key: "k", modifiers: ["Ctrl"] }

  # Type "Test" to filter
  - event: { type: KeyPress, key: "T" }
  - event: { type: KeyPress, key: "e" }
  - event: { type: KeyPress, key: "s" }
  - event: { type: KeyPress, key: "t" }

  # Press Enter to open page
  - event: { type: KeyPress, key: "Enter" }
  - assert: { type: PageIs, page: "Test" }
  - assert: { type: ModeIs, mode: "Edit" }
```

---

## 6. Implementation Architecture

### 6.1 Module Structure

```
tests/ui_workflows/
├── DESIGN.md                   # This file
├── mod.rs                      # Module declarations
├── types.rs                    # Event and assertion types
├── parser.rs                   # YAML parser
├── engine.rs                   # Replay engine
├── runner.rs                   # Test runner
└── workflows/                  # Test files
    ├── create_journal_entry.yaml
    ├── quick_open_page.yaml
    ├── create_and_follow_link.yaml
    └── ...
```

### 6.2 Type Definitions

**Event Types:**
```rust
pub enum Event {
    KeyPress { key: String, modifiers: Vec<String> },
    MouseClick { x: u16, y: u16, modifiers: Vec<String> },
    Resize { width: u16, height: u16 },
    Wait { duration_ms: u64 },
}
```

**Assertion Types:**
```rust
pub enum Assertion {
    BufferContains { text: String, position: (u16, u16), case_sensitive: bool },
    CursorAt { x: u16, y: u16 },
    ModeIs { mode: String },
    PageIs { page: String },
    BlockCount { count: usize },
}
```

**Setup Actions:**
```rust
pub enum SetupAction {
    CreateDocument,
    CreatePage { page: String },
    OpenPage { page: String },
    CreateJournalEntry { date: Option<String> },
    OpenJournalStream,
}
```

**Test Structure:**
```rust
pub struct WorkflowTest {
    pub name: String,
    pub description: String,
    pub setup: Vec<SetupAction>,
    pub steps: Vec<TestStep>,
}

pub enum TestStep {
    Event(Event),
    Assert(Assertion),
}
```

### 6.3 Replay Engine

**Core Functions:**
```rust
pub struct ReplayEngine {
    executor: CommandExecutor,
    terminal_size: (u16, u16),
}

impl ReplayEngine {
    pub fn new() -> Self { ... }

    pub fn execute_setup(&mut self, actions: &[SetupAction]) -> Result<()> { ... }

    pub fn execute_event(&mut self, event: &Event) -> Result<()> { ... }

    pub fn verify_assertion(&self, assertion: &Assertion) -> Result<()> { ... }

    pub fn run_test(&mut self, test: &WorkflowTest) -> TestResult { ... }
}
```

**Event Execution:**
- `KeyPress` → Convert to `TerminalEvent::Key` → Process through keymap → Execute command
- `MouseClick` → Convert to `TerminalEvent::Mouse` → Process through mouse handler → Execute command
- `Resize` → Update terminal size → Re-render
- `Wait` → `std::thread::sleep(duration)`

**Assertion Verification:**
- `BufferContains` → Render to buffer → Search for text at position
- `CursorAt` → Get cursor from buffer → Compare position
- `ModeIs` → Get mode from executor → Compare
- `PageIs` → Get current page from executor → Compare
- `BlockCount` → Count blocks on current page → Compare

---

## 7. Error Handling

### 7.1 Error Types

```rust
pub enum ReplayError {
    ParseError(String),
    SetupError(String),
    EventError(String),
    AssertionError { expected: String, actual: String },
    FileNotFound(String),
}
```

### 7.2 Error Messages

**Parse Errors:**
```
Error parsing test file 'create_journal_entry.yaml':
  Line 15: Invalid event type 'KeyPres' (did you mean 'KeyPress'?)
```

**Assertion Errors:**
```
Assertion failed in test 'Create journal entry and navigate':
  Step 7: BufferContains assertion failed
  Expected: "hello" at position (0, 0)
  Actual: "helo" at position (0, 0)

  Buffer content:
  ┌────────────────────────────────────────┐
  │ helo                                   │
  │                                        │
  └────────────────────────────────────────┘
```

---

## 8. Test Runner Integration

### 8.1 Cargo Integration

**Run all workflow tests:**
```bash
cargo test --test ui_workflows
```

**Run specific workflow:**
```bash
cargo test --test ui_workflows -- create_journal_entry
```

### 8.2 Test Discovery

- Scan `tests/ui_workflows/workflows/` directory
- Load all `.yaml` files
- Parse and validate each file
- Execute tests sequentially
- Report results

---

## 9. Success Criteria

**Design Complete:**
- ✅ Event types defined and documented
- ✅ Assertion types defined and documented
- ✅ YAML format specified with examples
- ✅ Architecture documented
- ✅ Error handling strategy defined

**Implementation Ready:**
- Clear module structure
- Type definitions specified
- Replay engine architecture defined
- Test runner integration planned

---

## 10. Next Steps

1. **E2E-3: Replay Engine Implementation**
   - Implement types.rs (Event, Assertion, SetupAction)
   - Implement parser.rs (YAML parsing)
   - Implement engine.rs (ReplayEngine)
   - Implement runner.rs (test discovery and execution)

2. **E2E-4: Workflow Test Suite**
   - Create 10+ workflow test files
   - Cover all critical user journeys
   - Verify all tests pass

3. **E2E-5: E2E Test Documentation**
   - Create README.md for workflow tests
   - Document how to write new tests
   - Document debugging strategies



