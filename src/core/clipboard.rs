// Public API for future features
#![allow(dead_code)]

use crate::core::commands::table_editor::{TableAlignment, serialize_table_to_markdown};
use crate::core::logging::LogLevel;
use crate::log_event;
use std::error::Error;
use std::fmt;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(test)]
use std::cell::RefCell;
#[cfg(not(test))]
use std::cell::RefCell;

/// Clipboard error wrapper used across clipboard helpers.
#[derive(Debug, Clone)]
pub struct ClipboardError {
    message: String,
}

impl ClipboardError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for ClipboardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl Error for ClipboardError {}

impl From<arboard::Error> for ClipboardError {
    fn from(error: arboard::Error) -> Self {
        ClipboardError::new(format!("{}", error))
    }
}

/// Image data from clipboard (RGBA format).
///
/// Contains raw RGBA pixels and dimensions for an image copied from clipboard.
#[derive(Debug, Clone)]
pub struct ClipboardImageData {
    /// Raw RGBA pixel data (4 bytes per pixel: R, G, B, A)
    pub bytes: Vec<u8>,
    /// Image width in pixels
    pub width: usize,
    /// Image height in pixels
    pub height: usize,
}

impl ClipboardImageData {
    /// Save the clipboard image to a PNG file in the assets directory.
    ///
    /// Creates the assets directory if it doesn't exist.
    /// Returns the relative path suitable for Markdown image reference.
    ///
    /// # Arguments
    /// * `workspace_dir` - The workspace root directory
    /// * `assets_directory` - The assets directory name (relative to workspace)
    ///
    /// # Returns
    /// The relative path to the saved image (e.g., "assets/pasted-2026-03-05-143025-a1b2.png")
    pub fn save_as_png(
        &self,
        workspace_dir: &std::path::Path,
        assets_directory: &str,
    ) -> Result<String, ClipboardError> {
        use chrono::Local;
        use image::{ImageBuffer, Rgba};
        use std::fs;

        // Generate unique filename: pasted-YYYY-MM-DD-HHMMSS-<4hex>.png
        let now = Local::now();
        let timestamp = now.format("%Y-%m-%d-%H%M%S").to_string();
        let random_suffix = format!("{:04x}", rand_u16());
        let filename = format!("pasted-{}-{}.png", timestamp, random_suffix);

        // Create assets directory if it doesn't exist
        let assets_path = workspace_dir.join(assets_directory);
        if !assets_path.exists() {
            fs::create_dir_all(&assets_path).map_err(|e| {
                ClipboardError::new(format!(
                    "Failed to create assets directory '{}': {}",
                    assets_path.display(),
                    e
                ))
            })?;
            log_event!(LogLevel::Info, "CLIPBOARD_IMAGE_SAVE",
                "action" => "created assets directory",
                "path" => assets_path.display().to_string()
            );
        }

        // Full path for the image file
        let image_path = assets_path.join(&filename);

        // Create RGBA image buffer from clipboard data
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_raw(self.width as u32, self.height as u32, self.bytes.clone())
                .ok_or_else(|| {
                    ClipboardError::new("Invalid image dimensions for clipboard data")
                })?;

        // Save as PNG
        img.save(&image_path).map_err(|e| {
            ClipboardError::new(format!(
                "Failed to save image to '{}': {}",
                image_path.display(),
                e
            ))
        })?;

        log_event!(LogLevel::Info, "CLIPBOARD_IMAGE_SAVE",
            "action" => "saved PNG",
            "path" => image_path.display().to_string(),
            "width" => self.width.to_string(),
            "height" => self.height.to_string()
        );

        // Return relative path for Markdown reference
        let relative_path = format!("{}/{}", assets_directory, filename);
        Ok(relative_path)
    }
}

/// Generate a simple pseudo-random u16 using system time.
/// Not cryptographically secure, but sufficient for filename uniqueness.
fn rand_u16() -> u16 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    // Mix in process ID for additional uniqueness across processes
    let pid = std::process::id();
    ((nanos ^ pid) & 0xFFFF) as u16
}

pub trait ClipboardBackend {
    fn get_text(&mut self) -> Result<String, ClipboardError>;
    fn set_text(&mut self, text: &str) -> Result<(), ClipboardError>;
    /// Get HTML content from clipboard, if available.
    /// Returns None if no HTML content is present (not an error).
    fn get_html(&mut self) -> Result<Option<String>, ClipboardError>;
    /// Get image data from clipboard, if available.
    /// Returns None if no image content is present (not an error).
    fn get_image(&mut self) -> Result<Option<ClipboardImageData>, ClipboardError>;
}

