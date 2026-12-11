// Public API for future features
#![allow(dead_code)]

// Input module
//
// Responsibilities:
// - Normalized key event representation
// - Terminal event loop using crossterm
// - Key event to command mapping
//
// Primary specs:
// - spec/50-command-model.md (Section 6: Keymap Interface)

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers, MouseEventKind};
use std::time::Duration;

/// Normalized key representation
///
/// This provides a platform-agnostic key event abstraction as specified in
/// spec/50-command-model.md section 6.1. It wraps crossterm's KeyEvent
/// for future portability to other backends.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NormalizedKey {
    /// The key code (e.g., character, arrow key, enter)
    pub code: NormalizedKeyCode,
    /// Active modifiers (Ctrl, Shift, Alt)
    pub modifiers: NormalizedModifiers,
}

/// Normalized key code enumeration
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum NormalizedKeyCode {
    /// A printable character
    Char(char),
    /// Enter/Return key
    Enter,
    /// Backspace key
    Backspace,
    /// Tab key
    Tab,
    /// Escape key
    Escape,
    /// Arrow keys
    Left,
    Right,
    Up,
    Down,
    /// Home/End keys
    Home,
    End,
    /// Page Up/Down
    PageUp,
    PageDown,
    /// Delete key
    Delete,
    /// Insert key
    Insert,
    /// Function keys (F1-F12)
    F(u8),
    /// Unknown key
    Unknown,
}

/// Normalized modifier flags
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct NormalizedModifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl NormalizedModifiers {
    pub fn none() -> Self {
        Self::default()
    }

    pub fn ctrl() -> Self {
        Self {
            ctrl: true,
            ..Default::default()
        }
    }

    pub fn shift() -> Self {
        Self {
            shift: true,
            ..Default::default()
        }
    }

    pub fn alt() -> Self {
        Self {
            alt: true,
            ..Default::default()
        }
    }

    pub fn ctrl_shift() -> Self {
        Self {
            ctrl: true,
            shift: true,
            ..Default::default()
        }
    }
}

impl NormalizedKey {
    /// Create a new normalized key
    pub fn new(code: NormalizedKeyCode, modifiers: NormalizedModifiers) -> Self {
        let (code, modifiers) = normalize_key_parts(code, modifiers);
        Self { code, modifiers }
    }

    /// Create a key with no modifiers
    pub fn bare(code: NormalizedKeyCode) -> Self {
        Self::new(code, NormalizedModifiers::none())
    }

    /// Create a character key with no modifiers
    pub fn char(c: char) -> Self {
        Self::bare(NormalizedKeyCode::Char(c))
    }

    /// Create a character key with shift modifier
    pub fn shift_char(c: char) -> Self {
        Self::new(NormalizedKeyCode::Char(c), NormalizedModifiers::shift())
    }

    /// Convert from crossterm KeyEvent
    pub fn from_crossterm(event: KeyEvent) -> Self {
        let modifiers = NormalizedModifiers {
            ctrl: event.modifiers.contains(KeyModifiers::CONTROL),
            alt: event.modifiers.contains(KeyModifiers::ALT),
            shift: event.modifiers.contains(KeyModifiers::SHIFT),
        };

        // Handle BackTab specially: crossterm sends Shift+Tab as BackTab
        // We normalize it to Tab with shift=true for consistent handling
        let (code, modifiers) = match event.code {
            KeyCode::BackTab => (
                NormalizedKeyCode::Tab,
                NormalizedModifiers {
                    ctrl: modifiers.ctrl,
                    alt: modifiers.alt,
                    shift: true, // BackTab always implies shift
                },
            ),
            // Some terminals encode Backspace and Ctrl+Backspace as control bytes
            // instead of using the named Backspace key with modifiers.
            KeyCode::Char('\u{8}') | KeyCode::Char('\u{7f}') => {
                (NormalizedKeyCode::Backspace, modifiers)
            }
            KeyCode::Char(c) => (NormalizedKeyCode::Char(c), modifiers),
            KeyCode::Enter => (NormalizedKeyCode::Enter, modifiers),
            KeyCode::Backspace => (NormalizedKeyCode::Backspace, modifiers),
            KeyCode::Tab => (NormalizedKeyCode::Tab, modifiers),
            KeyCode::Esc => (NormalizedKeyCode::Escape, modifiers),
            KeyCode::Left => (NormalizedKeyCode::Left, modifiers),
            KeyCode::Right => (NormalizedKeyCode::Right, modifiers),
            KeyCode::Up => (NormalizedKeyCode::Up, modifiers),
            KeyCode::Down => (NormalizedKeyCode::Down, modifiers),
            KeyCode::Home => (NormalizedKeyCode::Home, modifiers),
            KeyCode::End => (NormalizedKeyCode::End, modifiers),
            KeyCode::PageUp => (NormalizedKeyCode::PageUp, modifiers),
            KeyCode::PageDown => (NormalizedKeyCode::PageDown, modifiers),
            KeyCode::Delete => (NormalizedKeyCode::Delete, modifiers),
            KeyCode::Insert => (NormalizedKeyCode::Insert, modifiers),
            KeyCode::F(n) => (NormalizedKeyCode::F(n), modifiers),
            _ => (NormalizedKeyCode::Unknown, modifiers),
        };

        Self::new(code, modifiers)
    }
}

