# UI Integration Testing

---

## 1. Overview

This specification defines a comprehensive UI integration testing strategy for Sinota that enables automated verification of UI components and user workflows. The goal is to provide AI agents and developers with confidence that all UI functionality works correctly after changes.

### 1.2 Goals

**Primary Goals:**
1. Enable automated verification of UI functionality
2. Detect regressions in keymap → command → rendering pipeline
3. Provide confidence for refactoring and feature additions
4. Support AI agents in verifying changes

**Non-Goals:**
- Visual pixel-perfect testing (not applicable for TUI)
- Performance testing (covered by existing benchmarks)
- Accessibility testing (out of scope)

---

## 2. Testing Architecture

### 2.1 Three-Layer Strategy

```
                    E2E Tests (5%)
                 ┌─────────────────┐
                 │ Terminal Replay │
                 │ User Workflows  │
                 └─────────────────┘
              
           Integration Tests (15%)
        ┌──────────────────────────┐
        │ UI Component Integration │
        │ Keymap → Render Pipeline │
        └──────────────────────────┘
    
         Unit Tests (80%)
    ┌────────────────────────────────┐
    │ Commands, Rendering, Widgets   │
    │ Headless Core (existing)       │
    └────────────────────────────────┘
```

**Layer 1: Unit Tests**
- Scope: Individual functions and components
- Location: `src/*/tests/`

**Layer 2: UI Integration Tests**
- Scope: Keymap → Command → Rendering → Buffer
- Location: `src/ui/tests/integration/`
- Tools: `ratatui::buffer::Buffer`, custom test utilities

**Layer 3: End-to-End Tests**
- Scope: Complete user workflows
- Location: `tests/ui_workflows/`
- Tools: Terminal replay framework

### 2.2 Leveraging Headless-Core Architecture

**Advantages:**
- Core logic already fully tested (commands, document, text)
- UI tests only need to verify input mapping and rendering
- Clear separation: Core (business logic) vs UI (presentation)

**Test Strategy:**
1. **Core Tests:** Business logic
2. **UI Tests:** Input mapping (keymap) + Output rendering (widgets)
3. **Integration:** Core + UI together (keymap → command → render)

---

## 3. UI Integration Tests (Layer 2)

### 3.1 Test Utilities

**Module:** `src/ui/test_utils.rs`

**Core Functions:**
- `render_to_buffer(widget, area) -> Buffer` - Render widget to buffer
- `render_to_buffer_with_config(widget, area, config) -> Buffer` - Render with custom config
- `assert_buffer_contains(buffer, text, position)` - Assert text at position
- `assert_cursor_at(buffer, x, y)` - Assert cursor position
- `assert_buffer_line(buffer, line_no, expected)` - Assert entire line
- `create_test_document() -> Document` - Create test document with sample data

**Pattern:**
```rust
// Arrange
let mut executor = CommandExecutor::new(1000);
executor.execute(Command::InsertText { text: "hello".to_string() });

// Act
let buffer = render_to_buffer(&executor, 80, 24);

// Assert
assert_buffer_contains(&buffer, "hello", (0, 0));
assert_cursor_at(&buffer, 5, 0);
```

**Configuration Testing Pattern:**
```rust
// Test with custom configuration
let mut config = VisualConfig::default();
config.standard_bullet = "- ".to_string();

let buffer = render_to_buffer_with_config(&executor, 80, 24, config);
assert_buffer_contains(&buffer, "- hello", (0, 0));
```

### 3.2 Test Categories

**A. Keymap Integration Tests**
- Scope: Keymap → Command mapping
- Coverage: All key bindings in all modes (Edit, Select, Journal Stream)
- Location: `src/ui/tests/integration/keymap_tests.rs`

**B. Rendering Integration Tests**
- Scope: Command → Rendering → Buffer
- Coverage: All widgets with realistic data
- Location: `src/ui/tests/integration/rendering_tests.rs`

**C. Configuration Variant Tests**
- Scope: Rendering with different VisualConfig settings
- Coverage: Important configuration variants (bullets, borders, line numbers, etc.)
- Location: `src/ui/tests/integration/config_variant_tests.rs`

