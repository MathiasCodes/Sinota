# Workflow Tests

This directory contains end-to-end workflow tests for Sinota using the Terminal Replay Framework.

## Overview

Workflow tests are YAML files that define sequences of user interactions (events) and expected outcomes (assertions). They enable automated end-to-end testing of complete user workflows.

**Status:** ✅ 32 workflow tests (29 active + 3 ignored)

## Test Categories

### Core Functionality (Tests 01-15)

**01. Basic Text Editing** (`01_basic_text_editing.yaml`)
- Text input, cursor navigation (Home/End/Arrow keys)
- Mode switching (Edit ↔ Select)

**02. Create Multiple Blocks** (`02_create_multiple_blocks.yaml`)
- Block creation with Enter
- Navigation between blocks
- Content persistence

**03. Mode Switching** (`03_mode_switching.yaml`)
- Edit → Select (Escape)
- Select → Edit (Enter)
- Navigation in both modes

**04. Page Navigation** (`04_page_navigation.yaml`)
- Multiple pages
- Page switching
- Content verification

**05. Journal Entry Creation** (`05_journal_entry_creation.yaml`)
- Journal page creation with date
- Block splitting during typing

**06. Delete Operations** (`06_delete_operations.yaml`)
- Backspace in Edit mode
- Delete in Select mode
- Block deletion

**07. Select Mode Navigation** (`07_select_mode_navigation.yaml`)
- Block selection with Arrow keys
- Selection highlighting
- Mode transitions

**08. Character Selection** (`08_character_selection.yaml`)
- Text selection with Shift+Arrow
- Selection in Edit mode
- Character-wise selection

**09. Indentation** (`09_indentation.yaml`)
- Tab/Shift+Tab for indent/outdent
- Parent-child relationships
- Hierarchy visualization

**10. Multi-Block Selection** (`10_multi_block_selection.yaml`)
- Multiple block selection with Shift+Arrow
- Navigation in Select mode

**11. Terminal Resize** (`11_terminal_resize.yaml`)
- Resize event handling
- Content persistence after resize

**12. Complex Editing Workflow** (`12_complex_editing_workflow.yaml`)
- Combined editing operations
- Multi-step workflows

**13. Clipboard Operations** (`13_clipboard_operations.yaml`)
- Copy/paste with Ctrl+Shift+C/V
- Text selection and clipboard

**14-15. Demo Tests** (Ignored)
- `14_new_assertions_demo.yaml` - BufferContains/CursorAt demo (not implemented)
- `15_rendering_assertions_demo.yaml` - Rendering assertions demo (not implemented)

### High Priority (Tests 16-20)

**16. QuickOpen Navigation** (`16_quickopen_navigation.yaml`) — Disabled
- QuickOpen UI not supported in replay mode
- Placeholder test with explanation

**17. Page Link Autocomplete** (`17_page_link_autocomplete.yaml`) — Disabled
- Autocomplete UI not supported in replay mode
- Placeholder test with explanation

**18. Journal Stream Navigation** (`18_journal_stream_navigation.yaml`)
- Toggle between SinglePage and JournalStream modes
- Basic editing in JournalStream mode

**19. Undo/Redo Operations** (`19_undo_redo_operations.yaml`)
- Undo (Ctrl+Z) and Redo (Ctrl+Y)
- Text insertion undo/redo
- Coalescing window breaks with Wait events

**20. Block Deletion in Select Mode** (`20_block_deletion_select_mode.yaml`)
- Delete blocks with Delete/Backspace
- Parent-child relationships
- Subtree deletion

### Medium Priority (Tests 21-22, 26-27)

**21. Cut Operations** (`21_cut_operations.yaml`)
- Cut text with Ctrl+Shift+X
- Paste with Ctrl+Shift+V
- Multiple cut/paste operations

**22. Multi-Block Selection Operations** (`22_multi_block_selection_operations.yaml`)
- Select multiple blocks with Shift+Arrow
- Copy/delete multi-block selections
- Multi-block paste as Markdown list

