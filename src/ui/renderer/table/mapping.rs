use crate::core::config::TableConfig;
use crate::core::format::{DisplayImage, DisplayMapping, DisplaySpan};

use super::paint::build_rendered_table_rows;
use super::parsing::analyze_table_segments;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LineWithEnding {
    start: usize,
    end_no_newline: usize,
    end: usize,
}

pub(super) fn apply_table_layout_to_mapping(
    raw_text: &str,
    mapping: &DisplayMapping,
    table_config: &TableConfig,
    available_width: usize,
) -> DisplayMapping {
    if !table_config.enabled {
        return mapping.clone();
    }
    if available_width == 0 {
        return mapping.clone();
    }

    let analysis = analyze_table_segments(raw_text);
    if analysis.segments.is_empty() {
        return mapping.clone();
    }

    let rows = build_rendered_table_rows(mapping, &analysis, table_config, available_width);
    if rows.is_empty() {
        return mapping.clone();
    }

    let mut display_text = String::new();
    let mut display_to_raw = Vec::new();

    let lines = collect_lines_with_endings(raw_text);
    for line in &lines {
        if let Some(rendered_lines) = rows.get(&line.start) {
            for (idx, rendered) in rendered_lines.iter().enumerate() {
                if idx > 0 {
                    display_text.push('\n');
                    display_to_raw.push(line.end_no_newline);
                }
                display_text.push_str(&rendered.text);
                display_to_raw.extend_from_slice(&rendered.display_to_raw);
            }
        } else {
            append_raw_range_from_mapping(
                &mut display_text,
                &mut display_to_raw,
                mapping,
                line.start,
                line.end_no_newline,
            );
        }

        append_line_ending(
            &mut display_text,
            &mut display_to_raw,
            raw_text,
            line.end_no_newline,
            line.end,
        );
    }

    display_to_raw.push(raw_text.len());
    let raw_to_display = build_raw_to_display(raw_text.len(), &display_to_raw);
    let display_spans = remap_display_spans(&mapping.display_spans, mapping, &display_to_raw);
    let display_images = remap_display_images(&mapping.display_images, mapping, &display_to_raw);

    DisplayMapping {
        display_text,
        display_to_raw,
        raw_to_display,
        display_spans,
        display_images,
    }
}

fn append_raw_range_from_mapping(
    out_text: &mut String,
    out_map: &mut Vec<usize>,
    mapping: &DisplayMapping,
    raw_start: usize,
    raw_end: usize,
) {
    if raw_end <= raw_start {
        return;
    }
    let display_start = *mapping
        .raw_to_display
        .get(raw_start)
        .unwrap_or(&mapping.display_text.len());
    let display_end = *mapping
        .raw_to_display
        .get(raw_end)
        .unwrap_or(&mapping.display_text.len());
    let display_start = display_start.min(mapping.display_text.len());
    let display_end = display_end.min(mapping.display_text.len());
    if display_end < display_start {
        return;
    }
    out_text.push_str(&mapping.display_text[display_start..display_end]);
    out_map.extend_from_slice(&mapping.display_to_raw[display_start..display_end]);
}

fn append_line_ending(
    out_text: &mut String,
    out_map: &mut Vec<usize>,
    raw_text: &str,
    start: usize,
    end: usize,
) {
    if end <= start {
        return;
    }
    for raw_idx in start..end {
        let ch = raw_text[raw_idx..]
            .chars()
            .next()
            .expect("valid utf8 line ending");
        out_text.push(ch);
        for _ in 0..ch.len_utf8() {
            out_map.push(raw_idx);
        }
    }
}

fn build_raw_to_display(raw_len: usize, display_to_raw: &[usize]) -> Vec<usize> {
    let display_len = display_to_raw.len().saturating_sub(1);
    let mut min_exact = vec![display_len; raw_len + 1];
    for (display_idx, raw_idx) in display_to_raw.iter().copied().enumerate() {
        if raw_idx <= raw_len && display_idx < min_exact[raw_idx] {
            min_exact[raw_idx] = display_idx;
        }
    }

    let mut raw_to_display = vec![display_len; raw_len + 1];
    let mut best = display_len;
    for raw_idx in (0..=raw_len).rev() {
        if min_exact[raw_idx] < best {
            best = min_exact[raw_idx];
        }
        raw_to_display[raw_idx] = best;
    }

    raw_to_display
}

