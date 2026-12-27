use std::cell::RefCell;
use std::io::stdout;
use std::rc::Rc;

#[cfg(not(windows))]
use crossterm::event::DisableBracketedPaste;
use crossterm::{
    cursor::Show,
    event::{DisableMouseCapture, PopKeyboardEnhancementFlags},
    execute,
    terminal::{LeaveAlternateScreen, disable_raw_mode},
};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::Line;

use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;
use crate::core::cursor::Cursor;
use crate::core::index::LinkIndex;
use crate::core::logging::LogLevel;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CliMode {
    Run,
    KeyDebug,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CliRequest {
    pub(crate) mode: CliMode,
    pub(crate) disable_reload: bool,
    pub(crate) log_level: LogLevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CliParseResult {
    Run(CliRequest),
    Exit(i32),
}

/// Error printed when interactive mode starts with a redirected stdout.
pub(crate) const STDOUT_NOT_TERMINAL_ERROR: &str =
    "Error: stdout is not a terminal. Sinota needs an interactive terminal on stdout.";

/// Decides whether the requested mode may start (spec 90 §2.1.1): interactive
/// mode needs stdout to be a terminal; other modes are unaffected.
pub(crate) fn check_stdout_for_mode(
    mode: CliMode,
    stdout_is_terminal: bool,
) -> Result<(), &'static str> {
    if mode == CliMode::Run && !stdout_is_terminal {
        Err(STDOUT_NOT_TERMINAL_ERROR)
    } else {
        Ok(())
    }
}

pub(crate) fn effective_wrap_width(
    term_width: u16,
    config: &crate::core::config::EditorConfig,
) -> usize {
    let width = term_width.saturating_sub(config.viewport_wrap_margin) as usize;
    width.max(config.min_wrap_width)
}

pub(crate) fn restore_terminal() {
    // Pop keyboard enhancement first (may fail on Windows legacy console — that's OK)
    let _ = execute!(stdout(), PopKeyboardEnhancementFlags);

    // Bracketed paste is optional, but restore it before leaving the alternate screen.
    // Mirrors the platform condition of setup: never enabled on Windows, so nothing to restore.
    #[cfg(not(windows))]
    let _ = execute!(stdout(), DisableBracketedPaste);

    // Core terminal restore (always attempt)
    let _ = execute!(stdout(), Show, DisableMouseCapture, LeaveAlternateScreen);
    let _ = disable_raw_mode();
}

pub(crate) fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints(
            [
                Constraint::Percentage((100 - percent_y) / 2),
                Constraint::Percentage(percent_y),
                Constraint::Percentage((100 - percent_y) / 2),
            ]
            .as_ref(),
        )
        .split(area);

    let vertical_chunk = popup_layout[1];

    let horizontal_layout = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(
            [
                Constraint::Percentage((100 - percent_x) / 2),
                Constraint::Percentage(percent_x),
                Constraint::Percentage((100 - percent_x) / 2),
            ]
            .as_ref(),
        )
        .split(vertical_chunk);

    horizontal_layout[1]
}

pub(crate) fn build_command_list_scrollbar_lines(
    total_rows: usize,
    viewport_rows: usize,
    scroll_offset: usize,
    height: usize,
) -> Vec<Line<'static>> {
    let mut lines = Vec::with_capacity(height);
    if height == 0 {
        return lines;
    }

    if height == 1 {
        lines.push(Line::from("█"));
        return lines;
    }

    let has_arrows = height >= 3;
    let track_len = if has_arrows { height - 2 } else { height };
    if has_arrows {
        lines.push(Line::from("↑"));
    }

    if track_len == 0 {
        if has_arrows {
            lines.push(Line::from("↓"));
        }
        return lines;
    }

    let total = total_rows.max(1);
    let visible = viewport_rows.max(1).min(total);
    let max_offset = total.saturating_sub(visible);
    let clamped_offset = scroll_offset.min(max_offset);

    let mut thumb_len = (track_len * visible).div_ceil(total);
    thumb_len = thumb_len.clamp(1, track_len);

    let thumb_start = if max_offset == 0 || track_len == thumb_len {
        0
    } else {
        (clamped_offset * (track_len - thumb_len) + (max_offset / 2)) / max_offset
    };

    let thumb_end = thumb_start + thumb_len;
    for row in 0..track_len {
        let symbol = if row >= thumb_start && row < thumb_end {
            "█"
        } else {
            "│"
        };
        lines.push(Line::from(symbol));
    }

    if has_arrows {
        lines.push(Line::from("↓"));
    }

    lines
}

