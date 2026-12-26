//! Line-ending style of a page file (spec/95-persistence.md §9.1.1).
//!
//! Block text always uses `\n`. The style is page state and is applied only
//! when the bytes of a page file are produced.

use std::borrow::Cow;

/// Line-ending style used when writing a page file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LineEnding {
    /// `\n`
    Lf,
    /// `\r\n`
    Crlf,
}

impl LineEnding {
    /// Platform-native style: CRLF on Windows, LF on all other platforms.
    pub const fn platform_native() -> Self {
        if cfg!(windows) {
            LineEnding::Crlf
        } else {
            LineEnding::Lf
        }
    }

    /// Detect the uniform line-ending style of file content.
    ///
    /// A line ending is `\r\n` or a `\n` not preceded by `\r`; a lone `\r` is
    /// not a line ending. Returns `None` when the content mixes both styles or
    /// contains no line ending.
    pub fn detect_uniform(content: &str) -> Option<Self> {
        let bytes = content.as_bytes();
        let mut crlf = false;
        let mut lf = false;
        for (index, byte) in bytes.iter().enumerate() {
            if *byte != b'\n' {
                continue;
            }
            if index > 0 && bytes[index - 1] == b'\r' {
                crlf = true;
            } else {
                lf = true;
            }
            if crlf && lf {
                return None;
            }
        }
        match (crlf, lf) {
            (true, false) => Some(LineEnding::Crlf),
            (false, true) => Some(LineEnding::Lf),
            _ => None,
        }
    }

    /// Style to save a loaded file with: the detected uniform style, or the
    /// platform-native style for mixed and line-ending-free content.
    pub fn detect_for_save(content: &str) -> Self {
        Self::detect_uniform(content).unwrap_or_else(Self::platform_native)
    }

    /// Convert LF-only text (as produced by the serializer) to this style.
    pub fn apply<'a>(self, text: &'a str) -> Cow<'a, str> {
        match self {
            LineEnding::Lf => Cow::Borrowed(text),
            LineEnding::Crlf => Cow::Owned(text.replace('\n', "\r\n")),
        }
    }
}

impl Default for LineEnding {
    fn default() -> Self {
        Self::platform_native()
    }
}

#[cfg(test)]
mod tests;
