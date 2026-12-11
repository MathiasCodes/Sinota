// Terminal Replay Framework - Type Definitions
//
// This module defines the core types for the terminal replay framework:
// - Event types (KeyPress, MouseClick, Resize, Wait)
// - Assertion types (BufferContains, CursorAt, ModeIs, PageIs, BlockCount)
// - Setup actions (CreateDocument, CreatePage, etc.)
// - Test structure (WorkflowTest)
//
// See tests/ui_workflows/DESIGN.md for complete design documentation.

use serde::{Deserialize, Serialize};

/// Event types that can be replayed
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Event {
    /// Keyboard key press
    KeyPress {
        key: String,
        #[serde(default)]
        modifiers: Vec<String>,
    },
    /// Mouse click
    MouseClick {
        x: u16,
        y: u16,
        #[serde(default)]
        modifiers: Vec<String>,
    },
    /// Terminal resize
    Resize { width: u16, height: u16 },
    /// Wait/pause
    Wait { duration_ms: u64 },
}

/// Assertion types for verifying state
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Assertion {
    // ===== Visual/Rendering Assertions (require rendering pipeline) =====
    /// Verify text appears at position in terminal buffer
    /// position is (column, row) in 0-based terminal coordinates
    BufferContains {
        text: String,
        position: (u16, u16), // (column, row)
        #[serde(default = "default_case_sensitive")]
        case_sensitive: bool,
    },

    /// Verify cursor position in terminal (visual position after rendering)
    /// (x, y) are 0-based terminal coordinates
    CursorAt { x: u16, y: u16 },

    /// Verify number of visual lines in rendered output
    /// Counts all rendered lines including wrapped lines, headers, spacing
    VisualLineCount { count: usize },

    /// Verify a specific block is visible at a terminal row
    /// block_index is 0-based index in depth-first traversal
    /// row is 0-based terminal row where block should start
    BlockVisibleAt { block_index: usize, row: u16 },

    // ===== Mode and Page Assertions =====
    /// Verify editor mode
    ModeIs { mode: String },
    /// Verify current page
    PageIs { page: String },

    // ===== Block Structure Assertions =====
    /// Verify number of root blocks on current page
    BlockCount { count: usize },

    // ===== Block Content Assertions =====
    /// Verify exact text content of a specific block
    /// block_index is 0-based index in page.root_blocks (depth-first traversal)
    BlockTextIs { block_index: usize, text: String },

    /// Verify block contains substring
    /// block_index is 0-based index in page.root_blocks (depth-first traversal)
    BlockTextContains { block_index: usize, text: String },

    // ===== Block Hierarchy Assertions =====
    /// Verify block's parent
    /// block_index and parent_index are 0-based indices in depth-first traversal
    /// parent_index: None means block should be a root block
    BlockParentIs {
        block_index: usize,
        parent_index: Option<usize>,
    },

    /// Verify number of direct children
    /// block_index is 0-based index in depth-first traversal
    BlockChildCount { block_index: usize, count: usize },

    /// Verify indentation depth (0 = root, 1 = first level child, etc.)
    /// block_index is 0-based index in depth-first traversal
    BlockDepth { block_index: usize, depth: usize },

    // ===== Cursor Position Assertions (document model) =====
    /// Verify which block the cursor is in (Edit mode only)
    /// index is 0-based index in depth-first traversal
    CursorBlockIndex { index: usize },

    /// Verify exact text content of the block currently under the cursor
    CursorBlockTextIs { text: String },

    /// Verify cursor's byte offset within its block (Edit mode only)
    CursorByteOffset { offset: usize },

    // ===== Selection Assertions =====
    /// Verify which block is selected (Select mode only)
    /// index is 0-based index in depth-first traversal
    SelectedBlockIndex { index: usize },

    /// Verify character selection exists (Edit mode only)
    HasCharSelection { expected: bool },
}

fn default_case_sensitive() -> bool {
    true
}

/// Setup actions to prepare test environment
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action")]
pub enum SetupAction {
    /// Create a new empty document
    CreateDocument,
    /// Create a new page
    CreatePage { page: String },
    /// Open an existing page
    OpenPage { page: String },
    /// Insert text into the current block
    InsertText { text: String },
    /// Run a no-argument editor command directly
    RunCommand { command: String },
    /// Create a journal entry
    CreateJournalEntry {
        #[serde(default)]
        date: Option<String>,
    },
    /// Open journal stream view
    OpenJournalStream,
}