fn remap_display_spans(
    spans: &[DisplaySpan],
    old_mapping: &DisplayMapping,
    new_display_to_raw: &[usize],
) -> Vec<DisplaySpan> {
    let mut out = Vec::new();
    let old_display_len = old_mapping.display_to_raw.len().saturating_sub(1);
    let old_raw_len = old_mapping.raw_to_display.len().saturating_sub(1);
    let new_display_len = new_display_to_raw.len().saturating_sub(1);

    for span in spans {
        let old_start = span.start.min(old_display_len);
        let old_end = span.end.min(old_display_len);
        let raw_start = *old_mapping.display_to_raw.get(old_start).unwrap_or(&0);
        let raw_end_exclusive = if old_end < old_display_len {
            *old_mapping
                .display_to_raw
                .get(old_end)
                .unwrap_or(&raw_start)
        } else {
            old_raw_len
        };
        if raw_end_exclusive <= raw_start {
            continue;
        }

        let mut run_start: Option<usize> = None;
        for (display_idx, raw_idx) in new_display_to_raw
            .iter()
            .copied()
            .take(new_display_len)
            .enumerate()
        {
            let in_span = raw_idx >= raw_start && raw_idx < raw_end_exclusive;
            match (run_start, in_span) {
                (None, true) => run_start = Some(display_idx),
                (Some(start), false) => {
                    if start < display_idx {
                        out.push(DisplaySpan::new(start, display_idx, span.style));
                    }
                    run_start = None;
                }
                _ => {}
            }
        }
        if let Some(start) = run_start
            && start < new_display_len
        {
            out.push(DisplaySpan::new(start, new_display_len, span.style));
        }
    }
    out
}

fn remap_display_images(
    images: &[DisplayImage],
    old_mapping: &DisplayMapping,
    new_display_to_raw: &[usize],
) -> Vec<DisplayImage> {
    let mut out = Vec::new();
    let old_display_len = old_mapping.display_to_raw.len().saturating_sub(1);
    let old_raw_len = old_mapping.raw_to_display.len().saturating_sub(1);
    let new_display_len = new_display_to_raw.len().saturating_sub(1);

    for image in images {
        let old_start = image.start.min(old_display_len);
        let old_end = image.end.min(old_display_len);
        let raw_start = *old_mapping.display_to_raw.get(old_start).unwrap_or(&0);
        let raw_end_exclusive = if old_end < old_display_len {
            *old_mapping
                .display_to_raw
                .get(old_end)
                .unwrap_or(&raw_start)
        } else {
            old_raw_len
        };
        if raw_end_exclusive <= raw_start {
            continue;
        }

        let mut new_start = None;
        let mut new_end = None;
        for (display_idx, raw_idx) in new_display_to_raw
            .iter()
            .copied()
            .take(new_display_len)
            .enumerate()
        {
            if raw_idx >= raw_start && raw_idx < raw_end_exclusive {
                if new_start.is_none() {
                    new_start = Some(display_idx);
                }
                new_end = Some(display_idx + 1);
            }
        }

        if let (Some(start), Some(end)) = (new_start, new_end)
            && start < end
        {
            out.push(DisplayImage::new(start, end, image.target.clone()));
        }
    }

    out
}

fn collect_lines_with_endings(text: &str) -> Vec<LineWithEnding> {
    let mut lines = Vec::new();
    let mut offset = 0usize;
    for line in text.split_inclusive('\n') {
        let start = offset;
        let end = offset + line.len();
        offset = end;
        let mut end_no_newline = end;
        if end_no_newline > start && text.as_bytes()[end_no_newline - 1] == b'\n' {
            end_no_newline -= 1;
        }
        if end_no_newline > start && text.as_bytes()[end_no_newline - 1] == b'\r' {
            end_no_newline -= 1;
        }
        lines.push(LineWithEnding {
            start,
            end_no_newline,
            end,
        });
    }

    lines
}
