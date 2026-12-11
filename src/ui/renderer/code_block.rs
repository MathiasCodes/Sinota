// Public API for future features
#![allow(dead_code)]

// Code block detection helpers for renderer.
//
// Responsibilities:
// - Track whether the renderer is inside a fenced code block
// - Extract language identifiers from opening fences
// - Classify each block as header/content/footer for later styling

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodeBlockState {
    None,
    /// Currently inside a code block; optional language identifier.
    Open(Option<String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeBlockRole {
    Header,
    Content,
    Footer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeBlockDetection {
    pub role: Option<CodeBlockRole>,
    pub language: Option<String>,
    pub next_state: CodeBlockState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeSnippetLine {
    /// Byte range of the logical line (including trailing newline if present)
    pub byte_range: std::ops::Range<usize>,
    /// 1-based line number within the snippet
    pub line_no: usize,
    /// Total logical lines inside the snippet
    pub total_lines: usize,
    /// Optional language identifier (lowercased)
    pub language: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CodeSnippetAnalysis {
    /// Content lines that belong to snippets inside the block
    pub content_lines: Vec<CodeSnippetLine>,
    /// Byte ranges for fence lines (to hide them in rendering)
    pub fence_ranges: Vec<std::ops::Range<usize>>,
}

/// Extract language identifier from an opening fence.
///
/// Accepts strings that start with ``` and returns the trimmed text that
/// follows. Empty remainder yields `None`.
pub fn extract_language(text: &str) -> Option<String> {
    let remainder = text.trim().strip_prefix("```")?;
    let lang = remainder.trim();
    if lang.is_empty() {
        None
    } else {
        Some(lang.to_lowercase())
    }
}

/// Detect code block role and next state for a block's text.
pub fn detect_code_block_state(text: &str, state: CodeBlockState) -> CodeBlockDetection {
    let trimmed = text.trim();
    match state {
        CodeBlockState::None => {
            if trimmed.starts_with("```") {
                let lang = extract_language(trimmed);
                CodeBlockDetection {
                    role: Some(CodeBlockRole::Header),
                    language: lang.clone(),
                    next_state: CodeBlockState::Open(lang),
                }
            } else {
                CodeBlockDetection {
                    role: None,
                    language: None,
                    next_state: CodeBlockState::None,
                }
            }
        }
        CodeBlockState::Open(current_lang) => {
            if trimmed == "```" {
                CodeBlockDetection {
                    role: Some(CodeBlockRole::Footer),
                    language: current_lang.clone(),
                    next_state: CodeBlockState::None,
                }
            } else {
                CodeBlockDetection {
                    role: Some(CodeBlockRole::Content),
                    language: current_lang.clone(),
                    next_state: CodeBlockState::Open(current_lang),
                }
            }
        }
    }
}

/// Analyze a single block's text for embedded code snippets (fences + content lines).
///
/// Assumptions (per spec 3.4.2):
/// - Fences and content live inside one block; snippets do not span blocks.
/// - A line whose trimmed text starts with ``` opens/closes a snippet.
/// - Language identifier (optional) is on the opening fence line after the ticks.
pub fn analyze_code_snippets(text: &str) -> CodeSnippetAnalysis {
    use std::ops::Range;

    let mut analysis = CodeSnippetAnalysis::default();
    let mut in_snippet = false;
    let mut current_lang: Option<String> = None;
    let mut snippet_start_idx = 0usize;
    let mut snippet_line_count = 0usize;

    // Collect line start offsets to build byte ranges
    let mut offset = 0usize;
    for line in text.split_inclusive('\n') {
        let start = offset;
        let end = offset + line.len();
        offset = end;

        let trimmed = line.trim_start();
        let is_fence = trimmed.starts_with("```");

        if is_fence {
            analysis.fence_ranges.push(Range { start, end });
            if !in_snippet {
                // Opening fence
                current_lang = extract_language(trimmed);
                snippet_start_idx = analysis.content_lines.len();
                snippet_line_count = 0;
                in_snippet = true;
            } else {
                // Closing fence – finalize totals for the snippet we just collected
                for line_meta in analysis.content_lines.iter_mut().skip(snippet_start_idx) {
                    if line_meta.total_lines == 0 {
                        line_meta.total_lines = snippet_line_count.max(1);
                    }
                }
                in_snippet = false;
                current_lang = None;
            }
            continue;
        }

        if in_snippet {
            snippet_line_count += 1;
            analysis.content_lines.push(CodeSnippetLine {
                byte_range: Range { start, end },
                line_no: snippet_line_count,
                total_lines: 0, // filled when snippet closes
                language: current_lang.clone(),
            });
        }
    }

    // Unterminated snippet: still assign totals
    if in_snippet && snippet_line_count > 0 {
        for line_meta in analysis.content_lines.iter_mut().skip(snippet_start_idx) {
            if line_meta.total_lines == 0 {
                line_meta.total_lines = snippet_line_count;
            }
        }
    }

    analysis
}
