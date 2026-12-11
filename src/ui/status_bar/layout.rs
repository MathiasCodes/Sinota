use ratatui::{
    style::{Color, Style},
    text::{Line, Span},
};

use super::text_utils::{compact_status_bar_key_label, terminal_safe_width};
use super::{GitStatusDisplay, PendingKeyInfo, StatusBar, StatusBarData};

const METADATA_SEPARATOR: &str = " · ";
const SEGMENT_SEPARATOR: &str = " | ";
const TITLE_METADATA_GAP: &str = "   ";

pub(super) fn build_line1<'a>(data: &'a StatusBarData, width: usize) -> Line<'a> {
    let mut spans = Vec::new();
    let mut used = 0;

    if let Some(ref pending) = data.pending_key {
        let prefix = pending_prefix_span(pending);
        used = terminal_safe_width(prefix.content.as_ref());
        spans.push(prefix);
    } else {
        for hint in &data.hints {
            let key = compact_status_bar_key_label(&hint.key);
            let separator_width =
                usize::from(!spans.is_empty()) * terminal_safe_width(SEGMENT_SEPARATOR);
            let hint_width = terminal_safe_width(&hint.label) + 2 + terminal_safe_width(&key);
            if used + separator_width + hint_width > width {
                break;
            }

            if !spans.is_empty() {
                spans.push(separator_span());
                used += terminal_safe_width(SEGMENT_SEPARATOR);
            }
            spans.push(Span::raw(format!("{}: {key}", hint.label)));
            used += hint_width;
        }
    }

    if used < width {
        spans.push(Span::raw(" ".repeat(width - used)));
    }

    Line::from(spans)
}

pub(super) fn build_line2<'a>(data: &'a StatusBarData, width: usize) -> Line<'a> {
    let git = data.git_status.as_ref().map(git_status_span);
    let metadata = metadata_spans(data);
    let metadata_count = metadata.len();

    let mut include_version = true;
    let mut included_metadata = metadata_count;

    while !line2_fits(
        &data.page_name,
        &metadata,
        included_metadata,
        include_version,
        &data.app_version,
        git.as_ref(),
        width,
    ) {
        if include_version {
            include_version = false;
        } else if included_metadata > 0 {
            included_metadata -= 1;
        } else {
            break;
        }
    }

    let title_is_present = !data.page_name.is_empty();
    let information = information_spans(
        title_is_present,
        &metadata,
        included_metadata,
        include_version,
        &data.app_version,
        git.clone(),
    );
    let information_width = spans_width(&information);
    let available_for_title = width.saturating_sub(information_width);
    let title = StatusBar::truncate_with_ellipsis(&data.page_name, available_for_title);
    let information = if title_is_present && title.is_empty() {
        information_spans(
            false,
            &metadata,
            included_metadata,
            include_version,
            &data.app_version,
            git,
        )
    } else {
        information
    };
    let information_width = spans_width(&information);
    let title_width = terminal_safe_width(&title);
    let padding = width.saturating_sub(title_width + information_width);

    let mut spans = vec![Span::raw(title)];
    if padding > 0 {
        spans.push(Span::raw(" ".repeat(padding)));
    }
    spans.extend(information);

    Line::from(spans)
}

fn metadata_spans<'a>(data: &'a StatusBarData) -> Vec<Span<'a>> {
    [
        data.char_count.as_ref(),
        data.backlink_count.as_ref(),
        data.last_modified.as_ref(),
    ]
    .into_iter()
    .flatten()
    .map(|value| Span::raw(value.clone()))
    .collect()
}

fn line2_fits(
    title: &str,
    metadata: &[Span<'_>],
    metadata_count: usize,
    include_version: bool,
    app_version: &str,
    git: Option<&Span<'_>>,
    width: usize,
) -> bool {
    terminal_safe_width(title)
        + spans_width(&information_spans(
            !title.is_empty(),
            metadata,
            metadata_count,
            include_version,
            app_version,
            git.cloned(),
        ))
        <= width
}

fn information_spans<'a>(
    has_preceding_title: bool,
    metadata: &[Span<'a>],
    metadata_count: usize,
    include_version: bool,
    app_version: &'a str,
    git: Option<Span<'a>>,
) -> Vec<Span<'a>> {
    let mut spans = Vec::new();
    let mut has_preceding_segment = has_preceding_title;

    if metadata_count > 0 {
        if has_preceding_segment {
            spans.push(Span::raw(TITLE_METADATA_GAP));
        }
        for (index, metadata_span) in metadata.iter().take(metadata_count).enumerate() {
            if index > 0 {
                spans.push(metadata_separator_span());
            }
            spans.push(metadata_span.clone());
        }
        has_preceding_segment = true;
    }

    if let Some(git_span) = git {
        if has_preceding_segment {
            spans.push(separator_span());
        }
        spans.push(git_span);
        has_preceding_segment = true;
    }

    if include_version {
        if has_preceding_segment {
            spans.push(separator_span());
        }
        spans.push(Span::raw(app_version));
    }

    spans
}

fn spans_width(spans: &[Span<'_>]) -> usize {
    spans
        .iter()
        .map(|span| terminal_safe_width(span.content.as_ref()))
        .sum()
}

fn metadata_separator_span<'a>() -> Span<'a> {
    Span::styled(METADATA_SEPARATOR, Style::default().fg(Color::DarkGray))
}

fn separator_span<'a>() -> Span<'a> {
    Span::styled(SEGMENT_SEPARATOR, Style::default().fg(Color::DarkGray))
}

fn git_status_span<'a>(git: &'a GitStatusDisplay) -> Span<'a> {
    const MIN_GIT_WIDTH: usize = 15;
    let git_text = git.text.trim_end();
    let git_width = terminal_safe_width(git_text);
    let git_text = format!(
        "{git_text}{}",
        " ".repeat(MIN_GIT_WIDTH.saturating_sub(git_width))
    );
    let style = git
        .color
        .map(|color| Style::default().fg(color))
        .unwrap_or_default();
    Span::styled(git_text, style)
}

fn pending_prefix_span<'a>(pending: &'a PendingKeyInfo) -> Span<'a> {
    Span::styled(
        format!("{} → ", compact_status_bar_key_label(&pending.key)),
        Style::default().fg(Color::Yellow),
    )
}