**D. Overlay Integration Tests**
- Scope: QuickOpen, Autocomplete overlays
- Coverage: Open, filter, select, close workflows
- Location: `src/ui/tests/integration/overlay_tests.rs`

**E. Mouse Integration Tests**
- Scope: Mouse events → Commands
- Coverage: Click-to-position, Ctrl+Click
- Location: `src/ui/tests/integration/mouse_tests.rs`

### 3.3 Configuration Variant Testing

**Motivation:**
- Default configuration tests only verify one rendering path
- Users can customize many visual settings (bullets, borders, line numbers, etc.)
- Configuration changes can break rendering in subtle ways
- Need to verify important configuration variants work correctly

**Testing Strategy:**
- **Baseline:** All existing tests use default configuration
- **Variants:** Add focused tests for important configuration options
- **Approach:** Hybrid strategy (parametric + dedicated tests)

**Configuration Categories to Test:**

**A. Bullet Variants**
- Standard bullet test values: `"• "`, `"- "`, `"* "`, `""`
- Collapsed bullet test values: `"▶ "`, `"> "`, `"* "`, `""`
- Impact: Text positioning, wrapping, cursor placement
- Tests: ~6 parametric tests (standard + collapsed)

**B. Code Block Configuration**
- Border styles: `None`, `Single`, `Double`, `Rounded`
- Line numbers: `true`, `false`
- Language labels: `true`, `false`
- Tests: ~6 dedicated tests

**C. Indentation Variants**
- Indent widths: `0`, `2`, `4`
- Impact: Hierarchical block rendering, wrapping
- Tests: ~3 parametric tests

**D. Page Header Configuration**
- Enabled: `true`, `false`
- Alignment: `Left`, `Center`, `Right`
- Separators: various combinations
- Tests: ~3 dedicated tests

**E. HTTP Link Icons**
- Show icons: `true`, `false`
- Impact: Link rendering, text positioning
- Tests: ~2 dedicated tests

**Implementation Pattern:**
```rust
#[test]
fn test_bullet_variants() {
    let bullets = vec!["• ", "- ", "* ", ""];
    for bullet in bullets {
        let (executor, _, _) = setup_page_with_blocks(&["Test"]);
        let mut config = VisualConfig::default();
        config.standard_bullet = bullet.to_string();

        let buffer = render_page_to_buffer_with_config(&executor, 80, 24, config);
        let line0 = get_buffer_line(&buffer, 0);
        assert!(line0.starts_with(bullet));
    }
}
```

**Expected Test Count:**
- Bullet variants: 4 tests
- Code block variants: 6 tests
- Indent variants: 3 tests
- Page header variants: 3 tests
- HTTP link icons: 2 tests
- **Total: ~18 new configuration variant tests**

### 3.4 Acceptance Criteria

**Coverage:**
- ✅ All keymap bindings tested (Edit, Select, Journal Stream modes)
- ✅ All widgets tested with realistic data
- ✅ Important configuration variants tested (bullets, borders, line numbers, etc.)
- ✅ All overlays tested (open, interact, close)
- ✅ All mouse interactions tested

**Quality:**
- ✅ Tests run in < 5 seconds
- ✅ Tests are deterministic (no flakiness)
- ✅ Tests use realistic data (not minimal fixtures)
- ✅ Configuration tests cover most common user customizations

---

## 4. End-to-End Tests (Layer 3)

### 4.1 Terminal Replay Framework

**Concept:**
- Record user interactions as sequence of events
- Replay events and verify terminal output
- Store test cases as JSON/YAML files

**Event Types:**
- `KeyPress { key, modifiers }` - Keyboard input
- `MouseClick { x, y, modifiers }` - Mouse input
- `Resize { width, height }` - Terminal resize
- `Wait { duration_ms }` - Pause between events

**Assertion Types:**
- `BufferContains { text, position }` - Text at position
- `CursorAt { x, y }` - Cursor position
- `ModeIs { mode }` - Editor mode
- `PageIs { name }` - Current page

### 4.2 Test Format