pub struct SystemClipboard {
    inner: arboard::Clipboard,
}

impl SystemClipboard {
    pub fn new() -> Result<Self, ClipboardError> {
        Ok(Self {
            inner: arboard::Clipboard::new()?,
        })
    }
}

impl ClipboardBackend for SystemClipboard {
    fn get_text(&mut self) -> Result<String, ClipboardError> {
        Ok(self.inner.get_text()?)
    }

    fn set_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        self.inner.set_text(text.to_string())?;
        Ok(())
    }

    fn get_html(&mut self) -> Result<Option<String>, ClipboardError> {
        log_event!(LogLevel::Debug, "CLIPBOARD_GET_HTML", "action" => "attempting arboard get_html");
        match self.inner.get().html() {
            Ok(html) => {
                log_event!(LogLevel::Debug, "CLIPBOARD_GET_HTML", "result" => "arboard success", "len" => html.len().to_string());
                Ok(Some(html))
            }
            Err(arboard::Error::ContentNotAvailable) => {
                log_event!(LogLevel::Debug, "CLIPBOARD_GET_HTML", "result" => "arboard ContentNotAvailable, trying WSL2 fallback");
                // Try WSL2 fallback via PowerShell if arboard can't access HTML
                get_html_via_powershell_wsl2()
            }
            Err(e) => {
                log_event!(LogLevel::Warn, "CLIPBOARD_GET_HTML", "result" => "arboard error", "error" => format!("{}", e));
                Err(ClipboardError::from(e))
            }
        }
    }

    fn get_image(&mut self) -> Result<Option<ClipboardImageData>, ClipboardError> {
        log_event!(LogLevel::Debug, "CLIPBOARD_GET_IMAGE", "action" => "attempting arboard get_image");
        match self.inner.get_image() {
            Ok(img) => {
                log_event!(LogLevel::Debug, "CLIPBOARD_GET_IMAGE",
                    "result" => "success",
                    "width" => img.width.to_string(),
                    "height" => img.height.to_string(),
                    "bytes" => img.bytes.len().to_string()
                );
                Ok(Some(ClipboardImageData {
                    bytes: img.bytes.into_owned(),
                    width: img.width,
                    height: img.height,
                }))
            }
            Err(arboard::Error::ContentNotAvailable) => {
                log_event!(LogLevel::Debug, "CLIPBOARD_GET_IMAGE", "result" => "no image in clipboard");
                try_get_image_with_linux_cli_fallback()
            }
            Err(e) => {
                log_event!(LogLevel::Warn, "CLIPBOARD_GET_IMAGE", "result" => "error", "error" => format!("{}", e));
                try_get_image_with_linux_cli_fallback()
            }
        }
    }
}

pub(crate) fn decode_image_bytes_for_clipboard(
    bytes: &[u8],
) -> Result<ClipboardImageData, ClipboardError> {
    let decoded = image::load_from_memory(bytes).map_err(|e| {
        ClipboardError::new(format!("Failed to decode clipboard image bytes: {}", e))
    })?;
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();

    Ok(ClipboardImageData {
        bytes: rgba.into_raw(),
        width: width as usize,
        height: height as usize,
    })
}

#[cfg(test)]
fn try_get_image_with_linux_cli_fallback() -> Result<Option<ClipboardImageData>, ClipboardError> {
    Ok(None)
}

#[cfg(not(test))]
fn try_get_image_with_linux_cli_fallback() -> Result<Option<ClipboardImageData>, ClipboardError> {
    #[cfg(target_os = "linux")]
    {
        let mime_types = ["image/png", "image/jpeg", "image/webp", "image/bmp"];
        for mime in mime_types {
            if let Some(bytes) = run_binary_command("wl-paste", &["--type", mime]) {
                match decode_image_bytes_for_clipboard(&bytes) {
                    Ok(image) => {
                        log_event!(
                            LogLevel::Info,
                            "CLIPBOARD_IMAGE_FALLBACK",
                            "result" => "used wl-paste fallback",
                            "mime" => mime,
                            "width" => image.width.to_string(),
                            "height" => image.height.to_string()
                        );
                        return Ok(Some(image));
                    }
                    Err(error) => {
                        log_event!(
                            LogLevel::Warn,
                            "CLIPBOARD_IMAGE_FALLBACK",
                            "result" => "decode failed",
                            "mime" => mime,
                            "error" => error.message()
                        );
                    }
                }
            }
        }
    }

    Ok(None)
}

