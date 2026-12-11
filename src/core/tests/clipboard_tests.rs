#[cfg(unix)]
use crate::core::clipboard::run_text_command_with_timeout_for_test;
use crate::core::clipboard::{
    ClipboardBackend, ClipboardError, ClipboardImageData, decode_image_bytes_for_clipboard,
    extract_links_from_html, extract_markdown_table_from_html, extract_markdown_table_from_tsv,
    get_text_with, set_text_with,
};
use std::io::Cursor;
#[cfg(unix)]
use std::time::Duration;

#[derive(Default)]
struct MockClipboard {
    text: Option<String>,
    get_error: Option<ClipboardError>,
    set_error: Option<ClipboardError>,
}

impl ClipboardBackend for MockClipboard {
    fn get_text(&mut self) -> Result<String, ClipboardError> {
        if let Some(error) = self.get_error.clone() {
            return Err(error);
        }
        Ok(self.text.clone().unwrap_or_default())
    }

    fn set_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        if let Some(error) = self.set_error.clone() {
            return Err(error);
        }
        self.text = Some(text.to_string());
        Ok(())
    }

    fn get_html(&mut self) -> Result<Option<String>, ClipboardError> {
        Ok(None)
    }

    fn get_image(&mut self) -> Result<Option<ClipboardImageData>, ClipboardError> {
        Ok(None)
    }
}

#[test]
fn test_set_text_with_success() {
    let mut clipboard = MockClipboard::default();
    let result = set_text_with(&mut clipboard, "hello");
    assert!(result.is_ok());
    assert_eq!(clipboard.text.as_deref(), Some("hello"));
}

#[test]
fn test_get_text_with_success() {
    let mut clipboard = MockClipboard {
        text: Some("world".to_string()),
        ..Default::default()
    };
    let result = get_text_with(&mut clipboard);
    assert_eq!(result.unwrap(), "world");
}

#[test]
fn test_set_text_with_error() {
    let mut clipboard = MockClipboard {
        set_error: Some(ClipboardError::new("write failed")),
        ..Default::default()
    };
    let result = set_text_with(&mut clipboard, "ignored");
    assert!(result.is_err());
}

#[test]
fn test_get_text_with_error() {
    let mut clipboard = MockClipboard {
        get_error: Some(ClipboardError::new("read failed")),
        ..Default::default()
    };
    let result = get_text_with(&mut clipboard);
    assert!(result.is_err());
}

// ============================================================================
// HTML Link Extraction Tests
// ============================================================================

#[test]
fn extract_links_from_html_converts_single_link() {
    let html = r#"<a href="http://example.com">Example</a>"#;
    let result = extract_links_from_html(html);
    assert_eq!(result, Some("[Example](http://example.com)".to_string()));
}

#[test]
fn extract_links_from_html_converts_link_with_text_around() {
    let html = r#"See <a href="http://example.com">Example</a> for details"#;
    let result = extract_links_from_html(html);
    assert_eq!(
        result,
        Some("See [Example](http://example.com) for details".to_string())
    );
}

#[test]
fn extract_links_from_html_converts_multiple_links() {
    let html = r#"<a href="http://a.com">A</a> and <a href="http://b.com">B</a>"#;
    let result = extract_links_from_html(html);
    assert_eq!(
        result,
        Some("[A](http://a.com) and [B](http://b.com)".to_string())
    );
}

#[test]
fn extract_links_from_html_returns_none_without_links() {
    let html = r#"<div>Just some text</div>"#;
    let result = extract_links_from_html(html);
    assert!(result.is_none());
}

#[test]
fn extract_links_from_html_returns_none_for_plain_text() {
    let html = "Just plain text without any HTML";
    let result = extract_links_from_html(html);
    assert!(result.is_none());
}

