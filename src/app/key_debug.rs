use std::io::{self, Write, stdout};

use crossterm::{
    event::{Event, KeyboardEnhancementFlags, PushKeyboardEnhancementFlags, read},
    execute,
    terminal::enable_raw_mode,
};

use crate::app::entry_helpers::restore_terminal;
use crate::ui::input::{NormalizedKey, NormalizedKeyCode, format_key_for_keymap};

pub(crate) fn run_key_debug() -> io::Result<()> {
    println!("Sinota Key Debug");
    println!();
    println!("Press keys to inspect how Sinota sees them.");
    println!("Press Esc or Ctrl+C to exit.");
    println!();
    println!("For each key press, Sinota prints:");
    println!("- the raw terminal event");
    println!("- the normalized Sinota key");
    println!("- the key token you can use in keymap.toml");
    println!();

    enable_raw_mode()?;

    let _ = execute!(
        stdout(),
        PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
    );

    let result = run_key_debug_loop();
    restore_terminal();
    result
}

fn run_key_debug_loop() -> io::Result<()> {
    let mut out = stdout();
    loop {
        match read()? {
            Event::Key(key_event) => {
                let normalized = NormalizedKey::from_crossterm(key_event);
                out.write_all(render_key_debug_output(&key_event, &normalized).as_bytes())?;
                out.flush()?;

                if normalized.code == NormalizedKeyCode::Escape
                    || (normalized.code == NormalizedKeyCode::Char('c')
                        && normalized.modifiers.ctrl)
                {
                    break;
                }
            }
            Event::Resize(width, height) => {
                out.write_all(render_resize_output(width, height).as_bytes())?;
                out.flush()?;
            }
            _ => {}
        }
    }

    Ok(())
}

fn render_key_debug_output(
    key_event: &crossterm::event::KeyEvent,
    normalized: &NormalizedKey,
) -> String {
    let token = format_key_for_keymap(normalized);
    format!(
        "raw: {:?}\r\nnormalized: {:?}\r\nkeymap token: {}\r\n\r\n",
        key_event, normalized, token
    )
}

fn render_resize_output(width: u16, height: u16) -> String {
    format!("resize: {}x{}\r\n\r\n", width, height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    #[test]
    fn key_debug_output_uses_crlf_line_endings() {
        let raw = KeyEvent::new(KeyCode::Backspace, KeyModifiers::CONTROL);
        let normalized = NormalizedKey::from_crossterm(raw);
        let rendered = render_key_debug_output(&raw, &normalized);

        assert!(rendered.contains("\r\nnormalized:"));
        assert!(rendered.contains("\r\nkeymap token: Ctrl+Backspace\r\n"));
        assert!(rendered.ends_with("\r\n\r\n"));
    }

    #[test]
    fn resize_output_uses_crlf_line_endings() {
        assert_eq!(render_resize_output(120, 40), "resize: 120x40\r\n\r\n");
    }
}
