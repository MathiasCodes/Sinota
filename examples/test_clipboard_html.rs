//! Test program to check what clipboard formats are available in WSL2
//!
//! Run with: cargo run --example test_clipboard_html

use sinota::core::clipboard;

fn main() {
    println!("=== Clipboard Content Test (with WSL2 fallback) ===\n");

    // Try to get plain text
    println!("--- Plain Text ---");
    match clipboard::get_text() {
        Ok(text) => {
            println!("Length: {} chars", text.len());
            println!("Content:\n{}\n", text);
        }
        Err(e) => println!("Error: {:?}\n", e),
    }

    // Try to get HTML (now with WSL2 PowerShell fallback)
    println!("--- HTML Content (with WSL2 fallback) ---");
    match clipboard::get_html() {
        Ok(Some(html)) => {
            println!("Length: {} chars", html.len());
            println!("Content:\n{}\n", html);

            // Also test link extraction
            println!("--- Extracted Markdown ---");
            if let Some(markdown) = clipboard::extract_links_from_html(&html) {
                println!("{}\n", markdown);
            } else {
                println!("No links found in HTML\n");
            }
        }
        Ok(None) => println!("No HTML content available\n"),
        Err(e) => println!("Error: {:?}\n", e),
    }
}