/// Produces the canonical identity used for keymap comparison without changing
/// terminal event normalization. Configured Ctrl/Alt letters are case-insensitive;
/// unmodified alphabetic continuation keys are likewise case-insensitive.
pub fn canonical_keymap_identity(key: &NormalizedKey, continuation: bool) -> NormalizedKey {
    let mut key = key.clone();
    if let NormalizedKeyCode::Char(character) = key.code
        && character.is_ascii_alphabetic()
        && (key.modifiers.ctrl || key.modifiers.alt || (continuation && !key.modifiers.shift))
    {
        key.code = NormalizedKeyCode::Char(character.to_ascii_lowercase());
    }
    key
}

fn normalize_key_parts(
    code: NormalizedKeyCode,
    mut modifiers: NormalizedModifiers,
) -> (NormalizedKeyCode, NormalizedModifiers) {
    if let NormalizedKeyCode::Char(c) = code
        && is_printable_char(c)
    {
        // Printable characters are modeled by their emitted character.
        // Layout-dependent Shift and AltGr-style Ctrl+Alt modifiers do not
        // participate in matching or display for character keys.
        modifiers.shift = false;
        if modifiers.ctrl && modifiers.alt {
            modifiers.ctrl = false;
            modifiers.alt = false;
        }
    }

    (code, modifiers)
}

/// Check if a character is printable (should be inserted as text)
pub fn is_printable_char(c: char) -> bool {
    // Printable characters are non-control characters
    // This includes letters, digits, punctuation, symbols, and whitespace (except control chars)
    !c.is_control() && c != '\t' && c != '\n' && c != '\r'
}

pub fn format_key_for_keymap(key: &NormalizedKey) -> String {
    let mut parts: Vec<String> = Vec::new();
    if key.modifiers.ctrl {
        parts.push("Ctrl".to_string());
    }
    if key.modifiers.alt {
        parts.push("Alt".to_string());
    }
    if key.modifiers.shift {
        parts.push("Shift".to_string());
    }

    let code = match &key.code {
        NormalizedKeyCode::Char(' ') => "Space".to_string(),
        NormalizedKeyCode::Char(c) => c.to_string(),
        NormalizedKeyCode::Enter => "Enter".to_string(),
        NormalizedKeyCode::Backspace => "Backspace".to_string(),
        NormalizedKeyCode::Tab => "Tab".to_string(),
        NormalizedKeyCode::Escape => "Esc".to_string(),
        NormalizedKeyCode::Left => "Left".to_string(),
        NormalizedKeyCode::Right => "Right".to_string(),
        NormalizedKeyCode::Up => "Up".to_string(),
        NormalizedKeyCode::Down => "Down".to_string(),
        NormalizedKeyCode::Home => "Home".to_string(),
        NormalizedKeyCode::End => "End".to_string(),
        NormalizedKeyCode::PageUp => "PageUp".to_string(),
        NormalizedKeyCode::PageDown => "PageDown".to_string(),
        NormalizedKeyCode::Delete => "Delete".to_string(),
        NormalizedKeyCode::Insert => "Insert".to_string(),
        NormalizedKeyCode::F(n) => format!("F{}", n),
        NormalizedKeyCode::Unknown => "Unknown".to_string(),
    };

    parts.push(code);
    parts.join("+")
}

/// Terminal event types
#[derive(Debug, Clone, PartialEq)]
pub enum TerminalEvent {
    /// A key was pressed
    Key(NormalizedKey),
    /// Terminal was resized
    Resize { width: u16, height: u16 },
    /// Focus gained
    FocusGained,
    /// Focus lost
    FocusLost,
    /// Mouse event (v0.4: mouse support)
    Mouse {
        kind: MouseEventKind,
        column: u16,
        row: u16,
        modifiers: NormalizedModifiers,
    },
}

/// Event loop for reading terminal events
///
/// This struct encapsulates the crossterm event reading logic and provides
/// a clean interface for the TUI layer.
pub struct EventLoop {
    /// Polling timeout for event reading
    poll_timeout: Duration,
}

impl EventLoop {
    /// Create a new event loop with default settings
    pub fn new() -> Self {
        Self {
            poll_timeout: Duration::from_millis(100),
        }
    }

    /// Create an event loop with a custom poll timeout
    pub fn with_timeout(timeout: Duration) -> Self {
        Self {
            poll_timeout: timeout,
        }
    }