**Example:** `tests/ui_workflows/create_journal_entry.yaml`
```yaml
name: "Create journal entry and navigate"
description: "User creates a journal entry, adds text, and navigates"

setup:
  - create_document: {}
  - open_today_journal: {}

steps:
  - event: { key: "h" }
  - event: { key: "e" }
  - event: { key: "l" }
  - event: { key: "l" }
  - event: { key: "o" }
  - assert: { buffer_contains: { text: "hello", position: [0, 0] } }
  - assert: { cursor_at: { x: 5, y: 0 } }
  - event: { key: "Enter" }
  - assert: { cursor_at: { x: 0, y: 1 } }
```

### 4.3 Implemented Workflows

**Core Functionality (Tests 01-15):**
1. Basic text editing and cursor navigation
2. Multiple block creation
3. Mode switching (Edit ↔ Select)
4. Page navigation
5. Journal entry creation
6. Delete operations (Backspace/Delete)
7. Select mode navigation
8. Character selection with Shift+Arrow
9. Indentation (Tab/Shift+Tab)
10. Multi-block selection
11. Terminal resize handling
12. Complex editing workflows
13. Clipboard operations (Copy/Paste)
14-15. Demo / example rendering assertion coverage

**High Priority (Tests 16-20):**
16. QuickOpen navigation (disabled - UI not supported)
17. Page link autocomplete (disabled - UI not supported)
18. Journal Stream navigation
19. Undo/Redo operations
20. Block deletion in Select mode with subtrees

**Medium Priority (Tests 21-22, 26-27):**
21. Cut operations (`Ctrl+X`)
22. Multi-block selection operations
26. Mouse interactions (disabled - not implemented)
27. Multi-page navigation (limited)

**Low Priority (Tests 23-25, 28):**
23. Scrolling and viewport with 20+ blocks
24. Code block rendering with triple backticks
25. Edge cases (empty blocks, special characters)
28. Text replacement with selection

### 4.4 Framework Implementation

**Features:**
- Event execution (KeyPress, Resize, Wait)
- Assertion verification (ModeIs, PageIs, BlockCount, BlockTextIs, etc.)
- Setup actions (CreateDocument, CreatePage, OpenPage, CreateJournalEntry, OpenJournalStream)
- YAML test parsing with serde_yaml
- Test discovery from workflows/ directory


**Implemented capabilities:**
- BufferContains assertion via rendered terminal buffer
- CursorAt assertion via rendered cursor position
- Event execution for KeyPress, Resize, Wait
- Visual assertions for rendered single-page style views

**Remaining limitations / gaps:**
- Mouse click events are not yet implemented in the replay engine
- QuickOpen UI is not yet supported in replay mode
- Page-link autocomplete UI is not yet supported in replay mode
- Journal Stream visual rendering is not yet supported in replay assertions

### 4.5 Acceptance Criteria

**Coverage:**
- ✅ Core editing, navigation, clipboard, selection, undo/redo workflows are covered
- ✅ Replay assertions cover rendered buffer text and cursor position
- 🚧 QuickOpen, page-link autocomplete, and mouse workflows are not yet replay-covered
- 🚧 Journal Stream is only partially covered because replay rendering is missing there

**Quality:**
- ✅ Tests run in < 10 seconds
- ✅ Tests are maintainable (YAML format, clear structure)
- ✅ Tests provide clear failure messages
- ✅ Implemented workflows pass; placeholder/unsupported flows remain documented separately

---

## 6. CI/CD Integration

### 6.1 Test Categories

**Fast Tests (< 1s):**
- Unit tests (core, commands)
- Widget tests (rendering)
- Keymap tests

**Medium Tests (1-5s):**
- UI integration tests
- Acceptance tests

**Slow Tests (> 5s):**
- End-to-end workflow tests
- Performance benchmarks

### 6.2 CI Strategy

**Pull Request Checks:**
- Run fast + medium tests
- Fail on any test failure
- Report coverage metrics

**Nightly Builds:**
- Run all tests (including slow E2E)
- Run performance benchmarks
- Generate coverage reports

---

## 7. Success Metrics

### 7.1 Coverage Targets

**After Phase 1:**
- ✅ 100+ UI integration tests
- ✅ All keymap bindings covered
- ✅ All widgets covered
- ✅ CI/CD runs in < 2 minutes

**After Phase 2:**
- ✅ 10+ end-to-end workflow tests
- ✅ All critical user journeys covered
- ✅ Automated regression detection

**Long-term:**
- ✅ 1500+ total tests
- ✅ 90%+ code coverage
- ✅ < 5 minute CI/CD pipeline

