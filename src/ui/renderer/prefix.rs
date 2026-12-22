//! Prefix of a block's visual rows (`spec/40-rendering-pipeline.md` §4.8).
//!
//! The prefix is decided once, when a row is built, and carried by the row.
//! Drawing and coordinate mapping read it from there.

use crate::core::config::VisualConfig;
use std::sync::Arc;
use unicode_width::UnicodeWidthStr;

/// Text painted in front of the first visual row of a block and its width.
/// Further rows of the block are blank for that width.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockPrefix {
    text: Arc<str>,
    width: usize,
}

impl BlockPrefix {
    /// The bullet of a block with the given collapse state.
    pub fn for_block(collapsed: bool, config: &VisualConfig) -> Self {
        let text = if collapsed {
            config.collapsed_bullet.as_str()
        } else {
            config.standard_bullet.as_str()
        };
        Self {
            text: Arc::from(text),
            width: UnicodeWidthStr::width(text),
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Terminal cells taken by the prefix.
    pub fn width(&self) -> usize {
        self.width
    }
}
