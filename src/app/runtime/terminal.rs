use std::io::{self, stdout};

#[cfg(not(windows))]
use crossterm::event::EnableBracketedPaste;
use crossterm::{
    cursor::Hide,
    event::{EnableMouseCapture, KeyboardEnhancementFlags, PushKeyboardEnhancementFlags},
    execute,
    terminal::{EnterAlternateScreen, enable_raw_mode},
};
use ratatui::Terminal;
use ratatui::prelude::CrosstermBackend;

use crate::app::entry_helpers::effective_wrap_width;
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;
use crate::ui::inline_images::{InlineImageRenderMachine, detect_inline_image_machine};

pub(crate) struct RuntimeTerminal {
    pub(crate) terminal: Terminal<CrosstermBackend<std::io::Stdout>>,
    pub(crate) inline_image_machine: InlineImageRenderMachine,
    pub(crate) current_wrap_width: usize,
}

pub(crate) fn setup_runtime_terminal(
    config: &AppConfig,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) -> io::Result<RuntimeTerminal> {
    enable_raw_mode()?;

    // Core terminal setup (required)
    execute!(stdout(), EnterAlternateScreen, EnableMouseCapture, Hide)?;

    // Keyboard enhancement is optional — not supported on Windows legacy console API.
    // Ignore errors here; the feature improves ESC-sequence disambiguation but is not required.
    let _ = execute!(
        stdout(),
        PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
    );

    // Bracketed paste is optional; unsupported terminals retain printable paste input.
    // Not enabled on Windows: the console input backend cannot deliver paste events, and the
    // mode alters Enter key modifiers (spec/90-application-lifecycle.md §2.3).
    #[cfg(not(windows))]
    let _ = execute!(stdout(), EnableBracketedPaste);

    let backend = CrosstermBackend::new(stdout());
    let terminal = Terminal::new(backend)?;
    let inline_image_machine = detect_inline_image_machine(&config.visual);

    let size = terminal.size()?;
    let current_wrap_width = effective_wrap_width(size.width, &config.editor);
    executor.set_wrap_width(current_wrap_width);
    let resize_inv = executor.handle_resize();
    runtime_state
        .wrap_cache
        .apply_invalidations(&resize_inv.invalidations);
    runtime_state
        .highlight_cache
        .apply_invalidations(&resize_inv.invalidations);

    Ok(RuntimeTerminal {
        terminal,
        inline_image_machine,
        current_wrap_width,
    })
}
