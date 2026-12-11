//! Block-local adapter from fenced Mermaid snippets to terminal-safe text.

use std::collections::{HashMap, VecDeque};
use std::ops::Range;

const MERMAID_CACHE_CAPACITY: usize = 64;

/// Bounded runtime-only cache keyed by the exact snippet source and content width.
#[derive(Debug, Default)]
pub struct MermaidRenderCache {
    entries: HashMap<(String, usize), MermaidBlock>,
    order: VecDeque<(String, usize)>,
    render_count: usize,
}

impl MermaidRenderCache {
    pub fn render(&mut self, source: &str, width: usize) -> MermaidBlock {
        let key = (source.to_owned(), width.max(1));
        if let Some(result) = self.entries.get(&key) {
            return result.clone();
        }
        self.render_count += 1;
        let result = render_mermaid_block(source, width.max(1));
        if self.entries.len() == MERMAID_CACHE_CAPACITY
            && let Some(oldest) = self.order.pop_front()
        {
            self.entries.remove(&oldest);
        }
        self.order.push_back(key.clone());
        self.entries.insert(key, result.clone());
        result
    }

    #[cfg(test)]
    pub(crate) fn render_count(&self) -> usize {
        self.render_count
    }
}

/// A successfully rendered Mermaid snippet, or the original fenced source on failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MermaidSnippetError {
    pub source_range: Range<usize>,
    pub message: String,
}

/// Rendered block text and non-fatal errors for Mermaid snippets that were rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MermaidBlock {
    pub text: String,
    pub errors: Vec<MermaidSnippetError>,
    /// Byte ranges in `text` occupied by generated diagram output.
    pub diagram_ranges: Vec<Range<usize>>,
}

/// Render closed, block-local Mermaid fences at the supplied content width.
///
/// Fence bodies are passed to `mermaid-text` unchanged. Failed snippets remain
/// verbatim in the returned text; other snippets are rendered independently.
pub fn render_mermaid_block(text: &str, content_width: usize) -> MermaidBlock {
    let lines = fenced_lines(text);
    let mut output = String::with_capacity(text.len());
    let mut errors = Vec::new();
    let mut diagram_ranges = Vec::new();
    let mut copied_until = 0;
    let mut index = 0;

    while index < lines.len() {
        let opening = lines[index];
        if !is_fence(line_text(text, opening)) {
            index += 1;
            continue;
        }

        let language = fence_language(line_text(text, opening));
        let mut closing = index + 1;
        while closing < lines.len() && !is_fence(line_text(text, lines[closing])) {
            closing += 1;
        }
        if closing == lines.len() {
            break;
        }
        if !language.is_some_and(|language| language.eq_ignore_ascii_case("mermaid")) {
            index = closing + 1;
            continue;
        }

        let start = opening.start;
        let end = lines[closing].end;
        output.push_str(&text[copied_until..start]);
        let body_start = opening.end;
        let body_end = lines[closing].start;
        match mermaid_text::render_with_width(&text[body_start..body_end], Some(content_width)) {
            Ok(rendered) => {
                let rendered = terminal_safe(&rendered);
                let output_start = output.len();
                output.push_str(&rendered);
                diagram_ranges.push(output_start..output.len());
                if text[lines[closing].start..lines[closing].end].ends_with('\n')
                    && !rendered.ends_with('\n')
                {
                    output.push('\n');
                }
            }
            Err(error) => {
                output.push_str(&text[start..end]);
                errors.push(MermaidSnippetError {
                    source_range: start..end,
                    message: error.to_string(),
                });
            }
        }
        copied_until = end;
        index = closing + 1;
    }

    output.push_str(&text[copied_until..]);
    MermaidBlock {
        text: output,
        errors,
        diagram_ranges,
    }
}

#[derive(Clone, Copy)]
struct LineRange {
    start: usize,
    end: usize,
}

fn fenced_lines(text: &str) -> Vec<LineRange> {
    let mut offset = 0;
    text.split_inclusive('\n')
        .map(|line| {
            let range = LineRange {
                start: offset,
                end: offset + line.len(),
            };
            offset = range.end;
            range
        })
        .collect()
}

fn line_text(text: &str, range: LineRange) -> &str {
    text[range.start..range.end].trim_end_matches(['\r', '\n'])
}

fn is_fence(line: &str) -> bool {
    line.trim_start().starts_with("```")
}

fn fence_language(line: &str) -> Option<&str> {
    let language = line.trim().strip_prefix("```")?.trim();
    (!language.is_empty()).then_some(language)
}