**26. Mouse Interactions** (`26_mouse_interactions.yaml`) — Disabled
- Mouse click events not implemented in replay mode
- Placeholder test with keyboard navigation fallback

**27. Multi-Page Navigation** (`27_multi_page_navigation.yaml`)
- Multiple pages creation
- Content persistence
- Limited (QuickOpen not supported)

### Low Priority (Tests 23-25, 28)

**23. Scrolling/Viewport** (`23_scrolling_viewport.yaml`)
- 20 blocks exceeding viewport
- Navigation through many blocks
- Boundary tests

**24. Code Block Rendering** (`24_code_block_rendering.yaml`)
- Code blocks with triple backticks
- Language specifiers
- Multi-line code content

**25. Edge Cases** (`25_edge_cases.yaml`)
- Empty blocks
- Special characters
- Boundary navigation

**28. Text Replacement** (`28_text_replacement.yaml`)
- Text selection and replacement
- Multiple replacement operations

**33. Alt+V Paste Shortcut** (`33_alt_v_paste.yaml`)
- Alt+V as alternative paste binding
- Multi-block paste in Select mode
- Terminal compatibility (Windows Terminal workaround)

## YAML Test Format

### Basic Structure

```yaml
name: "Test name"
description: "What this test verifies"

setup:
  - action: CreateDocument
  - action: CreatePage
    page: "Page Name"
  - action: OpenPage
    page: "Page Name"

steps:
  - event: { type: KeyPress, key: "h" }
  - assert: { type: BlockTextIs, block_index: 0, text: "h" }
```

### Setup Actions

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
  date: "2026-01-20"