/// Try to get HTML clipboard content via PowerShell (WSL2 fallback).
///
/// In WSL2, arboard cannot access the HTML clipboard format because the
/// WSL clipboard bridge only supports plain text. This function calls
/// PowerShell to access the Windows clipboard directly.
///
/// Returns Ok(None) if PowerShell is not available or no HTML content exists.
fn get_html_via_powershell_wsl2() -> Result<Option<String>, ClipboardError> {
    use std::process::Command;

    // Check if we're likely in WSL by looking for the PowerShell path
    let powershell_path = "/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe";
    log_event!(LogLevel::Debug, "CLIPBOARD_WSL2", "action" => "checking PowerShell path", "path" => powershell_path);

    if !std::path::Path::new(powershell_path).exists() {
        log_event!(LogLevel::Debug, "CLIPBOARD_WSL2", "result" => "PowerShell not found, not in WSL2");
        return Ok(None);
    }

    log_event!(LogLevel::Debug, "CLIPBOARD_WSL2", "result" => "PowerShell found, executing command");

    // PowerShell command to get HTML clipboard content via .NET
    let ps_command = r#"
        Add-Type -AssemblyName System.Windows.Forms
        $html = [System.Windows.Forms.Clipboard]::GetData('HTML Format')
        if ($html) { Write-Output $html }
    "#;

    let output = Command::new(powershell_path)
        .args(["-NoProfile", "-NonInteractive", "-Command", ps_command])
        .output();

    match output {
        Ok(output) if output.status.success() => {
            let html = String::from_utf8_lossy(&output.stdout).to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();

            log_event!(LogLevel::Debug, "CLIPBOARD_WSL2",
                "result" => "PowerShell success",
                "stdout_len" => html.len().to_string(),
                "stderr" => if stderr.is_empty() { "(empty)".to_string() } else { stderr.clone() }
            );

            if html.trim().is_empty() {
                log_event!(LogLevel::Debug, "CLIPBOARD_WSL2", "result" => "no HTML content in clipboard");
                Ok(None)
            } else {
                // Windows HTML clipboard format has a header we need to skip
                // Format: Version:0.9\nStartHTML:...\n...\n<html>...
                // We extract just the HTML fragment
                let fragment = extract_html_fragment(&html);
                log_event!(LogLevel::Debug, "CLIPBOARD_WSL2",
                    "result" => "extracted HTML fragment",
                    "fragment_len" => fragment.len().to_string(),
                    "fragment_preview" => fragment.chars().take(200).collect::<String>()
                );
                Ok(Some(fragment))
            }
        }
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
            log_event!(LogLevel::Warn, "CLIPBOARD_WSL2",
                "result" => "PowerShell failed",
                "exit_code" => format!("{:?}", output.status.code()),
                "stderr" => stderr
            );
            Ok(None)
        }
        Err(e) => {
            log_event!(LogLevel::Warn, "CLIPBOARD_WSL2",
                "result" => "PowerShell execution error",
                "error" => format!("{}", e)
            );
            Ok(None)
        }
    }
}