### 7.2 Quality Metrics

**Test Quality:**
- Zero flaky tests (100% deterministic)
- Clear failure messages
- Fast execution (< 10s for full suite)

**Maintainability:**
- Tests are easy to write
- Tests are easy to understand
- Tests are easy to update

---

## 8. Portable Key Input And Manual Platform Gates

### 8.1 Linux PTY Layer

Portable-keymap work uses `tests/keymap_pty_integration.rs` on Linux. It launches
`CARGO_BIN_EXE_sinota --key-debug` in a real pseudo-terminal with a controlled
`TERM=xterm-256color`, bounded timeout, deterministic child cleanup, no shell,
no workspace, and no network. A PTY crate may be added only as a dev-dependency;
`portable-pty` is preferred over bespoke unsafe PTY code.

The PTY layer proves terminal bytes through Crossterm normalization to canonical
keymap tokens for representative direct, two-key, three-key, Escape, and
Backspace-control inputs. Separate in-process dispatch tests consume those
canonical identities, and separate final-buffer tests cover Pending Status Bar
and Which-Key rendering. The combined layers, not the PTY test alone, form the
end-to-end portability evidence.

Required focused command:

`cargo test --test keymap_pty_integration -- --test-threads=1`

### 8.2 Manual Compatibility Matrix

The minimum named rows are:

- KDE Konsole on Linux;
- Kitty on Linux;
- Windows Terminal with PowerShell 7.

Each executed row records OS, terminal, shell, `TERM` where applicable, Sinota
version and commit, date, and every scenario result. Version details of OS,
terminal, and shell, relevant keyboard settings, and indistinguishable key
combinations are optional notes and are recorded only when they explain a
result. Scenarios cover direct, two-key, and three-key commands; Which-Key
namespaces; cancellation and invalid continuations; Command List execution; word
deletion and hard-line input; indexed links; active/reference opening;
retired-binding no-ops; Table Editor Escape; and narrow Which-Key rendering.

All named rows are mandatory archive gates. An unexecuted row is never inferred
as passing, and an executed platform failure is blocking and cannot be
downgraded to pending.

### 8.3 User Scenarios In A Pseudo-Terminal

`tests/user_scenarios_pty/` runs what a user would otherwise try by hand where Sinota
meets the world outside: files changed by other programs, missing permissions, Git, a
killed process, and a drive which is removed. All of it runs on Linux, and the scenarios
with a drive also on Windows, apart from what only one system has. A test starts the real
program with a home, configuration, and state directory of its own, sends keys,
and reads the screen as a terminal shows it.

- A new manual test on Linux SHOULD become a scenario here, unless it needs another
  program with a window or a judgement such as the wording of a text.
- An awaited event has a generous deadline. A fixed time is only waited for
  something which must not happen, so that a busy computer cannot make a test fail.
- Rules in detail are tested in-process; a scenario covers the way through the
  whole program.
- A scenario which relies on file permissions is skipped as root.
- A scenario with a drive runs on Linux in a user and mount namespace of its own, so it
  needs no root and its mounts are visible to no other program. Removing the drive ends its
  file system, as for a real one. Where the system does not allow this, as in some
  containers, the scenario is skipped and says so on the terminal.
- On Windows, the drive is a virtual disk. These scenarios need administrator rights, two
  fixed drive letters, and the clipboard of the system. Therefore they only run in GitHub
  Actions, or elsewhere if `SINOTA_TEST_DRIVES` is set, and are skipped visibly otherwise.

---

## 9. References

**Related Specifications:**
- `spec/10-core-architecture.md` - System architecture
- `spec/20-editor-interaction.md` - Editor behavior
- `spec/40-rendering-pipeline.md` - Rendering pipeline
- `spec/50-command-model.md` - Command execution

**External Resources:**
- `ratatui` documentation - Widget testing
- `insta` crate - Snapshot testing
- Rust testing best practices

---

## 10. Open Questions

1. **Snapshot format:** Should we use `insta` or custom format?
2. **Test data:** Should we use fixtures or generate data in tests?
3. **CI timeout:** What is acceptable timeout for full test suite?
4. **Coverage tool:** Should we integrate `tarpaulin` or similar?

---
