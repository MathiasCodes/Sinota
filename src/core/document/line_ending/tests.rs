use super::LineEnding;

#[test]
fn detect_uniform_reports_crlf_when_every_line_ending_is_crlf() {
    assert_eq!(
        LineEnding::detect_uniform("- a\r\n- b\r\n"),
        Some(LineEnding::Crlf)
    );
}

#[test]
fn detect_uniform_reports_lf_when_every_line_ending_is_lf() {
    assert_eq!(
        LineEnding::detect_uniform("- a\n- b\n"),
        Some(LineEnding::Lf)
    );
}

#[test]
fn detect_uniform_reports_none_for_mixed_line_endings() {
    assert_eq!(LineEnding::detect_uniform("- a\r\n- b\n"), None);
}

#[test]
fn detect_uniform_reports_none_without_line_endings() {
    assert_eq!(LineEnding::detect_uniform(""), None);
    assert_eq!(LineEnding::detect_uniform("- single line"), None);
}

#[test]
fn detect_uniform_does_not_count_lone_carriage_return() {
    assert_eq!(LineEnding::detect_uniform("- a\rb\n"), Some(LineEnding::Lf));
    assert_eq!(
        LineEnding::detect_uniform("- a\rb\r\n"),
        Some(LineEnding::Crlf)
    );
    assert_eq!(LineEnding::detect_uniform("- a\rb"), None);
}

#[test]
fn detect_for_save_uses_platform_native_style_for_mixed_and_empty_content() {
    let native = if cfg!(windows) {
        LineEnding::Crlf
    } else {
        LineEnding::Lf
    };
    assert_eq!(LineEnding::platform_native(), native);
    assert_eq!(LineEnding::detect_for_save("- a\r\n- b\n"), native);
    assert_eq!(LineEnding::detect_for_save("- a"), native);
    assert_eq!(LineEnding::detect_for_save("- a\r\n"), LineEnding::Crlf);
    assert_eq!(LineEnding::detect_for_save("- a\n"), LineEnding::Lf);
}

#[test]
fn apply_converts_lf_text_to_the_style() {
    assert_eq!(LineEnding::Lf.apply("- a\n- b\n"), "- a\n- b\n");
    assert_eq!(LineEnding::Crlf.apply("- a\n- b\n"), "- a\r\n- b\r\n");
}