    /// Poll for the next terminal event
    ///
    /// Returns `Ok(Some(event))` if an event is available,
    /// `Ok(None)` if the timeout elapsed without an event,
    /// `Err` if there was an I/O error.
    pub fn poll(&self) -> std::io::Result<Option<TerminalEvent>> {
        if event::poll(self.poll_timeout)? {
            match event::read()? {
                Event::Key(key_event) => Ok(Some(TerminalEvent::Key(
                    NormalizedKey::from_crossterm(key_event),
                ))),
                Event::Resize(width, height) => Ok(Some(TerminalEvent::Resize { width, height })),
                Event::FocusGained => Ok(Some(TerminalEvent::FocusGained)),
                Event::FocusLost => Ok(Some(TerminalEvent::FocusLost)),
                Event::Mouse(mouse_event) => {
                    // Extract mouse event details
                    let modifiers = NormalizedModifiers {
                        ctrl: mouse_event.modifiers.contains(KeyModifiers::CONTROL),
                        alt: mouse_event.modifiers.contains(KeyModifiers::ALT),
                        shift: mouse_event.modifiers.contains(KeyModifiers::SHIFT),
                    };
                    Ok(Some(TerminalEvent::Mouse {
                        kind: mouse_event.kind,
                        column: mouse_event.column,
                        row: mouse_event.row,
                        modifiers,
                    }))
                }
                Event::Paste(_) => {
                    // Paste events could be handled as InsertText in the future
                    Ok(None)
                }
            }
        } else {
            Ok(None)
        }
    }

    /// Read the next event, blocking until one is available
    pub fn read(&self) -> std::io::Result<TerminalEvent> {
        loop {
            if let Some(event) = self.poll()? {
                return Ok(event);
            }
        }
    }
}

impl Default for EventLoop {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalized_key_from_char() {
        let key = NormalizedKey::char('a');
        assert_eq!(key.code, NormalizedKeyCode::Char('a'));
        assert!(!key.modifiers.ctrl);
        assert!(!key.modifiers.alt);
        assert!(!key.modifiers.shift);
    }

    #[test]
    fn test_normalized_key_with_modifiers() {
        let key = NormalizedKey::new(NormalizedKeyCode::Char('z'), NormalizedModifiers::ctrl());
        assert_eq!(key.code, NormalizedKeyCode::Char('z'));
        assert!(key.modifiers.ctrl);
        assert!(!key.modifiers.alt);
        assert!(!key.modifiers.shift);
    }

    #[test]
    fn test_normalized_key_from_crossterm() {
        let crossterm_event = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        let normalized = NormalizedKey::from_crossterm(crossterm_event);
        assert_eq!(normalized.code, NormalizedKeyCode::Enter);
        assert!(!normalized.modifiers.ctrl);
    }

