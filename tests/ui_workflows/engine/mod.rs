// Terminal Replay Framework - Replay Engine
//
// This module implements the core replay engine that executes workflow tests.
//
// See tests/ui_workflows/DESIGN.md for complete design documentation.

use super::types::{Assertion, Event, SetupAction, TestResult, TestStep, WorkflowTest};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Widget;
use sinota::core::clipboard::{
    ClipboardBackend, ClipboardError, ClipboardImageData, set_test_backend,
};
use sinota::core::commands::test_helpers::rebuild_link_index;
use sinota::core::commands::{Command, CommandExecutor, EditorMode};
use sinota::core::config::VisualConfig;
use sinota::core::cursor::Cursor;
use sinota::core::document::{BlockId, Document, PageKey};
use sinota::core::format::FormatCache;
use sinota::core::index::LinkIndex;
use sinota::core::view_mode::ViewMode;
use sinota::render::viewport::Viewport;
use sinota::ui::input::{NormalizedKey, NormalizedKeyCode, NormalizedModifiers};
use sinota::ui::renderer::{PageViewportWidget, SyntaxHighlightCache, ViewportRenderer};
use sinota::ui::tui::{KeyAction, Keymap};
use std::cell::RefCell;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

/// Mock clipboard backend for workflow tests
#[derive(Default)]
struct TestClipboard {
    text: Rc<RefCell<Option<String>>>,
}

impl ClipboardBackend for TestClipboard {
    fn get_text(&mut self) -> Result<String, ClipboardError> {
        Ok(self.text.borrow().clone().unwrap_or_default())
    }

    fn set_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        *self.text.borrow_mut() = Some(text.to_string());
        Ok(())
    }

    fn get_html(&mut self) -> Result<Option<String>, ClipboardError> {
        Ok(None)
    }

    fn get_image(&mut self) -> Result<Option<ClipboardImageData>, ClipboardError> {
        Ok(None)
    }
}

/// Replay engine for executing workflow tests
pub struct ReplayEngine {
    /// Command executor with document
    executor: CommandExecutor,
    /// Keymap for translating keys to commands
    keymap: Keymap,
    /// Terminal size (width, height)
    terminal_size: (u16, u16),
}

impl ReplayEngine {
    /// Create a new replay engine with default terminal size
    pub fn new() -> Self {
        // Set up test clipboard backend for isolated testing
        let clipboard_state = Rc::new(RefCell::new(None));
        set_test_backend(Box::new(TestClipboard {
            text: clipboard_state,
        }));

        let mut document = Document::new();
        // Create default page and a block
        document.get_or_create_page("default".to_string());
        let page_key = PageKey::from_name("default");
        let block_id = document.create_block();
        document.add_root_block_to_page(&page_key, block_id);

        let cursor = Cursor::new(block_id, 0);
        let executor = CommandExecutor::with_document_and_cursor(
            document,
            cursor,
            Rc::new(RefCell::new(LinkIndex::new())),
            1000,
        );

        Self {
            executor,
            keymap: Keymap::arrow_first(),
            terminal_size: (80, 24),
        }
    }

    /// Create a replay engine with custom terminal size
    pub fn with_terminal_size(width: u16, height: u16) -> Self {
        let mut engine = Self::new();
        engine.terminal_size = (width, height);
        engine
    }
}

impl Default for ReplayEngine {
    fn default() -> Self {
        Self::new()
    }
}

mod assertion_checks;
mod parsing_and_failures;
mod rendering_and_run;
mod setup_and_events;
use parsing_and_failures::{
    create_failure_result, extract_yaml_context, parse_key_code, parse_modifiers,
};

#[cfg(test)]
mod tests;
