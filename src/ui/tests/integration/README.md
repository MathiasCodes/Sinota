# UI Integration Testing Guide

This directory contains integration tests for Sinota's UI layer. These tests verify that UI components correctly map user input to commands and render the resulting state.

## Overview

### Testing Strategy

Sinota uses a **three-layer testing approach**:

1. **Unit Tests (80%)** — Test individual functions and modules in isolation
2. **Integration Tests (15%)** — Test UI component interactions (this directory)
3. **End-to-End Tests (5%)** — Test complete user workflows (future)

### What Integration Tests Cover

Integration tests in this directory verify:

- **Keymap → Command mapping** — Key presses produce correct commands
- **Command → Rendering** — Commands produce correct visual output
- **Mouse → Command mapping** — Mouse events produce correct commands
- **Overlay behavior** — QuickOpen and Autocomplete work correctly
- **Configuration variants** — VisualConfig options render correctly

### What Integration Tests Do NOT Cover

- **Business logic** — Tested in `src/core/commands/tests/`
- **Document model** — Tested in `src/core/document/tests/`
- **Complete workflows** — Will be tested in E2E tests (future)

## Test Organization

```
src/ui/tests/integration/
├── README.md                    # This file
├── mod.rs                       # Module declarations
├── keymap_tests.rs              # Keymap → Command tests (27 tests)
├── rendering_tests.rs           # Command → Rendering tests (32 tests)
├── config_variant_tests.rs      # Configuration variant tests (22 tests)
├── overlay_tests.rs             # Overlay behavior tests (23 tests)
└── mouse_tests.rs               # Mouse → Command tests (15 tests)
```

**Total:** 119 integration tests

## Writing Integration Tests

### Basic Pattern

All integration tests follow the **Arrange-Act-Assert (AAA)** pattern:

```rust
#[test]
fn test_feature_name() {
    // Arrange: Set up test state
    let (mut executor, page_key, block_ids) = setup_page_with_blocks(&["Block 1", "Block 2"]);
    
    // Act: Execute the action
    let result = executor.execute(Command::SomeCommand);
    
    // Assert: Verify the result
    assert!(result.success);
    assert_eq!(executor.cursor().block_id, block_ids[1]);
}
```

### Test Utilities

The `src/ui/test_utils.rs` module provides helper functions for common test scenarios:

#### Document Setup

```rust
// Create executor with simple blocks
let (executor, page_key, block_ids) = setup_page_with_blocks(&["First", "Second"]);

// Create hierarchical structure
let (executor, page_key, block_ids) = setup_hierarchical_page(&[
    ("Parent", 0),
    ("Child 1", 1),
    ("Child 2", 1),
]);

// Create journal stream
let start_date = NaiveDate::from_ymd_opt(2024, 1, 1).unwrap();
let (executor, days) = setup_journal_stream(start_date, 3, 2);
```

#### Rendering Tests

```rust
// Render page to buffer
let buffer = render_page_to_buffer(&executor, &page_key, 80, 24);

// Render with custom config
let config = create_config_with_bullet("-");
let buffer = render_page_to_buffer_with_config(&executor, &page_key, 80, 24, &config);

// Assert buffer contents
assert_buffer_contains(&buffer, "Expected text", 0, 1);
assert_buffer_line(&buffer, 0, "• First block");
assert_cursor_at(&buffer, 5, 2);
```

### Configuration Variant Testing

To test different VisualConfig options, use the config helper functions:

```rust
// Test custom bullet prefix
let config = create_config_with_bullet("-");
let buffer = render_page_to_buffer_with_config(&executor, &page_key, 80, 24, &config);
assert_buffer_line(&buffer, 0, "- First block");

// Test custom code block border
let config = create_config_with_code_block_border(BorderStyle::Double);
let buffer = render_page_to_buffer_with_config(&executor, &page_key, 80, 24, &config);

// Test custom indent width
let config = create_config_with_indent(4);
let buffer = render_page_to_buffer_with_config(&executor, &page_key, 80, 24, &config);
```

## Test Categories