#[test]
fn extract_links_from_html_handles_tracker_style_content() {
    // Simulates issue-tracker "Copy link with title" clipboard content
    let html = r#"<a href="http://tracker.example.com:8080/tracker/Projects/Demo/_workitems/edit/1234?fullScreen=true">Requirement 1234</a>: Item Reschedule"#;
    let result = extract_links_from_html(html);
    assert_eq!(
        result,
        Some("[Requirement 1234](http://tracker.example.com:8080/tracker/Projects/Demo/_workitems/edit/1234?fullScreen=true): Item Reschedule".to_string())
    );
}

#[test]
fn extract_links_from_html_decodes_html_entities() {
    let html = r#"<a href="http://example.com?a=1&amp;b=2">Link &amp; Text</a>"#;
    let result = extract_links_from_html(html);
    // The URL should keep &amp; as-is (it's in the href), but text should decode
    assert!(result.is_some());
    let text = result.unwrap();
    assert!(text.contains("[Link & Text]"));
}

#[test]
fn extract_links_from_html_strips_nested_tags_in_link_text() {
    let html = r#"<a href="http://example.com"><b>Bold</b> text</a>"#;
    let result = extract_links_from_html(html);
    assert_eq!(result, Some("[Bold text](http://example.com)".to_string()));
}

#[test]
fn extract_links_from_html_handles_single_quotes_in_href() {
    let html = r#"<a href='http://example.com'>Link</a>"#;
    let result = extract_links_from_html(html);
    assert_eq!(result, Some("[Link](http://example.com)".to_string()));
}

#[test]
fn extract_links_from_html_encloses_url_with_space_in_angle_brackets() {
    let html = r#"<a href="http://host/A Guide.html">Guide</a>"#;
    let result = extract_links_from_html(html);
    assert_eq!(
        result,
        Some("[Guide](<http://host/A Guide.html>)".to_string())
    );
}

#[test]
fn extract_links_from_html_keeps_text_around_angle_bracket_link() {
    let html = r#"<p>See <a href="http://host/A Guide.html"><b>Guide</b></a> &amp; more</p>"#;
    let result = extract_links_from_html(html);
    assert_eq!(
        result,
        Some("See [Guide](<http://host/A Guide.html>) & more".to_string())
    );
}

#[test]
fn extract_links_from_html_encloses_url_with_tab_in_angle_brackets() {
    let html = "<a href=\"http://host/a\tb\">Tab</a>";
    let result = extract_links_from_html(html);
    assert_eq!(result, Some("[Tab](<http://host/a\tb>)".to_string()));
}

