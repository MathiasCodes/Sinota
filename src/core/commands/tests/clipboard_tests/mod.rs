// Clipboard command tests

use super::super::test_helpers::*;
use super::super::*;
use crate::core::clipboard::{
    ClipboardBackend, ClipboardError, ClipboardImageData, clear_test_backend, set_test_backend,
};
use crate::core::commands::types::{CharSelection, MultiBlockSelection, TableRowSelection};
use crate::core::cursor::Cursor;
use crate::core::index::LinkIndex;
use crate::core::text::TextBuffer;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
struct ClipboardState {
    text: Option<String>,
    html: Option<String>,
    image: Option<ClipboardImageData>,
    fail_get: bool,
    fail_set: bool,
}

struct TestClipboard {
    state: Rc<RefCell<ClipboardState>>,
}

impl ClipboardBackend for TestClipboard {
    fn get_text(&mut self) -> Result<String, ClipboardError> {
        let state = self.state.borrow();
        if state.fail_get {
            return Err(ClipboardError::new("read failed"));
        }
        Ok(state.text.clone().unwrap_or_default())
    }

    fn set_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        let mut state = self.state.borrow_mut();
        if state.fail_set {
            return Err(ClipboardError::new("write failed"));
        }
        state.text = Some(text.to_string());
        Ok(())
    }

    fn get_html(&mut self) -> Result<Option<String>, ClipboardError> {
        let state = self.state.borrow();
        Ok(state.html.clone())
    }

    fn get_image(&mut self) -> Result<Option<ClipboardImageData>, ClipboardError> {
        let state = self.state.borrow();
        Ok(state.image.clone())
    }
}

mod block_selection_tests;
mod character_selection_tests;
mod code_block_copy_tests;
mod edit_block_paste_tests;
mod frontmatter_paste_tests;
mod line_ending_paste_tests;
mod mounted_image_paste_tests;
mod paste_character_selection_tests;
mod terminal_paste_fallback_tests;