/// Extract the HTML fragment from Windows clipboard HTML format.
///
/// The Windows "HTML Format" includes metadata headers like:
/// ```text
/// Version:0.9
/// StartHTML:00000328
/// EndHTML:00000727
/// StartFragment:00000362
/// EndFragment:00000691
/// SourceURL:...
/// <html><body><!--StartFragment-->CONTENT<!--EndFragment--></body></html>
/// ```
///
/// We extract the content between StartFragment and EndFragment markers.
fn extract_html_fragment(clipboard_html: &str) -> String {
    // Try to find the fragment markers
    if let (Some(start), Some(end)) = (
        clipboard_html.find("<!--StartFragment-->"),
        clipboard_html.find("<!--EndFragment-->"),
    ) {
        let fragment_start = start + "<!--StartFragment-->".len();
        if fragment_start < end {
            return clipboard_html[fragment_start..end].to_string();
        }
    }

    // Fallback: try to find <body> content
    if let (Some(start), Some(end)) = (
        clipboard_html.find("<body>"),
        clipboard_html.find("</body>"),
    ) {
        let body_start = start + "<body>".len();
        if body_start < end {
            return clipboard_html[body_start..end].to_string();
        }
    }

    // Last resort: return as-is (strip the header lines)
    clipboard_html
        .lines()
        .skip_while(|line| {
            line.starts_with("Version:")
                || line.starts_with("StartHTML:")
                || line.starts_with("EndHTML:")
                || line.starts_with("StartFragment:")
                || line.starts_with("EndFragment:")
                || line.starts_with("SourceURL:")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn get_text() -> Result<String, ClipboardError> {
    #[cfg(debug_assertions)]
    {
        if let Some(result) = TEST_BACKEND.with(|backend| {
            backend
                .borrow_mut()
                .as_mut()
                .map(|backend| backend.get_text())
        }) {
            return result;
        }
    }

    with_system_clipboard(|clipboard| clipboard.get_text())
}

/// Get text from clipboard with Linux CLI priority/fallbacks.
///
/// On Linux, clipboard access via the primary backend can return stale content
/// in some environments. This function tries, in order:
/// 1) CLIPBOARD selection via CLI tools
/// 2) Primary backend
/// 3) PRIMARY selection via CLI tools
pub fn get_text_with_linux_cli_fallback() -> Result<String, ClipboardError> {
    #[cfg(debug_assertions)]
    if has_test_backend() {
        return get_text();
    }

    if let Some(clipboard_text) = try_get_clipboard_text() {
        log_event!(
            LogLevel::Info,
            "CLIPBOARD_CLI_FALLBACK",
            "result" => "used CLI CLIPBOARD before backend text read",
            "len" => clipboard_text.len().to_string()
        );
        return Ok(clipboard_text);
    }

    match get_text() {
        Ok(text) if !text.is_empty() => Ok(text),
        Ok(text) => {
            if let Some(primary_text) = try_get_primary_text() {
                log_event!(
                    LogLevel::Info,
                    "CLIPBOARD_PRIMARY_FALLBACK",
                    "result" => "used PRIMARY because CLIPBOARD text was empty",
                    "len" => primary_text.len().to_string()
                );
                return Ok(primary_text);
            }
            Ok(text)
        }
        Err(error) => {
            if let Some(primary_text) = try_get_primary_text() {
                log_event!(
                    LogLevel::Info,
                    "CLIPBOARD_PRIMARY_FALLBACK",
                    "result" => "used PRIMARY after CLIPBOARD read error",
                    "error" => error.message(),
                    "len" => primary_text.len().to_string()
                );
                return Ok(primary_text);
            }
            Err(error)
        }
    }
}

#[cfg(debug_assertions)]
fn has_test_backend() -> bool {
    TEST_BACKEND.with(|backend| backend.borrow().is_some())
}

#[cfg(test)]
fn try_get_clipboard_text() -> Option<String> {
    None
}

#[cfg(not(test))]
fn try_get_clipboard_text() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        // Wayland CLIPBOARD selection
        if let Some(text) = run_text_command("wl-paste", &["--no-newline"]) {
            return Some(text);
        }
        if let Some(text) = run_text_command("wl-paste", &[]) {
            return Some(text);
        }

        // X11 CLIPBOARD selection
        if let Some(text) = run_text_command("xclip", &["-selection", "clipboard", "-o"]) {
            return Some(text);
        }
        if let Some(text) = run_text_command("xsel", &["--clipboard", "--output"]) {
            return Some(text);
        }
    }
    None
}

pub fn set_text(text: &str) -> Result<(), ClipboardError> {
    #[cfg(debug_assertions)]
    {
        if let Some(result) = TEST_BACKEND.with(|backend| {
            backend
                .borrow_mut()
                .as_mut()
                .map(|backend| backend.set_text(text))
        }) {
            return result;
        }
    }

    with_system_clipboard(|clipboard| clipboard.set_text(text))
}

/// Get HTML content from clipboard, if available.
/// Returns Ok(None) if no HTML content is present.
pub fn get_html() -> Result<Option<String>, ClipboardError> {
    #[cfg(debug_assertions)]
    {
        if let Some(result) = TEST_BACKEND.with(|backend| {
            backend
                .borrow_mut()
                .as_mut()
                .map(|backend| backend.get_html())
        }) {
            return result;
        }
    }

    with_system_clipboard(|clipboard| clipboard.get_html())
}

/// Get image data from clipboard, if available.
/// Returns Ok(None) if no image content is present.
///
/// Note: WSL2 may not support image clipboard access via arboard.
pub fn get_image() -> Result<Option<ClipboardImageData>, ClipboardError> {
    #[cfg(debug_assertions)]
    {
        if let Some(result) = TEST_BACKEND.with(|backend| {
            backend
                .borrow_mut()
                .as_mut()
                .map(|backend| backend.get_image())
        }) {
            return result;
        }
    }

    with_system_clipboard(|clipboard| clipboard.get_image())
}

pub fn get_text_with(backend: &mut dyn ClipboardBackend) -> Result<String, ClipboardError> {
    backend.get_text()
}

pub fn set_text_with(backend: &mut dyn ClipboardBackend, text: &str) -> Result<(), ClipboardError> {
    backend.set_text(text)
}

/// Normalise line endings of pasted text: `\r\n` and a lone `\r` become `\n`
/// (spec/70-clipboard-integration.md §5.3), so block text never contains `\r`.
pub fn normalise_pasted_line_endings(text: String) -> String {
    if !text.contains('\r') {
        return text;
    }
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Extract links from HTML content and convert to Markdown format.
///
/// Converts `<a href="URL">TEXT</a>` patterns to `[TEXT](URL)` Markdown links.
/// Non-link text content is preserved as-is.
///
/// Returns None if the HTML contains no links (caller should use plain text instead).
pub fn extract_links_from_html(html: &str) -> Option<String> {
    use regex::Regex;

    // Match <a href="...">...</a> patterns (handles single and double quotes)
    let link_regex = Regex::new(r#"<a\s+[^>]*href\s*=\s*["']([^"']+)["'][^>]*>(.*?)</a>"#).ok()?;

    if !link_regex.is_match(html) {
        return None;
    }

    // Convert links to Markdown and strip tags from the text between them.
    // Each segment is cleaned on its own so that an angle-bracket link target
    // is not mistaken for an HTML tag.
    let mut result = String::new();
    let mut last_end = 0;
    for caps in link_regex.captures_iter(html) {
        let Some(whole) = caps.get(0) else {
            continue;
        };
        result.push_str(&clean_html_text(&html[last_end..whole.start()]));
        let url = decode_html_entities(&caps[1]);
        let text = clean_html_text(&caps[2]);
        result.push_str(&format_markdown_link(&text, &url));
        last_end = whole.end();
    }
    result.push_str(&clean_html_text(&html[last_end..]));

    // Trim whitespace
    let result = result.trim().to_string();

    if result.is_empty() {
        None
    } else {
        Some(result)
    }
}

/// Extract the first usable HTML table and convert it to Markdown table syntax.
///
/// This intentionally keeps only table text and links. Visual formatting from
/// the source application is discarded.
pub fn extract_markdown_table_from_html(html: &str) -> Option<String> {
    let rows = parse_first_html_table_rows(html)?;
    rows_to_markdown_table(rows)
}

/// Convert tab-separated clipboard text to Markdown table syntax.
///
/// Returns None unless the text has at least two non-empty rows with the same
/// column count of two or more.
pub fn extract_markdown_table_from_tsv(text: &str) -> Option<String> {
    let rows: Vec<Vec<String>> = text
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || !trimmed.contains('\t') {
                return None;
            }

            Some(
                trimmed
                    .split('\t')
                    .map(normalize_html_cell_text)
                    .collect::<Vec<_>>(),
            )
        })
        .collect();

    if rows.len() < 2 {
        return None;
    }

    let column_count = rows.first()?.len();
    if column_count < 2 || rows.iter().any(|row| row.len() != column_count) {
        return None;
    }

    rows_to_markdown_table(
        rows.into_iter()
            .map(|cells| HtmlTableRow {
                has_header_cell: false,
                cells,
            })
            .collect(),
    )
}

#[derive(Debug, Default)]
struct HtmlTableRow {
    has_header_cell: bool,
    cells: Vec<String>,
}

#[derive(Debug, Default)]
struct HtmlCellBuilder {
    is_header: bool,
    parts: Vec<HtmlCellPart>,
}

/// A piece of cell content. Link parts are already formatted Markdown and
/// must keep their target verbatim.
#[derive(Debug)]
enum HtmlCellPart {
    Text(String),
    Link(String),
}

impl HtmlCellBuilder {
    fn push_text(&mut self, value: &str) {
        if let Some(HtmlCellPart::Text(text)) = self.parts.last_mut() {
            text.push_str(value);
        } else {
            self.parts.push(HtmlCellPart::Text(value.to_string()));
        }
    }

    /// Normalise whitespace in text parts only; link parts stay untouched.
    fn finish(&self) -> String {
        let mut out = String::new();
        for part in &self.parts {
            match part {
                HtmlCellPart::Text(text) => {
                    for ch in decode_html_entities(text).chars() {
                        if ch.is_whitespace() {
                            if !out.is_empty() && !out.ends_with(' ') {
                                out.push(' ');
                            }
                        } else {
                            out.push(ch);
                        }
                    }
                }
                HtmlCellPart::Link(markdown) => out.push_str(markdown),
            }
        }
        out.trim_end_matches(' ').to_string()
    }
}

#[derive(Debug)]
struct HtmlLinkBuilder {
    href: String,
    text: String,
}

fn parse_first_html_table_rows(html: &str) -> Option<Vec<HtmlTableRow>> {
    use quick_xml::Reader;
    use quick_xml::events::Event;

    let mut reader = Reader::from_str(html);
    reader.config_mut().trim_text(false);

    let mut in_table = false;
    let mut table_depth = 0usize;
    let mut found_first_table = false;
    let mut current_row: Option<HtmlTableRow> = None;
    let mut current_cell: Option<HtmlCellBuilder> = None;
    let mut current_link: Option<HtmlLinkBuilder> = None;
    let mut rows = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) => {
                let name_buf = event.name().as_ref().to_vec();
                let name = local_name(&name_buf);
                if ascii_eq(name, b"table") {
                    if found_first_table {
                        table_depth += usize::from(in_table);
                        continue;
                    }
                    found_first_table = true;
                    in_table = true;
                    table_depth = 1;
                    continue;
                }

                if !in_table {
                    continue;
                }

                match name {
                    tag if ascii_eq(tag, b"tr") && table_depth == 1 => {
                        current_row = Some(HtmlTableRow::default());
                    }
                    tag if (ascii_eq(tag, b"td") || ascii_eq(tag, b"th")) && table_depth == 1 => {
                        current_cell = Some(HtmlCellBuilder {
                            is_header: ascii_eq(tag, b"th"),
                            parts: Vec::new(),
                        });
                    }
                    tag if ascii_eq(tag, b"a") && current_cell.is_some() => {
                        if let Some(href) = href_attr(&reader, &event) {
                            current_link = Some(HtmlLinkBuilder {
                                href,
                                text: String::new(),
                            });
                        }
                    }
                    tag if ascii_eq(tag, b"br") && current_cell.is_some() => {
                        append_cell_text(&mut current_cell, &mut current_link, " ");
                    }
                    tag if ascii_eq(tag, b"table") => {
                        table_depth += 1;
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(event)) => {
                let name_buf = event.name().as_ref().to_vec();
                let name = local_name(&name_buf);
                if !in_table {
                    continue;
                }
                if ascii_eq(name, b"br") && current_cell.is_some() {
                    append_cell_text(&mut current_cell, &mut current_link, " ");
                }
            }
            Ok(Event::Text(text)) if current_cell.is_some() => {
                if let Ok(content) = text.html_content() {
                    append_cell_text(&mut current_cell, &mut current_link, &content);
                }
            }
            Ok(Event::CData(text)) if current_cell.is_some() => {
                if let Ok(content) = text.decode() {
                    append_cell_text(&mut current_cell, &mut current_link, &content);
                }
            }
            Ok(Event::End(event)) => {
                let name_buf = event.name().as_ref().to_vec();
                let name = local_name(&name_buf);
                if !in_table {
                    continue;
                }

                match name {
                    tag if ascii_eq(tag, b"a") => {
                        finish_link(&mut current_cell, &mut current_link);
                    }
                    tag if ascii_eq(tag, b"td") || ascii_eq(tag, b"th") => {
                        finish_link(&mut current_cell, &mut current_link);
                        if let Some(cell) = current_cell.take()
                            && let Some(row) = &mut current_row
                        {
                            row.has_header_cell |= cell.is_header;
                            row.cells.push(cell.finish());
                        }
                    }
                    tag if ascii_eq(tag, b"tr") => {
                        if let Some(row) = current_row.take()
                            && !row.cells.is_empty()
                        {
                            rows.push(row);
                        }
                    }
                    tag if ascii_eq(tag, b"table") => {
                        table_depth = table_depth.saturating_sub(1);
                        if table_depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => return None,
            _ => {}
        }
    }

    if rows.is_empty() { None } else { Some(rows) }
}

fn rows_to_markdown_table(mut rows: Vec<HtmlTableRow>) -> Option<String> {
    rows.retain(|row| !row.cells.is_empty());
    if rows.len() < 2 {
        return None;
    }

    let header_idx = rows.iter().position(|row| row.has_header_cell).unwrap_or(0);
    let headers = rows.remove(header_idx).cells;
    let column_count = headers.len();
    if column_count < 2 {
        return None;
    }

    let mut body_rows = Vec::new();
    for mut row in rows {
        if row.cells.len() > column_count {
            return None;
        }
        row.cells.resize(column_count, String::new());
        body_rows.push(row.cells);
    }

    if body_rows.is_empty() {
        return None;
    }

    let alignments = vec![TableAlignment::None; column_count];
    let markdown = serialize_table_to_markdown(&headers, &alignments, &body_rows);
    if markdown.is_empty() {
        None
    } else {
        Some(markdown)
    }
}

fn append_cell_text(
    current_cell: &mut Option<HtmlCellBuilder>,
    current_link: &mut Option<HtmlLinkBuilder>,
    value: &str,
) {
    if let Some(link) = current_link {
        link.text.push_str(value);
    } else if let Some(cell) = current_cell {
        cell.push_text(value);
    }
}

fn finish_link(
    current_cell: &mut Option<HtmlCellBuilder>,
    current_link: &mut Option<HtmlLinkBuilder>,
) {
    let Some(link) = current_link.take() else {
        return;
    };
    let Some(cell) = current_cell else {
        return;
    };

    let text = normalize_html_cell_text(&link.text);
    if text.is_empty() {
        return;
    }

    cell.parts
        .push(HtmlCellPart::Link(format_markdown_link(&text, &link.href)));
}

/// Format a Markdown link, enclosing the target in angle brackets when a
/// plain `(URL)` target would break (`spec/70-clipboard-integration.md` §3.1).
fn format_markdown_link(text: &str, url: &str) -> String {
    if link_target_needs_angle_brackets(url) {
        format!("[{}](<{}>)", text, url)
    } else {
        format!("[{}]({})", text, url)
    }
}

/// A target needs angle brackets when it contains a space, a tab or an
/// unbalanced parenthesis, unless it contains `<`, `>` or a line break,
/// which angle brackets cannot hold.
fn link_target_needs_angle_brackets(url: &str) -> bool {
    if url.contains(['<', '>', '\n', '\r']) {
        return false;
    }
    url.contains([' ', '\t']) || !has_balanced_parentheses(url)
}

fn has_balanced_parentheses(value: &str) -> bool {
    let mut depth: usize = 0;
    for ch in value.chars() {
        match ch {
            '(' => depth += 1,
            ')' => match depth.checked_sub(1) {
                Some(next) => depth = next,
                None => return false,
            },
            _ => {}
        }
    }
    depth == 0
}

fn href_attr(
    reader: &quick_xml::Reader<&[u8]>,
    event: &quick_xml::events::BytesStart<'_>,
) -> Option<String> {
    event.attributes().flatten().find_map(|attr| {
        if !ascii_eq(local_name(attr.key.as_ref()), b"href") {
            return None;
        }
        // HTML attribute values are not XML-normalised: tabs and line breaks
        // in a target stay as written, so decode and unescape without
        // `decoded_and_normalized_value`.
        let decoded = reader.decoder().decode(&attr.value).ok()?;
        quick_xml::escape::unescape(&decoded)
            .ok()
            .map(|value| value.to_string())
    })
}

fn normalize_html_cell_text(value: &str) -> String {
    decode_html_entities(value)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn local_name(name: &[u8]) -> &[u8] {
    name.rsplit(|byte| *byte == b':').next().unwrap_or(name)
}

fn ascii_eq(left: &[u8], right: &[u8]) -> bool {
    left.eq_ignore_ascii_case(right)
}

/// Strip all HTML tags from a string
fn strip_html_tags(s: &str) -> String {
    use regex::Regex;
    let tag_regex = Regex::new(r"<[^>]+>").unwrap();
    tag_regex.replace_all(s, "").to_string()
}

/// Strip HTML tags, then decode common HTML entities
fn clean_html_text(s: &str) -> String {
    decode_html_entities(&strip_html_tags(s))
}

/// Decode common HTML entities
fn decode_html_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

fn with_system_clipboard<T>(
    action: impl FnOnce(&mut SystemClipboard) -> Result<T, ClipboardError>,
) -> Result<T, ClipboardError> {
    SYSTEM_CLIPBOARD.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = Some(SystemClipboard::new()?);
        }

        let clipboard = slot
            .as_mut()
            .ok_or_else(|| ClipboardError::new("clipboard unavailable"))?;
        action(clipboard)
    })
}

#[cfg(test)]
fn try_get_primary_text() -> Option<String> {
    None
}

#[cfg(not(test))]
fn try_get_primary_text() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        // Wayland PRIMARY selection
        if let Some(text) =
            run_text_command("wl-paste", &["--primary", "--no-newline"]).or_else(|| {
                // Fallback for wl-clipboard variants that do not support --no-newline
                run_text_command("wl-paste", &["--primary"])
            })
        {
            return Some(text);
        }

        // X11 PRIMARY selection
        if let Some(text) = run_text_command("xclip", &["-selection", "primary", "-o"]) {
            return Some(text);
        }
        if let Some(text) = run_text_command("xsel", &["--primary", "--output"]) {
            return Some(text);
        }
    }

    None
}

