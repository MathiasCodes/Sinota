//! Prefix of a block's visual rows (`spec/40-rendering-pipeline.md` §4.8).
//!
//! The prefix is decided once, when a row is built, and carried by the row.
//! Drawing and coordinate mapping read it from there.

use crate::core::config::VisualConfig;
use crate::core::format::number_prefix;
use std::sync::Arc;
use unicode_width::UnicodeWidthStr;

/// Text painted in front of the first visual row of a block and its width.
/// Further rows of the block are blank for that width.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockPrefix {
    text: Arc<str>,
    width: usize,
    /// A list number rather than a bullet.
    number: bool,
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
            number: false,
        }
    }

    /// The number of the item at the 1-based `position` in a numbered list of
    /// `count` items (`spec/194-numbered-lists.md` §4.1).
    pub fn numbered(position: usize, count: usize, collapsed: bool, config: &VisualConfig) -> Self {
        let text = number_prefix(position, count, collapsed, &config.collapsed_bullet);
        Self {
            width: UnicodeWidthStr::width(text.as_str()),
            text: Arc::from(text),
            number: true,
        }
    }

    /// Whether the prefix is a list number. Unlike a bullet it is also shown
    /// in front of a horizontal rule.
    pub fn is_number(&self) -> bool {
        self.number
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Terminal cells taken by the prefix.
    pub fn width(&self) -> usize {
        self.width
    }
}