### Keymap Tests (`keymap_tests.rs`)

Test that key presses produce the correct commands in each mode.

**Coverage:**
- Edit mode: Navigation, editing, mode switches, special keys
- Select mode: Block selection, operations, mode switches
- Journal Stream mode: Navigation, jump commands
- Multi-key sequences (gg, gj, etc.)
- Modifier combinations (Shift, Ctrl, Alt)

**Example:**
```rust
#[test]
fn test_edit_arrow_keys() {
    let app = create_test_app();
    
    // Test arrow key mappings
    assert_eq!(app.handle_key(KeyCode::Left), Some(Command::MoveLeft));
    assert_eq!(app.handle_key(KeyCode::Right), Some(Command::MoveRight));
    assert_eq!(app.handle_key(KeyCode::Up), Some(Command::MoveUp));
    assert_eq!(app.handle_key(KeyCode::Down), Some(Command::MoveDown));
}
```

### Rendering Tests (`rendering_tests.rs`)

Test that commands produce the correct visual output in the buffer.

**Coverage:**
- Simple text rendering
- Hierarchical blocks with indentation
- Code blocks with syntax highlighting
- Character and multi-block selection
- Page headers and date headers
- Wrapping and scrolling
- Unicode and special characters

**Example:**
```rust
#[test]
fn test_render_hierarchical_blocks() {
    let (executor, page_key, _) = setup_hierarchical_page(&[
        ("Parent", 0),
        ("Child", 1),
    ]);

    let buffer = render_page_to_buffer(&executor, &page_key, 80, 24);

    assert_buffer_line(&buffer, 1, "• Parent");
    assert_buffer_line(&buffer, 2, "  • Child");
}
```

### Configuration Variant Tests (`config_variant_tests.rs`)

Test that VisualConfig options render correctly.

**Coverage:**
- Bullet prefix variants (default, dash, asterisk, empty)
- Code block border styles (None, Single, Double, Rounded)
- Code block features (line numbers, language labels)
- Indentation widths (0, 2, 4)
- Page header alignment (left, center, right)
- HTTP link icons (enabled/disabled)

**Example:**
```rust
#[test]
fn test_code_block_border_double() {
    let (executor, page_key, _) = setup_page_with_blocks(&["```rust\nlet x = 1;\n```"]);
    let config = create_config_with_code_block_border(BorderStyle::Double);

    let buffer = render_page_to_buffer_with_config(&executor, &page_key, 80, 24, &config);

    assert_buffer_contains(&buffer, "╔", 0, 1); // Double border top-left
}
```

### Overlay Tests (`overlay_tests.rs`)

Test QuickOpen and Autocomplete overlay behavior.

**Coverage:**
- QuickOpen: Open/close, filtering, selection, create new page
- Autocomplete: Trigger, query updates, filtering, suggestions
- Popup layout: Positioning, resize handling, boundary cases

**Example:**
```rust
#[test]
fn test_quick_open_filters_pages_by_typing() {
    let mut app = create_test_app_with_pages(&["Alpha", "Beta", "Gamma"]);

    app.handle_key_with_modifiers(KeyCode::Char('k'), KeyModifiers::CONTROL);
    app.handle_key(KeyCode::Char('a'));

    let overlay = app.overlay_state.as_ref().unwrap();
    assert_eq!(overlay.filtered_pages.len(), 1);
    assert_eq!(overlay.filtered_pages[0].0, "Alpha");
}
```

### Mouse Tests (`mouse_tests.rs`)

Test mouse event handling and coordinate mapping.

**Coverage:**
- Click-to-position in all modes (Edit, Select, Journal Stream)
- Screen → Visual row mapping
- Visual row → Document position mapping
- Edge cases (indented blocks, empty blocks, invalid blocks)

**Example:**
```rust
#[test]
fn test_click_to_position_edit_mode() {
    let (mut executor, _, block_ids) = setup_page_with_blocks(&["Hello world"]);

    let result = executor.execute(Command::ClickToPosition {
        block_id: block_ids[0],
        char_offset: 6,
    });

    assert!(result.success);
    if let EditorMode::Edit { cursor, .. } = executor.editor_mode() {
        assert_eq!(cursor.byte_offset, 6);
    }
}
```