    #[test]
    fn test_normalized_key_from_crossterm_with_modifiers() {
        let crossterm_event = KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL);
        let normalized = NormalizedKey::from_crossterm(crossterm_event);
        assert_eq!(normalized.code, NormalizedKeyCode::Enter);
        assert!(normalized.modifiers.ctrl);
    }

    #[test]
    fn test_normalized_key_backtab_becomes_shift_tab() {
        // crossterm sends Shift+Tab as BackTab, we normalize it to Tab with shift=true
        let backtab =
            NormalizedKey::from_crossterm(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
        assert_eq!(backtab.code, NormalizedKeyCode::Tab);
        assert!(backtab.modifiers.shift);
        assert!(!backtab.modifiers.ctrl);
        assert!(!backtab.modifiers.alt);

        // BackTab without explicit SHIFT modifier should still have shift=true
        let backtab_no_mod =
            NormalizedKey::from_crossterm(KeyEvent::new(KeyCode::BackTab, KeyModifiers::NONE));
        assert_eq!(backtab_no_mod.code, NormalizedKeyCode::Tab);
        assert!(backtab_no_mod.modifiers.shift);
    }

    #[test]
    fn test_printable_char_absorbs_shift_into_character() {
        let normalized = NormalizedKey::from_crossterm(KeyEvent::new(
            KeyCode::Char('Z'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ));

        assert_eq!(normalized.code, NormalizedKeyCode::Char('Z'));
        assert!(normalized.modifiers.ctrl);
        assert!(!normalized.modifiers.alt);
        assert!(!normalized.modifiers.shift);
    }

    #[test]
    fn test_printable_char_absorbs_altgr_style_ctrl_alt_modifiers() {
        let normalized = NormalizedKey::from_crossterm(KeyEvent::new(
            KeyCode::Char('€'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        ));

        assert_eq!(normalized.code, NormalizedKeyCode::Char('€'));
        assert!(!normalized.modifiers.ctrl);
        assert!(!normalized.modifiers.alt);
        assert!(!normalized.modifiers.shift);
    }

    #[test]
    fn test_ctrl_backspace_control_byte_normalizes_to_backspace() {
        let normalized = NormalizedKey::from_crossterm(KeyEvent::new(
            KeyCode::Char('\u{8}'),
            KeyModifiers::CONTROL,
        ));

        assert_eq!(normalized.code, NormalizedKeyCode::Backspace);
        assert!(normalized.modifiers.ctrl);
        assert_eq!(format_key_for_keymap(&normalized), "Ctrl+Backspace");
    }

    #[test]
    fn test_del_control_byte_normalizes_to_backspace_path() {
        let normalized = NormalizedKey::from_crossterm(KeyEvent::new(
            KeyCode::Char('\u{7f}'),
            KeyModifiers::NONE,
        ));

        assert_eq!(normalized.code, NormalizedKeyCode::Backspace);
        assert!(!normalized.modifiers.ctrl);
        assert_eq!(format_key_for_keymap(&normalized), "Backspace");
    }

    #[test]
    fn test_normalized_key_arrow_keys() {
        let left = NormalizedKey::from_crossterm(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
        assert_eq!(left.code, NormalizedKeyCode::Left);

        let right =
            NormalizedKey::from_crossterm(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
        assert_eq!(right.code, NormalizedKeyCode::Right);

        let up = NormalizedKey::from_crossterm(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(up.code, NormalizedKeyCode::Up);

        let down = NormalizedKey::from_crossterm(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(down.code, NormalizedKeyCode::Down);
    }

    #[test]
    fn test_is_printable_char() {
        // Regular letters
        assert!(is_printable_char('a'));
        assert!(is_printable_char('Z'));

        // Digits
        assert!(is_printable_char('0'));
        assert!(is_printable_char('9'));

        // Punctuation
        assert!(is_printable_char('.'));
        assert!(is_printable_char('!'));

        // Space
        assert!(is_printable_char(' '));

        // Unicode
        assert!(is_printable_char('ü'));
        assert!(is_printable_char('日'));
        assert!(is_printable_char('🦀'));

        // Control characters should NOT be printable
        assert!(!is_printable_char('\n'));
        assert!(!is_printable_char('\r'));
        assert!(!is_printable_char('\t'));
        assert!(!is_printable_char('\x00'));
        assert!(!is_printable_char('\x1b')); // Escape
    }

    #[test]
    fn test_normalized_modifiers() {
        let none = NormalizedModifiers::none();
        assert!(!none.ctrl);
        assert!(!none.alt);
        assert!(!none.shift);

        let ctrl = NormalizedModifiers::ctrl();
        assert!(ctrl.ctrl);
        assert!(!ctrl.alt);
        assert!(!ctrl.shift);

        let ctrl_shift = NormalizedModifiers::ctrl_shift();
        assert!(ctrl_shift.ctrl);
        assert!(!ctrl_shift.alt);
        assert!(ctrl_shift.shift);
    }

    #[test]
    fn test_event_loop_creation() {
        let event_loop = EventLoop::new();
        assert_eq!(event_loop.poll_timeout, Duration::from_millis(100));

        let custom = EventLoop::with_timeout(Duration::from_millis(50));
        assert_eq!(custom.poll_timeout, Duration::from_millis(50));
    }

    #[test]
    fn test_mouse_event_parsing() {
        // Test that mouse events are correctly parsed with coordinates and modifiers
        // Note: We can't easily test EventLoop::poll() directly since it requires actual terminal events,
        // but we can verify the TerminalEvent enum structure and that modifiers are correctly extracted

        // Create a mouse event with no modifiers
        let mouse_event = TerminalEvent::Mouse {
            kind: MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: 10,
            row: 5,
            modifiers: NormalizedModifiers::none(),
        };

        match mouse_event {
            TerminalEvent::Mouse {
                kind,
                column,
                row,
                modifiers,
            } => {
                assert_eq!(column, 10);
                assert_eq!(row, 5);
                assert!(!modifiers.ctrl);
                assert!(!modifiers.alt);
                assert!(!modifiers.shift);
                // Verify kind is correct type
                match kind {
                    MouseEventKind::Down(_) => {}
                    _ => panic!("Expected MouseEventKind::Down"),
                }
            }
            _ => panic!("Expected Mouse event"),
        }

        // Create a mouse event with Ctrl modifier
        let mouse_event_ctrl = TerminalEvent::Mouse {
            kind: MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: 20,
            row: 15,
            modifiers: NormalizedModifiers::ctrl(),
        };

        match mouse_event_ctrl {
            TerminalEvent::Mouse { modifiers, .. } => {
                assert!(modifiers.ctrl);
                assert!(!modifiers.alt);
                assert!(!modifiers.shift);
            }
            _ => panic!("Expected Mouse event"),
        }
    }
}
