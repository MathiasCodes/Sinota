use super::super::syntax::SyntaxHighlighter;

#[test]
fn test_syntax_highlighter_rust() {
    let highlighter = SyntaxHighlighter::default();
    let line = "fn main() { println!(\"hi\"); }";

    let spans = highlighter.highlight_line(Some("rust"), line);

    // Ensure full line is covered and highlighting produced at least one span.
    let reconstructed: String = spans.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(reconstructed, line);
    assert!(!spans.is_empty());
}
