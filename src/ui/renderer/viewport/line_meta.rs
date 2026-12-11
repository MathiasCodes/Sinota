use crate::ui::renderer::table::{TableRowRole, analyze_table_segments};

use super::super::code_block::extract_language;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LineMeta {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) lang: Option<String>,
    pub(super) line_no: Option<usize>,
    pub(super) total: Option<usize>,
    pub(super) is_fence: bool,
    pub(super) table_row_role: Option<TableRowRole>,
}

pub(super) fn build_line_meta(text: &str) -> Vec<LineMeta> {
    let table_analysis = analyze_table_segments(text);
    let mut table_roles = std::collections::HashMap::new();
    for segment in table_analysis.segments {
        table_roles.insert(segment.header.byte_range.start, TableRowRole::Header);
        table_roles.insert(segment.delimiter.byte_range.start, TableRowRole::Delimiter);
        for row in segment.body_rows {
            table_roles.insert(row.byte_range.start, TableRowRole::Body);
        }
    }

    let mut meta = Vec::new();
    let mut in_snippet = false;
    let mut current_lang: Option<String> = None;
    let mut content_count = 0usize;
    let mut content_indices: Vec<usize> = Vec::new();

    let mut offset = 0usize;
    for line in text.split_inclusive('\n') {
        let start = offset;
        let end = offset + line.len();
        offset = end;

        let trimmed = line.trim_start();
        let is_fence = trimmed.starts_with("```");

        if is_fence {
            meta.push(LineMeta {
                start,
                end,
                lang: None,
                line_no: None,
                total: None,
                is_fence: true,
                table_row_role: table_roles.get(&start).copied(),
            });

            if !in_snippet {
                current_lang = extract_language(trimmed);
                content_count = 0;
                content_indices.clear();
                in_snippet = true;
            } else {
                for &idx in &content_indices {
                    meta[idx].total = Some(content_count);
                }
                in_snippet = false;
                current_lang = None;
                content_indices.clear();
            }
            continue;
        }

        if in_snippet {
            content_count += 1;
            let idx = meta.len();
            meta.push(LineMeta {
                start,
                end,
                lang: current_lang.clone(),
                line_no: Some(content_count),
                total: None,
                is_fence: false,
                table_row_role: table_roles.get(&start).copied(),
            });
            content_indices.push(idx);
        } else {
            meta.push(LineMeta {
                start,
                end,
                lang: None,
                line_no: None,
                total: None,
                is_fence: false,
                table_row_role: table_roles.get(&start).copied(),
            });
        }
    }

    if in_snippet && content_count > 0 {
        for &idx in &content_indices {
            meta[idx].total = Some(content_count);
        }
    }

    meta
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_line_meta_assigns_code_line_numbers_and_totals() {
        let rows = build_line_meta("```rust\nlet a = 1;\nlet b = 2;\n```\n");
        assert_eq!(rows.len(), 4);

        assert!(rows[0].is_fence);
        assert_eq!(rows[1].lang.as_deref(), Some("rust"));
        assert_eq!(rows[1].line_no, Some(1));
        assert_eq!(rows[1].total, Some(2));
        assert_eq!(rows[2].line_no, Some(2));
        assert_eq!(rows[2].total, Some(2));
        assert!(rows[3].is_fence);
    }

    #[test]
    fn build_line_meta_marks_table_row_roles() {
        let rows = build_line_meta("| h |\n|---|\n| b |\n");
        assert_eq!(rows[0].table_row_role, Some(TableRowRole::Header));
        assert_eq!(rows[1].table_row_role, Some(TableRowRole::Delimiter));
        assert_eq!(rows[2].table_row_role, Some(TableRowRole::Body));
    }
}