#[test]
fn extract_links_from_html_encloses_url_with_unbalanced_parentheses() {
    let open = extract_links_from_html(r#"<a href="http://host/a_(b">Open</a>"#);
    assert_eq!(open, Some("[Open](<http://host/a_(b>)".to_string()));

    let close = extract_links_from_html(r#"<a href="http://host/a_b)">Close</a>"#);
    assert_eq!(close, Some("[Close](<http://host/a_b)>)".to_string()));

    let reversed = extract_links_from_html(r#"<a href="http://host/)a(">Reversed</a>"#);
    assert_eq!(reversed, Some("[Reversed](<http://host/)a(>)".to_string()));
}

#[test]
fn extract_links_from_html_keeps_plain_target_for_balanced_parentheses() {
    let html = r#"<a href="http://host/a_(b)">Balanced</a>"#;
    let result = extract_links_from_html(html);
    assert_eq!(result, Some("[Balanced](http://host/a_(b))".to_string()));
}

#[test]
fn extract_links_from_html_keeps_plain_target_when_url_has_angle_bracket() {
    let less = extract_links_from_html(r#"<a href="http://host/a&lt;b c">Less</a>"#);
    assert_eq!(less, Some("[Less](http://host/a<b c)".to_string()));

    let greater = extract_links_from_html(r#"<a href="http://host/a&gt;b c">Greater</a>"#);
    assert_eq!(greater, Some("[Greater](http://host/a>b c)".to_string()));
}

#[test]
fn extract_links_from_html_keeps_plain_target_when_url_has_line_break() {
    let html = "<a href=\"http://host/a b\nc\">Break</a>";
    let result = extract_links_from_html(html);
    assert_eq!(result, Some("[Break](http://host/a b\nc)".to_string()));
}

#[test]
fn extract_markdown_table_from_html_encloses_cell_link_with_space_in_angle_brackets() {
    let html = r#"
        <table>
          <tr><td>Name</td><td>Link</td></tr>
          <tr><td>Ada</td><td><a href="http://host/A Guide.html">Guide</a></td></tr>
        </table>
    "#;

    let result = extract_markdown_table_from_html(html);

    assert_eq!(
        result,
        Some("| Name | Link                                |\n| ---- | ----------------------------------- |\n| Ada  | [Guide](<http://host/A Guide.html>) |".to_string())
    );
}

#[test]
fn extract_markdown_table_from_html_applies_angle_bracket_rules_to_cell_links() {
    let html = "
        <table>
          <tr><td>Open</td><td>Balanced</td><td>Less</td><td>Tab</td></tr>
          <tr>
            <td><a href=\"http://host/a_(b\">O</a></td>
            <td><a href=\"http://host/a_(b)\">B</a></td>
            <td><a href=\"http://host/a&lt;b c\">L</a></td>
            <td><a href=\"http://host/a\tb\">T</a></td>
          </tr>
        </table>
    ";

    let result = extract_markdown_table_from_html(html).expect("table");
    let body = result.lines().nth(2).expect("body row");

    assert!(body.contains("[O](<http://host/a_(b>)"), "{body}");
    assert!(body.contains("[B](http://host/a_(b))"), "{body}");
    assert!(body.contains("[L](http://host/a<b c)"), "{body}");
    // The tab in the target stays a tab.
    assert!(body.contains("[T](<http://host/a\tb>)"), "{body}");
}

fn single_cell_body(cell: &str) -> String {
    let html =
        format!("<table><tr><td>H</td><td>V</td></tr><tr><td>x</td><td>{cell}</td></tr></table>");
    let result = extract_markdown_table_from_html(&html).expect("table");
    let body = result.lines().nth(2).expect("body row").to_string();
    body.trim_start_matches("| x ")
        .trim_start_matches('|')
        .trim_end_matches('|')
        .trim()
        .to_string()
}

#[test]
fn extract_markdown_table_from_html_keeps_line_break_in_cell_link_target() {
    for href in ["http://h/a\nb", "http://h/a&#10;b"] {
        let html = format!(
            "<table><tr><td>H</td><td>V</td></tr><tr><td>x</td><td><a href=\"{href}\">L</a></td></tr></table>"
        );
        let result = extract_markdown_table_from_html(&html).expect("table");
        assert!(result.contains("[L](http://h/a\nb)"), "{href}: {result:?}");
    }
}

#[test]
fn extract_markdown_table_from_html_keeps_link_target_whitespace_verbatim() {
    let cell = single_cell_body(r#"see <a href="http://h/A  B.html">the   doc</a> now"#);
    assert_eq!(cell, "see [the doc](<http://h/A  B.html>) now");
}

#[test]
fn extract_markdown_table_from_html_normalises_cell_text_around_links() {
    let cell = single_cell_body("  a \n\t  b <a href=\"http://h/x\">L</a>   c   d  ");
    assert_eq!(cell, "a b [L](http://h/x) c d");

    let cell = single_cell_body("plain   text");
    assert_eq!(cell, "plain text");

    let cell = single_cell_body(r#"<a href="http://h/x">L</a><a href="http://h/y">M</a>"#);
    assert_eq!(cell, "[L](http://h/x)[M](http://h/y)");
}

#[test]
fn extract_markdown_table_from_html_converts_outlook_style_table() {
    let html = r#"
        <html><body>
        <table border="1" style="border-collapse:collapse">
          <tr><td>Name</td><td>Status</td></tr>
          <tr><td>Ada</td><td>Done</td></tr>
          <tr><td>Bob</td><td>In progress</td></tr>
        </table>
        </body></html>
    "#;

    let result = extract_markdown_table_from_html(html);

    assert_eq!(
        result,
        Some("| Name | Status      |\n| ---- | ----------- |\n| Ada  | Done        |\n| Bob  | In progress |".to_string())
    );
}

#[test]
fn extract_markdown_table_from_html_uses_explicit_header_row() {
    let html = r#"
        <table>
          <tr><td>Ignored</td><td>Intro</td></tr>
          <tr><th>Name</th><th>Score</th></tr>
          <tr><td>Ada</td><td>10</td></tr>
        </table>
    "#;

    let result = extract_markdown_table_from_html(html);

    assert_eq!(
        result,
        Some(
            "| Name    | Score |\n| ------- | ----- |\n| Ignored | Intro |\n| Ada     | 10    |"
                .to_string()
        )
    );
}

#[test]
fn extract_markdown_table_from_html_escapes_pipes_in_cells() {
    let html = r#"
        <table>
          <tr><td>Name</td><td>Notes</td></tr>
          <tr><td>Ada</td><td>A | B</td></tr>
        </table>
    "#;

    let result = extract_markdown_table_from_html(html);

    assert_eq!(
        result,
        Some("| Name | Notes  |\n| ---- | ------ |\n| Ada  | A \\| B |".to_string())
    );
}

#[test]
fn extract_markdown_table_from_html_preserves_links_inside_cells() {
    let html = r#"
        <table>
          <tr><td>Name</td><td>Link</td></tr>
          <tr><td>Ada</td><td><a href="https://example.com">Profile</a></td></tr>
        </table>
    "#;

    let result = extract_markdown_table_from_html(html);

    assert_eq!(
        result,
        Some("| Name | Link                           |\n| ---- | ------------------------------ |\n| Ada  | [Profile](https://example.com) |".to_string())
    );
}

#[test]
fn extract_markdown_table_from_html_returns_none_for_unusable_html() {
    assert!(extract_markdown_table_from_html("<p>No table</p>").is_none());
    assert!(
        extract_markdown_table_from_html("<table><tr><td>Only one row</td></tr></table>").is_none()
    );
}

#[test]
fn extract_markdown_table_from_tsv_converts_rectangular_rows() {
    let result = extract_markdown_table_from_tsv("Name\tStatus\nAda\tDone\nBob\tIn progress");

    assert_eq!(
        result,
        Some("| Name | Status      |\n| ---- | ----------- |\n| Ada  | Done        |\n| Bob  | In progress |".to_string())
    );
}

#[test]
fn extract_markdown_table_from_tsv_rejects_non_tables() {
    assert!(extract_markdown_table_from_tsv("Name\tStatus").is_none());
    assert!(extract_markdown_table_from_tsv("Name\nAda").is_none());
    assert!(extract_markdown_table_from_tsv("Name\tStatus\nAda").is_none());
}

#[test]
fn decode_image_bytes_for_clipboard_decodes_png() {
    let image = image::RgbaImage::from_pixel(2, 1, image::Rgba([10, 20, 30, 255]));
    let mut png_bytes = Vec::new();
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
        .expect("PNG encoding should succeed");

    let decoded = decode_image_bytes_for_clipboard(&png_bytes).expect("PNG should decode");
    assert_eq!(decoded.width, 2);
    assert_eq!(decoded.height, 1);
    assert_eq!(decoded.bytes.len(), 8);
}

#[test]
fn decode_image_bytes_for_clipboard_rejects_invalid_bytes() {
    let result = decode_image_bytes_for_clipboard(b"not an image");
    assert!(result.is_err());
}

#[cfg(unix)]
#[test]
fn clipboard_cli_timeout_returns_none_instead_of_blocking() {
    let result = run_text_command_with_timeout_for_test(
        "sh",
        &["-c", "sleep 2; printf delayed"],
        Duration::from_millis(100),
    );
    assert!(result.is_none());
}

#[cfg(unix)]
#[test]
fn clipboard_cli_timeout_helper_still_returns_output_when_fast() {
    let result = run_text_command_with_timeout_for_test(
        "sh",
        &["-c", "printf clipboard"],
        Duration::from_secs(1),
    );
    assert_eq!(result.as_deref(), Some("clipboard"));
}
