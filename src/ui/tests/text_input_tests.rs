use super::super::text_input::SingleLineTextInputState;

#[test]
fn text_input_inserts_at_cursor_position() {
    let mut state = SingleLineTextInputState::with_value("helo".to_string());

    state.move_left();
    state.insert_char('l');

    assert_eq!(state.value(), "hello");
    assert_eq!(state.cursor(), 4);
}

#[test]
fn text_input_backspace_removes_character_before_cursor() {
    let mut state = SingleLineTextInputState::with_value("hello".to_string());

    state.move_left();
    assert!(state.backspace());

    assert_eq!(state.value(), "helo");
    assert_eq!(state.cursor(), 3);
}

#[test]
fn text_input_delete_removes_character_at_cursor() {
    let mut state = SingleLineTextInputState::with_value("hello".to_string());

    state.move_left();
    state.move_left();
    assert!(state.delete());

    assert_eq!(state.value(), "helo");
    assert_eq!(state.cursor(), 3);
}

#[test]
fn text_input_home_and_end_move_cursor_to_bounds() {
    let mut state = SingleLineTextInputState::with_value("hello".to_string());

    assert!(state.move_home());
    assert_eq!(state.cursor(), 0);
    assert!(!state.move_left());
    assert!(state.move_end());
    assert_eq!(state.cursor(), 5);
    assert!(!state.move_right());
}

#[test]
fn text_input_handles_multibyte_characters_by_char_position() {
    let mut state = SingleLineTextInputState::with_value("äö".to_string());

    state.move_left();
    state.insert_char('ü');
    state.move_home();
    assert!(state.delete());

    assert_eq!(state.value(), "üö");
    assert_eq!(state.cursor(), 0);
}

#[test]
fn text_input_steps_over_whole_grapheme_clusters() {
    for cluster in [
        "e\u{301}",
        "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
        "\u{1F1E9}\u{1F1EA}",
        "\u{4e2d}",
    ] {
        let mut state = SingleLineTextInputState::with_value(format!("a{cluster}b"));
        state.move_left();
        assert!(state.move_left());
        assert_eq!(state.cursor(), 1);
        assert!(state.move_right());
        assert_eq!(state.cursor(), 1 + cluster.chars().count());

        assert!(state.backspace());
        assert_eq!(state.value(), "ab");
        assert_eq!(state.cursor(), 1);

        let mut state = SingleLineTextInputState::with_value(format!("a{cluster}b"));
        state.move_home();
        state.move_right();
        assert!(state.delete());
        assert_eq!(state.value(), "ab");
        assert_eq!(state.cursor(), 1);
    }
}

#[test]
fn text_input_combining_mark_joins_previous_cluster() {
    let mut state = SingleLineTextInputState::new();
    state.insert_char('e');
    state.insert_char('\u{301}');

    assert_eq!(state.value(), "e\u{301}");
    assert_eq!(state.cursor(), 2);
    assert!(state.move_left());
    assert_eq!(state.cursor(), 0);
}