## Common Patterns

### Testing Mode Switches

```rust
#[test]
fn test_mode_switch() {
    let (mut executor, _, _) = setup_page_with_blocks(&["Test"]);

    // Start in Edit mode
    assert!(matches!(executor.editor_mode(), EditorMode::Edit { .. }));

    // Switch to Select mode
    executor.execute(Command::EnterSelectionMode);
    assert!(matches!(executor.editor_mode(), EditorMode::Select { .. }));
}
```

### Testing Cursor Position

```rust
#[test]
fn test_cursor_movement() {
    let (mut executor, _, block_ids) = setup_page_with_blocks(&["Hello"]);

    executor.execute(Command::MoveRight);

    if let EditorMode::Edit { cursor, .. } = executor.editor_mode() {
        assert_eq!(cursor.byte_offset, 1);
    }
}
```

### Testing Selection

```rust
#[test]
fn test_character_selection() {
    let (mut executor, _, _) = setup_page_with_blocks(&["Hello"]);

    executor.execute(Command::ExtendSelectionRight);

    if let EditorMode::Edit { char_selection, .. } = executor.editor_mode() {
        assert!(char_selection.is_some());
    }
}
```

## Troubleshooting

### Test Fails with "Buffer mismatch"

**Problem:** `assert_buffer_line()` or `assert_buffer_contains()` fails.

**Solution:**
1. Print the actual buffer: `println!("{:?}", buffer);`
2. Check for off-by-one errors in line numbers (0-based)
3. Check for extra spaces or formatting differences
4. Verify the expected text matches exactly (including bullets, indentation)

### Test Fails with "Cursor not found"

**Problem:** `assert_cursor_at()` fails to find cursor.

**Solution:**
1. Verify cursor is visible in the viewport
2. Check if cursor is on the expected block
3. Ensure the block is not scrolled out of view
4. Print cursor position: `println!("{:?}", executor.cursor());`

### Test Fails with "Command not executed"

**Problem:** `result.success` is false.

**Solution:**
1. Check command preconditions (e.g., valid block ID)
2. Verify mode is correct for the command
3. Check if command is implemented
4. Print error message: `println!("{:?}", result);`

## Best Practices

### Do's

✅ **Use descriptive test names** — `test_click_on_empty_block` not `test_click_1`
✅ **Test one thing per test** — Focus on a single behavior
✅ **Use helper functions** — Reuse setup code from `test_utils.rs`
✅ **Test edge cases** — Empty blocks, boundaries, invalid input
✅ **Keep tests fast** — Integration tests should run in < 5 seconds total

### Don'ts

❌ **Don't test implementation details** — Test behavior, not internals
❌ **Don't duplicate unit tests** — Integration tests verify interactions
❌ **Don't make tests brittle** — Avoid hardcoded positions when possible
❌ **Don't skip cleanup** — Use `_` prefix for unused variables
❌ **Don't ignore test failures** — Fix or document why test is disabled

## Running Tests

```bash
# Run all integration tests
cargo test --lib ui::tests::integration

# Run specific test file
cargo test --lib ui::tests::integration::keymap_tests

# Run specific test
cargo test --lib test_click_to_position_edit_mode

# Run with output
cargo test --lib ui::tests::integration -- --nocapture
```

## Adding New Tests

1. **Choose the right file** — Keymap, rendering, config, overlay, or mouse
2. **Follow the AAA pattern** — Arrange, Act, Assert
3. **Use helper functions** — Reuse setup code from `test_utils.rs`
4. **Add descriptive comments** — Explain what you're testing and why
5. **Run tests locally** — Ensure all tests pass before committing
6. **Update this README** — If you add new patterns or utilities

## References

- **Specification:** `spec/100-ui-integration-testing.md`
- **Test Utilities:** `src/ui/test_utils.rs`
- **Core Tests:** `src/core/commands/tests/`
- **Acceptance Tests:** `tests/acceptance_*.rs`