/// A single test step (either an event or an assertion)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TestStep {
    /// Execute a setup-style action during the test
    Action(SetupAction),
    /// Execute an event
    Event { event: Event },
    /// Verify an assertion
    Assert { assert: Assertion },
}

/// Complete workflow test definition
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkflowTest {
    /// Test name
    pub name: String,
    /// Test description
    pub description: String,
    /// Setup actions to run before test steps
    #[serde(default)]
    pub setup: Vec<SetupAction>,
    /// Test steps (events and assertions)
    pub steps: Vec<TestStep>,
    /// Source file path (not serialized, set during parsing)
    #[serde(skip)]
    pub source_file: Option<String>,
}

/// Result of running a workflow test
#[derive(Debug, Clone, PartialEq)]
pub struct TestResult {
    /// Test name
    pub name: String,
    /// Whether the test passed
    pub passed: bool,
    /// Error message if test failed
    pub error: Option<String>,
    /// Step number where test failed (0-based)
    pub failed_step: Option<usize>,
    /// YAML context around the failed step (for better error messages)
    pub yaml_context: Option<String>,
}

impl TestResult {
    /// Create a passing test result
    pub fn pass(name: String) -> Self {
        Self {
            name,
            passed: true,
            error: None,
            failed_step: None,
            yaml_context: None,
        }
    }

    /// Create a failing test result
    pub fn fail(name: String, step: usize, error: String) -> Self {
        Self {
            name,
            passed: false,
            error: Some(error),
            failed_step: Some(step),
            yaml_context: None,
        }
    }

    /// Create a failing test result with YAML context
    pub fn fail_with_context(
        name: String,
        step: usize,
        error: String,
        yaml_context: String,
    ) -> Self {
        Self {
            name,
            passed: false,
            error: Some(error),
            failed_step: Some(step),
            yaml_context: Some(yaml_context),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_event_serialization() {
        // KeyPress event
        let key_event = Event::KeyPress {
            key: "h".to_string(),
            modifiers: vec![],
        };
        let yaml = serde_yaml::to_string(&key_event).unwrap();
        assert!(yaml.contains("type: KeyPress"));
        assert!(yaml.contains("key: h"));

        // KeyPress with modifiers
        let key_event_mod = Event::KeyPress {
            key: "c".to_string(),
            modifiers: vec!["Ctrl".to_string(), "Shift".to_string()],
        };
        let yaml = serde_yaml::to_string(&key_event_mod).unwrap();
        assert!(yaml.contains("modifiers"));
    }

    #[test]
    fn test_assertion_serialization() {
        // BufferContains assertion
        let assertion = Assertion::BufferContains {
            text: "hello".to_string(),
            position: (0, 0),
            case_sensitive: true,
        };
        let yaml = serde_yaml::to_string(&assertion).unwrap();
        assert!(yaml.contains("type: BufferContains"));
        assert!(yaml.contains("text: hello"));

        // CursorAt assertion
        let cursor = Assertion::CursorAt { x: 5, y: 0 };
        let yaml = serde_yaml::to_string(&cursor).unwrap();
        assert!(yaml.contains("type: CursorAt"));
    }

    #[test]
    fn test_workflow_test_deserialization() {
        let yaml = r#"
name: "Test workflow"
description: "A simple test"
setup:
  - action: CreateDocument
  - action: CreatePage
    page: "Test"
steps:
  - event:
      type: KeyPress
      key: "h"
  - assert:
      type: BufferContains
      text: "h"
      position: [0, 0]
"#;
        let test: WorkflowTest = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(test.name, "Test workflow");
        assert_eq!(test.setup.len(), 2);
        assert_eq!(test.steps.len(), 2);
    }

    #[test]
    fn test_test_result() {
        let pass = TestResult::pass("test1".to_string());
        assert!(pass.passed);
        assert!(pass.error.is_none());

        let fail = TestResult::fail("test2".to_string(), 5, "Assertion failed".to_string());
        assert!(!fail.passed);
        assert_eq!(fail.failed_step, Some(5));
        assert!(fail.error.is_some());
    }
}
