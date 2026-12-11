//! Keymap Integration Tests
//!
//! These tests verify that the keymap correctly maps key events to commands
//! across all editor modes (Edit, Select, Journal Stream).
//!
//! Test coverage:
//! - Edit mode: Navigation, editing, mode switches, special keys
//! - Select mode: Block selection, mode switches, operations
//! - Journal Stream mode: Navigation, jump commands, mode switches
//! - Multi-key sequences (gg, gj, etc.)
//! - Modifier combinations (Shift, Ctrl, Alt)

use crate::core::commands::{Command, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::view_mode::ViewMode;
use crate::ui::input::{NormalizedKey, NormalizedKeyCode, NormalizedModifiers};
use crate::ui::keymap_config::KeymapConfig;
use crate::ui::tui::{KeyAction, Keymap};

/// Create Edit mode for testing
fn edit_mode() -> EditorMode {
    EditorMode::Edit {
        cursor: Cursor::new(crate::core::document::BlockId::new(), 0),
        char_selection: None,
    }
}

/// Create Select mode for testing
fn select_mode() -> EditorMode {
    EditorMode::Select {
        selected_block: Some(crate::core::document::BlockId::new()),
        multi_block_selection: None,
        table_row_selection: None,
    }
}

/// Create SinglePage view mode for testing
fn single_page_view() -> ViewMode {
    ViewMode::SinglePage(crate::core::document::PageKey::from_name("Test Page"))
}

/// Create JournalStream view mode for testing
fn journal_stream_view() -> ViewMode {
    let today = chrono::Local::now().date_naive();
    ViewMode::JournalStream {
        anchor_date: today,
        loaded_range: crate::core::view_mode::DateRange::new(
            today - chrono::Duration::days(7),
            today,
        ),
    }
}

fn keymap_from_toml(toml_str: &str) -> Keymap {
    let config: KeymapConfig =
        toml::from_str(toml_str).expect("Failed to parse test keymap config");
    Keymap::from_config(&config)
}

mod declarative_standard_tests;
mod edit_mode_tests;
mod journal_and_clipboard_tests;
mod modifier_and_sequence_tests;
mod navigation_history_and_config_tests;
mod select_mode_tests;