const CLIPBOARD_CLI_TIMEOUT: Duration = Duration::from_millis(1500);

fn run_command_with_timeout(program: &str, args: &[&str], timeout: Duration) -> Option<Output> {
    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;

    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return child.wait_with_output().ok(),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    log_event!(
                        LogLevel::Warn,
                        "CLIPBOARD_CLI_TIMEOUT",
                        "program" => program.to_string(),
                        "args" => args.join(" "),
                        "timeout_ms" => timeout.as_millis().to_string()
                    );
                    return None;
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn run_text_command(program: &str, args: &[&str]) -> Option<String> {
    let output = run_command_with_timeout(program, args, CLIPBOARD_CLI_TIMEOUT)?;
    if !output.status.success() {
        return None;
    }

    let text = String::from_utf8_lossy(&output.stdout).to_string();
    if text.trim().is_empty() {
        return None;
    }
    Some(text)
}

fn run_binary_command(program: &str, args: &[&str]) -> Option<Vec<u8>> {
    let output = run_command_with_timeout(program, args, CLIPBOARD_CLI_TIMEOUT)?;
    if !output.status.success() || output.stdout.is_empty() {
        return None;
    }

    Some(output.stdout)
}

#[cfg(test)]
pub(crate) fn run_text_command_with_timeout_for_test(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Option<String> {
    let output = run_command_with_timeout(program, args, timeout)?;
    if !output.status.success() {
        return None;
    }

    let text = String::from_utf8_lossy(&output.stdout).to_string();
    if text.trim().is_empty() {
        return None;
    }
    Some(text)
}

thread_local! {
    static SYSTEM_CLIPBOARD: RefCell<Option<SystemClipboard>> = const { RefCell::new(None) };
}

// Test backend support - available in debug builds (includes tests)
#[cfg(debug_assertions)]
thread_local! {
    static TEST_BACKEND: RefCell<Option<Box<dyn ClipboardBackend>>> = RefCell::new(None);
}

/// Set a test backend for clipboard operations (test helper)
///
/// This function is only available in debug builds and allows tests to inject
/// a mock clipboard backend for isolated testing.
#[doc(hidden)]
#[cfg(debug_assertions)]
pub fn set_test_backend(backend: Box<dyn ClipboardBackend>) {
    TEST_BACKEND.with(|cell| {
        *cell.borrow_mut() = Some(backend);
    });
}

/// Clear the test backend (test helper)
///
/// This function is only available in debug builds and clears any previously
/// set test backend, restoring normal clipboard behavior.
#[doc(hidden)]
#[cfg(debug_assertions)]
pub fn clear_test_backend() {
    TEST_BACKEND.with(|cell| {
        *cell.borrow_mut() = None;
    });
}
