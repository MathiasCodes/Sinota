use crate::ui::text_width::terminal_safe_text_width;

pub(super) fn terminal_safe_text(text: &str) -> String {
    text.chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect()
}

pub(super) fn terminal_safe_width(text: &str) -> usize {
    terminal_safe_text_width(text)
}

pub(super) fn pad_left_to_min_width(text: &str, min_width: usize) -> String {
    let width = terminal_safe_width(text);
    if width >= min_width {
        text.to_string()
    } else {
        format!("{}{}", " ".repeat(min_width - width), text)
    }
}

pub(super) fn compact_status_bar_key_label(text: &str) -> String {
    text.split(' ')
        .map(|chunk| {
            chunk
                .split('+')
                .map(|part| match part {
                    "Ctrl" | "Strg" => "C",
                    "Alt" => "A",
                    "Shift" | "Umschalt" => "S",
                    other => other,
                })
                .collect::<Vec<_>>()
                .join("+")
        })
        .collect::<Vec<_>>()
        .join(" ")
}
