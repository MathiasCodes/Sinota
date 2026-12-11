// Test program to check keyboard input and modifiers
// This helps diagnose AltGr issues with square brackets on German keyboards

use crossterm::event::{read, Event, KeyCode, KeyModifiers};
use crossterm::terminal::{enable_raw_mode, disable_raw_mode};
use std::io::{self, Write};

fn main() -> io::Result<()> {
    println!("=== Keyboard Input Test ===");
    println!("Press keys to see how they are detected.");
    println!("Press Ctrl+C to exit.\n");
    println!("Try pressing: [ ] a A 1 Space");
    println!("Pay attention to the 'Modifiers' column for [ and ]\n");
    
    // Enable raw mode to capture all key events
    enable_raw_mode()?;
    
    let result = run_test_loop();
    
    // Always disable raw mode before exiting
    disable_raw_mode()?;
    
    result
}

fn run_test_loop() -> io::Result<()> {
    loop {
        // Read the next event
        match read()? {
            Event::Key(key_event) => {
                // Format the key information
                let key_str = match key_event.code {
                    KeyCode::Char(c) => format!("Char('{}')", c),
                    KeyCode::Enter => "Enter".to_string(),
                    KeyCode::Backspace => "Backspace".to_string(),
                    KeyCode::Left => "Left".to_string(),
                    KeyCode::Right => "Right".to_string(),
                    KeyCode::Up => "Up".to_string(),
                    KeyCode::Down => "Down".to_string(),
                    KeyCode::Tab => "Tab".to_string(),
                    KeyCode::Esc => "Esc".to_string(),
                    _ => format!("{:?}", key_event.code),
                };
                
                // Check individual modifiers
                let ctrl = key_event.modifiers.contains(KeyModifiers::CONTROL);
                let alt = key_event.modifiers.contains(KeyModifiers::ALT);
                let shift = key_event.modifiers.contains(KeyModifiers::SHIFT);
                
                // Print the result
                println!(
                    "Key: {:20} | Modifiers: Ctrl={} Alt={} Shift={} | Raw: {:?}",
                    key_str, ctrl, alt, shift, key_event.modifiers
                );
                
                // Flush output to ensure it's visible immediately
                io::stdout().flush()?;
                
                // Exit on Ctrl+C
                if key_event.code == KeyCode::Char('c') && ctrl {
                    println!("\nExiting...");
                    break;
                }
            }
            Event::Resize(width, height) => {
                println!("Terminal resized: {}x{}", width, height);
            }
            _ => {
                // Ignore other events (mouse, focus, etc.)
            }
        }
    }
    
    Ok(())
}

