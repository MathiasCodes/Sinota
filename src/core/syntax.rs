// Syntax highlighting utilities built on top of syntect.
//
// This module loads the built-in syntax and theme sets once and exposes a
// simple API for highlighting individual lines. Rendering code can map the
// returned styles into terminal colors as needed.

use syntect::{
    easy::HighlightLines,
    highlighting::{Style, ThemeSet},
    parsing::{SyntaxReference, SyntaxSet},
};

/// Wrapper around syntect highlight facilities.
#[derive(Debug)]
pub struct SyntaxHighlighter {
    syntax_set: SyntaxSet,
    theme_set: ThemeSet,
    default_theme: String,
}

impl Default for SyntaxHighlighter {
    fn default() -> Self {
        Self::new("Solarized (dark)")
    }
}

impl SyntaxHighlighter {
    /// Create a highlighter with the given default theme name.
    ///
    /// Theme name must exist in the built-in theme set; otherwise, the first
    /// available theme is used as a fallback.
    pub fn new(default_theme: impl Into<String>) -> Self {
        let syntax_set = SyntaxSet::load_defaults_newlines();
        let theme_set = ThemeSet::load_defaults();
        Self {
            syntax_set,
            theme_set,
            default_theme: default_theme.into(),
        }
    }

    /// Return whether a language token is supported by the syntax set.
    pub fn supports(&self, language: &str) -> bool {
        self.syntax_set.find_syntax_by_token(language).is_some()
    }

    /// Name of the default theme used by this highlighter.
    pub fn theme(&self) -> &str {
        &self.default_theme
    }

    /// Highlight a single line of code.
    ///
    /// - `language`: Optional language token (e.g., "rust", "python"). When
    ///   absent or unknown, plain-text highlighting is used.
    /// - `line`: The line of source text to highlight (without trailing
    ///   newline).
    ///
    /// Returns a vector of `(Style, String)` segments covering the entire line.
    pub fn highlight_line(&self, language: Option<&str>, line: &str) -> Vec<(Style, String)> {
        let syntax = self.syntax_for(language);
        let theme = self.theme_for_default();

        let mut highlighter = HighlightLines::new(syntax, theme);
        let ranges = highlighter
            .highlight_line(line, &self.syntax_set)
            .unwrap_or_default();

        ranges
            .into_iter()
            .map(|(style, text)| (style, text.to_string()))
            .collect()
    }

    fn syntax_for(&self, language: Option<&str>) -> &SyntaxReference {
        language
            .and_then(|lang| self.syntax_set.find_syntax_by_token(lang))
            .unwrap_or_else(|| self.syntax_set.find_syntax_plain_text())
    }

    fn theme_for_default(&self) -> &syntect::highlighting::Theme {
        self.theme_set
            .themes
            .get(&self.default_theme)
            .or_else(|| self.theme_set.themes.get("Solarized (dark)"))
            .or_else(|| self.theme_set.themes.values().next())
            .expect("Theme set must contain at least one theme")
    }
}