```

**OpenJournalStream:**
```yaml
- action: OpenJournalStream
```

### Event Types

**KeyPress:**
```yaml
- event: { type: KeyPress, key: "h" }
- event: { type: KeyPress, key: "Enter" }
- event: { type: KeyPress, key: "k", modifiers: ["Ctrl"] }
- event: { type: KeyPress, key: "ArrowDown", modifiers: ["Shift"] }
```

**MouseClick:** (Not yet implemented)
```yaml
- event: { type: MouseClick, x: 10, y: 5 }
```

**Resize:**
```yaml
- event: { type: Resize, width: 120, height: 40 }
```

**Wait:**
```yaml
- event: { type: Wait, duration_ms: 1100 }
```

### Assertion Types

**ModeIs:**
```yaml
- assert: { type: ModeIs, mode: "Edit" }
- assert: { type: ModeIs, mode: "Select" }
```

**PageIs:**
```yaml
- assert: { type: PageIs, page: "Test Page" }
```

**BlockCount:**
```yaml
- assert: { type: BlockCount, count: 3 }
```

**BlockTextIs:**
```yaml
- assert: { type: BlockTextIs, block_index: 0, text: "Hello" }
```

**BlockTextContains:**
```yaml
- assert: { type: BlockTextContains, block_index: 0, text: "ell" }
```

**BlockParentIs:**
```yaml
- assert: { type: BlockParentIs, block_index: 1, parent_index: 0 }
```

**BlockChildCount:**
```yaml
- assert: { type: BlockChildCount, block_index: 0, count: 2 }
```

**BlockDepth:**
```yaml
- assert: { type: BlockDepth, block_index: 1, depth: 1 }
```

**CursorBlockIndex:**
```yaml
- assert: { type: CursorBlockIndex, index: 0 }
```

**CursorByteOffset:**
```yaml
- assert: { type: CursorByteOffset, offset: 5 }
```

**SelectedBlockIndex:**
```yaml
- assert: { type: SelectedBlockIndex, index: 2 }
```

**BufferContains:** (Not yet implemented)
```yaml
- assert: { type: BufferContains, text: "hello", position: [0, 0] }
```

**CursorAt:** (Not yet implemented)
```yaml
- assert: { type: CursorAt, x: 5, y: 0 }
```

## Writing New Tests

### Best Practices

1. **Start with setup:** Define initial state (document, pages, mode)
2. **Add events:** Simulate user interactions step-by-step
3. **Add assertions:** Verify expected outcomes after key events
4. **Keep it focused:** Test one workflow per file
5. **Use descriptive names:** Make test purpose clear
6. **Test incrementally:** Add assertions after each significant event
7. **Use Wait events:** Break undo/redo coalescing windows (1100ms)

### Common Patterns

**Text Input:**
```yaml
- event: { type: KeyPress, key: "H" }
- event: { type: KeyPress, key: "e" }
- event: { type: KeyPress, key: "l" }
- event: { type: KeyPress, key: "l" }
- event: { type: KeyPress, key: "o" }
- assert: { type: BlockTextIs, block_index: 0, text: "Hello" }
```

**Block Creation:**
```yaml
- event: { type: KeyPress, key: "Enter" }
- assert: { type: BlockCount, count: 2 }
- assert: { type: CursorBlockIndex, index: 1 }
```

**Mode Switching:**
```yaml
- event: { type: KeyPress, key: "Escape" }
- assert: { type: ModeIs, mode: "Select" }
- event: { type: KeyPress, key: "Enter" }
- assert: { type: ModeIs, mode: "Edit" }
```

**Text Selection:**
```yaml
- event: { type: KeyPress, key: "ArrowRight", modifiers: ["Shift"] }
- event: { type: KeyPress, key: "ArrowRight", modifiers: ["Shift"] }
- event: { type: KeyPress, key: "ArrowRight", modifiers: ["Shift"] }
```

**Indentation:**
```yaml
- event: { type: KeyPress, key: "Tab" }
- assert: { type: BlockParentIs, block_index: 1, parent_index: 0 }
- assert: { type: BlockDepth, block_index: 1, depth: 1 }
```

### Limitations

**QuickOpen and Autocomplete:**
- QuickOpen (Ctrl+K) and Page Link Autocomplete (`[[`) are not supported in replay mode
- These features require overlay UI interaction that cannot be replayed
- Tests for these features should be disabled placeholders

**Mouse Interactions:**
- Mouse click events are not yet implemented in the replay engine
- Tests requiring mouse clicks should use keyboard navigation as fallback

**Journal Stream Mode:**
- `PageIs` and block assertions (like `BlockTextIs`) are NOT supported in JournalStream mode
- Only `ModeIs` and `CursorByteOffset` work in JournalStream mode
- Day navigation with Ctrl+Up/Down is not yet supported

**Multi-Block Paste:**
- Multi-block paste creates a Markdown list (`- B\n- C\n- D`) in a single block
- It does NOT create separate blocks for each pasted block

## Running Tests

Run all workflow tests:
```bash
cargo test --test workflow_tests
```

Run a specific test:
```bash
cargo test --test workflow_tests -- 01_basic_text_editing
```

Run with output:
```bash
cargo test --test workflow_tests -- --nocapture
```

## Test Results

**Current Status:** ✅ 31 tests (28 active + 3 ignored)

```
=== Test Results ===
Total:  31
Passed: 31
Failed: 0
```

**Ignored Tests:**
- `14_new_assertions_demo.yaml` - BufferContains/CursorAt not implemented
- `15_rendering_assertions_demo.yaml` - Rendering assertions not implemented
- `16_quickopen_navigation.yaml` - QuickOpen UI not supported
- `17_page_link_autocomplete.yaml` - Autocomplete UI not supported
- `26_mouse_interactions.yaml` - Mouse clicks not implemented

## See Also

- `../DESIGN.md` - Complete framework design documentation
- `../../spec/100-ui-integration-testing.md` - UI testing specification
- `../types.rs` - Event and assertion type definitions
- `../engine.rs` - Replay engine implementation