/// The executor keeps every page of `document`, as recovered text may be nowhere
/// else. The cursor is only a start: opening the journal of today moves it.
pub(crate) fn create_executor_from_document(
    mut document: crate::core::document::Document,
    link_index: Rc<RefCell<LinkIndex>>,
    coalesce_window_ms: u64,
) -> CommandExecutor {
    use crate::core::document::PageKey;
    use chrono::Local;

    let today = Local::now();
    let today_name = crate::core::journal::format_journal_filename(today.date_naive());
    let today_key = PageKey::from_name(&today_name);

    // The file of a page can be empty. Only if that is so for all of them, one
    // gets a block.
    let displayed_block = document
        .get_page(&today_key)
        .into_iter()
        .chain(document.pages())
        .find_map(|page| document.displayed_root_blocks(page).first().copied());
    let cursor_block = displayed_block.or_else(|| {
        let page_key = document.pages().next()?.key.clone();
        let (block_id, _) = document.ensure_displayed_root_block(&page_key)?;
        Some(block_id)
    });

    match cursor_block {
        Some(block_id) => {
            let cursor = Cursor::new(block_id, 0);
            CommandExecutor::with_document_and_cursor(
                document,
                cursor,
                link_index,
                coalesce_window_ms,
            )
        }
        // There is no page.
        None => CommandExecutor::new(link_index, coalesce_window_ms),
    }
}

pub(crate) fn apply_cli_request(mut config: AppConfig, request: CliRequest) -> AppConfig {
    if request.disable_reload {
        config.reload = crate::core::config::ReloadConfig::disabled();
    }
    config
}

pub(crate) fn print_help() {
    println!("Sinota - Personal Knowledge Base TUI");
    println!();
    println!("Usage: sinota [OPTIONS]");
    println!();
    println!("Options:");
    println!("  --no-reload              Disable automatic file reload");
    println!("  --log-level <level>      Set log level (error|warn|info|debug|trace)");
    println!("                           Default: warn");
    println!("  --key-debug              Print raw and normalized key events for this terminal");
    println!("  --help, -h               Show this help message");
    println!("  --version, -V            Show the version");
}

/// The `--version` output, `sinota <version>`, which the release workflow
/// checks against the tag.
fn version_line() -> String {
    format!("sinota {}", env!("CARGO_PKG_VERSION"))
}

pub(crate) fn parse_cli_args() -> CliParseResult {
    let args: Vec<String> = std::env::args().collect();
    parse_cli_args_from(&args)
}

fn parse_cli_args_from(args: &[String]) -> CliParseResult {
    let mut request = CliRequest {
        mode: CliMode::Run,
        disable_reload: false,
        log_level: LogLevel::Warn,
    };

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--no-reload" => {
                request.disable_reload = true;
                i += 1;
            }
            "--log-level" => {
                if i + 1 >= args.len() {
                    eprintln!("Error: --log-level requires an argument");
                    eprintln!("Valid levels: error, warn, info, debug, trace");
                    return CliParseResult::Exit(1);
                }
                match LogLevel::from_str(&args[i + 1]) {
                    Some(level) => {
                        request.log_level = level;
                        i += 2;
                    }
                    None => {
                        eprintln!("Error: Invalid log level '{}'", args[i + 1]);
                        eprintln!("Valid levels: error, warn, info, debug, trace");
                        return CliParseResult::Exit(1);
                    }
                }
            }
            "--key-debug" => {
                request.mode = CliMode::KeyDebug;
                i += 1;
            }
            "--help" | "-h" => {
                print_help();
                return CliParseResult::Exit(0);
            }
            "--version" | "-V" => {
                println!("{}", version_line());
                return CliParseResult::Exit(0);
            }
            _ => {
                eprintln!("Unknown option: {}", args[i]);
                eprintln!("Use --help for usage information");
                return CliParseResult::Exit(1);
            }
        }
    }

    CliParseResult::Run(request)
}

#[cfg(test)]
mod cli_tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn parse_cli_args_accepts_key_debug() {
        let parsed = parse_cli_args_from(&args(&["sinota", "--key-debug"]));

        assert_eq!(
            parsed,
            CliParseResult::Run(CliRequest {
                mode: CliMode::KeyDebug,
                disable_reload: false,
                log_level: LogLevel::Warn,
            })
        );
    }

    #[test]
    fn parse_cli_args_keeps_other_flags_with_key_debug() {
        let parsed = parse_cli_args_from(&args(&[
            "sinota",
            "--key-debug",
            "--no-reload",
            "--log-level",
            "trace",
        ]));

        assert_eq!(
            parsed,
            CliParseResult::Run(CliRequest {
                mode: CliMode::KeyDebug,
                disable_reload: true,
                log_level: LogLevel::Trace,
            })
        );
    }

    #[test]
    fn parse_cli_args_exits_successfully_for_version() {
        for flag in ["--version", "-V"] {
            let parsed = parse_cli_args_from(&args(&["sinota", flag]));

            assert_eq!(parsed, CliParseResult::Exit(0));
        }
    }

    #[test]
    fn version_line_names_binary_and_package_version() {
        assert_eq!(
            version_line(),
            format!("sinota {}", env!("CARGO_PKG_VERSION"))
        );
    }
}

#[cfg(test)]
mod stdout_check_tests {
    use super::*;

    #[test]
    fn run_mode_requires_terminal_stdout() {
        assert_eq!(check_stdout_for_mode(CliMode::Run, true), Ok(()));
        assert_eq!(
            check_stdout_for_mode(CliMode::Run, false),
            Err(STDOUT_NOT_TERMINAL_ERROR)
        );
    }

    #[test]
    fn key_debug_ignores_stdout_state() {
        assert_eq!(check_stdout_for_mode(CliMode::KeyDebug, false), Ok(()));
    }
}