fn terminal_safe(rendered: &str) -> String {
    rendered
        .chars()
        .map(|character| {
            if character.is_control() && character != '\n' {
                '\u{fffd}'
            } else {
                character
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_cache_reuses_source_and_width_and_recomputes_on_change() {
        let mut cache = MermaidRenderCache::default();
        let source = "```mermaid\ngraph LR; A-->B\n```";
        let expected = cache.render(source, 40);
        assert_eq!(cache.render(source, 40), expected);
        assert_eq!(cache.render_count(), 1);
        cache.render(source, 41);
        assert_eq!(cache.render_count(), 2);
        cache.render("```mermaid\ngraph LR; A-->C\n```", 40);
        assert_eq!(cache.render_count(), 3);
    }

    #[test]
    fn renders_flow_sequence_and_class_through_same_adapter() {
        for source in [
            "graph LR\nA[Start] --> B[End]\n",
            "sequenceDiagram\nAlice->>Bob: Hello\n",
            "classDiagram\nclass Animal\n",
        ] {
            let block = format!("```mermaid\n{source}```");
            let rendered = render_mermaid_block(&block, 80);
            assert!(rendered.errors.is_empty(), "{source}");
            assert!(!rendered.text.contains("```"));
            assert!(!rendered.text.trim().is_empty());
        }
    }

    #[test]
    fn language_is_case_insensitive_and_preserves_indented_body() {
        let source = "```MeRmAiD\n  graph LR\n  A[Indented]\n```";
        let rendered = render_mermaid_block(source, 80);
        assert!(rendered.errors.is_empty());
        assert!(rendered.text.contains("Indented"));
    }

    #[test]
    fn renders_multiple_snippets_and_preserves_surrounding_text() {
        let source = "before\n```mermaid\ngraph LR; A-->B\n```\nmiddle\n```MERMAID\ngraph TD; C-->D\n```\nafter";
        let rendered = render_mermaid_block(source, 80);
        assert!(rendered.errors.is_empty());
        assert!(rendered.text.starts_with("before\n"));
        assert!(rendered.text.contains("middle\n"));
        assert!(rendered.text.ends_with("after"));
        assert!(!rendered.text.contains("```"));
    }

    #[test]
    fn keeps_following_prose_on_a_separate_line_and_preserves_eof_boundary() {
        let source = "```mermaid\nsequenceDiagram\nAlice->>Bob: Hello\n```\nprose after";
        let rendered = render_mermaid_block(source, 80);
        assert!(rendered.errors.is_empty());
        assert!(rendered.text.contains("Hello"));
        let prose_start = rendered.text.find("prose after").unwrap();
        assert_eq!(rendered.text[..prose_start].chars().last(), Some('\n'));

        let eof = "```mermaid\nsequenceDiagram\nAlice->>Bob: Hello\n```";
        let rendered_eof = render_mermaid_block(eof, 80);
        assert!(rendered_eof.errors.is_empty());
        assert!(!rendered_eof.text.ends_with('\n'));
    }

    #[test]
    fn preserves_line_boundaries_between_adjacent_rendered_snippets() {
        let first = "```mermaid\nsequenceDiagram\nA->>B: First\n```";
        let second = "```mermaid\nsequenceDiagram\nA->>B: Second\n```";
        let first_rendered = render_mermaid_block(first, 80);
        let second_rendered = render_mermaid_block(second, 80);
        let adjacent = render_mermaid_block(&format!("{first}\n{second}"), 80);
        assert!(adjacent.errors.is_empty());
        assert_eq!(
            adjacent.text,
            format!("{}\n{}", first_rendered.text, second_rendered.text)
        );
    }

    #[test]
    fn language_identifier_must_match_without_extra_tokens() {
        let source = "```mermaid extra\ngraph LR; A-->B\n```";
        assert_eq!(render_mermaid_block(source, 80).text, source);
    }

    #[test]
    fn treats_language_less_fence_as_opening_and_mermaid_line_as_its_closer() {
        let source = "```\nordinary source\n```mermaid\nmore source\n```";
        let rendered = render_mermaid_block(source, 80);
        assert_eq!(rendered.text, source);
        assert!(rendered.errors.is_empty());
    }

    #[test]
    fn keeps_adjacent_other_language_snippet_while_rendering_mermaid() {
        let other = "```rust\nfn main() {}\n```";
        let mermaid = "```mermaid\ngraph LR; A-->B\n```";
        let rendered = render_mermaid_block(&format!("{other}\n{mermaid}"), 80);
        assert!(rendered.errors.is_empty());
        assert!(rendered.text.starts_with(&format!("{other}\n")));
        assert!(!rendered.text[other.len()..].contains("```"));
    }

    #[test]
    fn errors_preserve_source_and_unclosed_or_other_fences_are_unchanged() {
        let rejected = "```mermaid\nnot a diagram\n```";
        let rendered = render_mermaid_block(rejected, 80);
        assert_eq!(rendered.text, rejected);
        assert_eq!(rendered.errors.len(), 1);

        let ordinary = "```rust\nfn main() {}\n```\n```mermaid\ngraph LR";
        assert_eq!(render_mermaid_block(ordinary, 80).text, ordinary);
    }

    #[test]
    fn replaces_control_characters_without_removing_line_separators() {
        let safe = terminal_safe("first\n\u{1b}[31msecond\u{7f}");
        assert_eq!(safe, "first\n�[31msecond�");
        assert_eq!(safe.lines().count(), 2);

        let rendered =
            mermaid_text::render_with_width("graph LR; A[bad\u{1b}label] --> B", Some(80));
        if let Ok(rendered) = rendered {
            let safe = terminal_safe(&rendered);
            assert!(
                safe.chars()
                    .all(|character| !character.is_control() || character == '\n')
            );
        }
    }
}
