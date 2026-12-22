use super::*;
use crate::core::commands::types::CharSelection;
use crate::core::config::SmartQuotes;
use crate::core::text::TextBuffer;

// ===== InsertText and DeleteBackward Tests =====

#[test]
fn test_insert_text_basic() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    // Insert text at cursor
    let result = executor.execute(Command::InsertText {
        text: "hello".to_string(),
    });

    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 5); // Cursor advanced

    // Check block text
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "hello");
}

#[test]
fn test_insert_text_auto_pairs_basic() {
    let pairs = [("(", ")"), ("[", "]"), ("{", "}"), ("\"", "\""), ("`", "`")];
    for (open, close) in pairs {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let result = executor.execute(Command::InsertText {
            text: open.to_string(),
        });
        assert!(result.success);
        assert_eq!(cursor_byte_offset(&executor), open.len());

        let block = executor
            .document
            .get_block(&cursor_block_id(&executor))
            .unwrap();
        assert_eq!(block.text_content(), format!("{open}{close}"));
    }
}

#[test]
fn test_insert_text_asterisk_without_selection_inserts_plain_text() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let result = executor.execute(Command::InsertText {
        text: "*".to_string(),
    });

    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 1);

    let block = executor
        .document
        .get_block(&cursor_block_id(&executor))
        .unwrap();
    assert_eq!(block.text_content(), "*");
}

#[test]
fn test_insert_text_auto_pair_clamps_stale_cursor_on_empty_block() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let original_block_id = cursor_block_id(&executor);

    executor.execute(Command::InsertText {
        text: "This is a longer source block for a stale cursor".to_string(),
    });
    executor.execute(Command::SplitBlock);

    let new_block_id = cursor_block_id(&executor);
    assert_ne!(new_block_id, original_block_id);
    assert_eq!(cursor_byte_offset(&executor), 0);

    if let EditorMode::Edit { cursor, .. } = &mut executor.editor_mode {
        cursor.byte_offset = 43;
    }

    let result = executor.execute(Command::InsertText {
        text: "[".to_string(),
    });

    assert!(result.success);
    assert_eq!(cursor_block_id(&executor), new_block_id);
    assert_eq!(cursor_byte_offset(&executor), 1);

    let block = executor.document.get_block(&new_block_id).unwrap();
    assert_eq!(block.text_content(), "[]");
}

#[test]
fn test_insert_text_skips_over_auto_paired_closer() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "()");
    set_cursor(&mut executor, block_id, 1);

    let result = executor.execute(Command::InsertText {
        text: ")".to_string(),
    });
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 2);

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "()");
}

#[test]
fn test_insert_text_over_selection_records_insert_text_identity() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "hello");
    set_cursor(&mut executor, block_id, 4);

    if let EditorMode::Edit { char_selection, .. } = &mut executor.editor_mode {
        *char_selection = Some(CharSelection { anchor_offset: 1 });
    }

    let result = executor.execute(Command::InsertText {
        text: "X".to_string(),
    });
    assert!(result.success);

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "hXo");
    assert_eq!(
        executor.last_undo_command(),
        Some(&Command::InsertText {
            text: "X".to_string()
        })
    );

    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "hello"
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "hXo"
    );
}

#[test]
fn test_insert_text_wrap_selection_records_insert_text_identity() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "hello");
    set_cursor(&mut executor, block_id, 4);

    if let EditorMode::Edit { char_selection, .. } = &mut executor.editor_mode {
        *char_selection = Some(CharSelection { anchor_offset: 1 });
    }

    let result = executor.execute(Command::InsertText {
        text: "(".to_string(),
    });
    assert!(result.success);

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "h(ell)o");
    assert_eq!(
        executor.last_undo_command(),
        Some(&Command::InsertText {
            text: "(".to_string()
        })
    );

    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "hello"
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "h(ell)o"
    );
}

#[test]
fn test_delete_backward_removes_auto_paired_pair() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "()");
    set_cursor(&mut executor, block_id, 1);

    let result = executor.execute(Command::DeleteBackward);
    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 0);

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "");
}

// ===== Straight single-quote auto-pairing (spec 191A) =====

/// Types `'` at the cursor marked by `|` in `marked` and returns the text
/// with `|` at the resulting cursor.
fn apostrophe_after_typing(marked: &str) -> String {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    let cursor = marked.find('|').unwrap();
    let text = marked.replacen('|', "", 1);
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, &text);
    set_cursor(&mut executor, block_id, cursor);
    assert!(
        executor
            .execute(Command::InsertText {
                text: "'".to_string()
            })
            .success
    );
    let mut result = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content()
        .to_string();
    result.insert(cursor_byte_offset(&executor), '|');
    result
}

#[test]
fn single_quote_pairs_at_opening_positions() {
    for (marked, expected) in [
        ("|", "'|'"),
        ("a\n|", "a\n'|'"),
        ("a |", "a '|'"),
        ("(|", "('|'"),
        ("[|", "['|'"),
        ("{|", "{'|'"),
    ] {
        assert_eq!(apostrophe_after_typing(marked), expected, "{marked}");
    }
}

#[test]
fn single_quote_stays_single_after_other_characters() {
    for (marked, expected) in [
        ("don|", "don'|"),
        ("&|", "&'|"),
        ("end.|", "end.'|"),
        ("x'|", "x''|"),
    ] {
        assert_eq!(apostrophe_after_typing(marked), expected, "{marked}");
    }
}

#[test]
fn single_quote_skips_over_straight_closer_at_any_position() {
    for (marked, expected) in [("'|'", "''|"), ("don|'t", "don'|t"), ("a |'", "a '|")] {
        assert_eq!(apostrophe_after_typing(marked), expected, "{marked}");
    }
}

#[test]
fn single_quote_backspace_deletes_adjacent_pair() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "a ''");
    set_cursor(&mut executor, block_id, 3);

    assert!(executor.execute(Command::DeleteBackward).success);
    assert_eq!(cursor_byte_offset(&executor), 2);
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "a ");
}

#[test]
fn single_quote_paired_insert_undoes_in_one_step() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    assert!(
        executor
            .execute(Command::InsertText {
                text: "'".to_string()
            })
            .success
    );
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "''"
    );

    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        ""
    );
}

// ===== Typographic quotes (spec 190A) =====

/// Builds an executor with the block text from `marked` (`|` marks the
/// cursor), applies `action` and returns the resulting text with `|` at the
/// cursor.
fn smart_quote_outcome(
    style: SmartQuotes,
    marked: &str,
    action: impl FnOnce(&mut CommandExecutor),
) -> String {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.set_smart_quotes(style);
    let block_id = cursor_block_id(&executor);
    let offset = marked.find('|').expect("cursor marker");
    let text = marked.replacen('|', "", 1);
    executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str(&text);
    set_cursor(&mut executor, block_id, offset);

    action(&mut executor);

    let text = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content()
        .to_string();
    let cursor = cursor_byte_offset(&executor);
    format!("{}|{}", &text[..cursor], &text[cursor..])
}

fn type_quote(executor: &mut CommandExecutor) {
    assert!(
        executor
            .execute(Command::InsertText {
                text: "\"".to_string()
            })
            .success
    );
}

fn quote_after_typing(style: SmartQuotes, marked: &str) -> String {
    smart_quote_outcome(style, marked, type_quote)
}

#[test]
fn smart_quotes_de_follow_spec_examples() {
    let cases = [
        ("Er sagte |", "Er sagte „|“"),
        ("Er sagte „Hallo|“", "Er sagte „Hallo“|"),
        ("Er sagte „Hallo|", "Er sagte „Hallo“|"),
        ("(|)", "(„|“)"),
        ("\"Hallo|\"", "\"Hallo\"|"),
    ];
    for (before, after) in cases {
        assert_eq!(quote_after_typing(SmartQuotes::De, before), after);
    }
}

#[test]
fn smart_quotes_en_follow_spec_examples() {
    let cases = [
        ("Er sagte |", "Er sagte “|”"),
        ("Er sagte “Hallo|”", "Er sagte “Hallo”|"),
        ("Er sagte “Hallo|", "Er sagte “Hallo”|"),
        ("(|)", "(“|”)"),
        ("\"Hallo|\"", "\"Hallo\"|"),
    ];
    for (before, after) in cases {
        assert_eq!(quote_after_typing(SmartQuotes::En, before), after);
    }
}

#[test]
fn smart_quotes_pair_at_every_opening_position() {
    let cases = [
        ("|", "„|“"),
        ("|text", "„|“text"),
        ("a\n|b", "a\n„|“b"),
        ("a |", "a „|“"),
        ("a\t|", "a\t„|“"),
        ("(|", "(„|“"),
        ("[|", "[„|“"),
        ("{|", "{„|“"),
        ("„|", "„„|“"),
    ];
    for (before, after) in cases {
        assert_eq!(quote_after_typing(SmartQuotes::De, before), after);
    }
}

#[test]
fn smart_quotes_closer_alone_after_non_opening_character() {
    let cases = [
        ("Hallo|", "Hallo“|"),
        ("a)|", "a)“|"),
        ("„Hallo“|", "„Hallo““|"),
    ];
    for (before, after) in cases {
        assert_eq!(quote_after_typing(SmartQuotes::De, before), after);
    }
    assert_eq!(quote_after_typing(SmartQuotes::En, "Hallo|"), "Hallo”|");
}

#[test]
fn smart_quotes_skip_over_closer_before_other_text() {
    assert_eq!(quote_after_typing(SmartQuotes::De, "„a|“ b"), "„a“| b");
    assert_eq!(quote_after_typing(SmartQuotes::En, "“a|” b"), "“a”| b");
}

#[test]
fn smart_quotes_other_style_closer_does_not_skip() {
    // `“` is the German closer but the English opener.
    assert_eq!(quote_after_typing(SmartQuotes::En, "a|“"), "a”|“");
}

#[test]
fn smart_quotes_typed_quote_records_typed_text_and_skip_is_not_replacement() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.set_smart_quotes(SmartQuotes::De);
    let block_id = cursor_block_id(&executor);

    type_quote(&mut executor);
    assert_eq!(
        executor.last_undo_command(),
        Some(&Command::InsertText {
            text: "\"".to_string()
        })
    );
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "„“"
    );

    type_quote(&mut executor);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "„“"
    );
    assert_eq!(cursor_byte_offset(&executor), "„“".len());
}

#[test]
fn smart_quotes_backspace_deletes_adjacent_pair() {
    let backspace = |executor: &mut CommandExecutor| {
        assert!(executor.execute(Command::DeleteBackward).success);
    };
    assert_eq!(
        smart_quote_outcome(SmartQuotes::De, "a „|“ b", backspace),
        "a | b"
    );
    assert_eq!(
        smart_quote_outcome(SmartQuotes::En, "a “|” b", backspace),
        "a | b"
    );
    // Straight pair still deletes as a pair.
    assert_eq!(
        smart_quote_outcome(SmartQuotes::De, "a \"|\" b", backspace),
        "a | b"
    );
    // Only the active style's pair counts.
    assert_eq!(
        smart_quote_outcome(SmartQuotes::En, "a „|“ b", backspace),
        "a |“ b"
    );
    // Not adjacent: deletes one character.
    assert_eq!(
        smart_quote_outcome(SmartQuotes::De, "„x|“", backspace),
        "„|“"
    );
}

#[test]
fn smart_quotes_off_keeps_straight_quote_behaviour() {
    let backspace = |executor: &mut CommandExecutor| {
        assert!(executor.execute(Command::DeleteBackward).success);
    };
    // Backspace between `„` and `“` deletes one character only.
    assert_eq!(
        smart_quote_outcome(SmartQuotes::Off, "a „|“ b", backspace),
        "a |“ b"
    );
    // `"` before `“` inserts a pair instead of skipping.
    assert_eq!(quote_after_typing(SmartQuotes::Off, "a |“"), "a \"|\"“");
    assert_eq!(quote_after_typing(SmartQuotes::Off, "a |"), "a \"|\"");
    assert_eq!(quote_after_typing(SmartQuotes::Off, "\"a|\""), "\"a\"|");
}

// ===== Typographic single quotes (spec 191B) =====

fn type_single_quote(executor: &mut CommandExecutor) {
    assert!(
        executor
            .execute(Command::InsertText {
                text: "'".to_string()
            })
            .success
    );
}

fn single_after_typing(style: SmartQuotes, marked: &str) -> String {
    smart_quote_outcome(style, marked, type_single_quote)
}

#[test]
fn smart_single_quotes_de_follow_spec_examples() {
    let cases = [
        ("Er sagte |", "Er sagte ‚|‘"),
        ("„Er sagte |“", "„Er sagte ‚|‘“"),
        ("‚Hallo|‘", "‚Hallo‘|"),
        ("'Hallo|'", "'Hallo'|"),
        ("Wie geht|", "Wie geht’|"),
        ("„Wie geht|“", "„Wie geht’|“"),
        ("‚Hallo|", "‚Hallo‘|"),
        // §3.5: the quotation is open on the logical line only.
        ("‚Hallo\nWie geht|", "‚Hallo\nWie geht’|"),
        ("‚a‘ und b|", "‚a‘ und b’|"),
        ("‚a ‚b‘ c|", "‚a ‚b‘ c‘|"),
    ];
    for (before, after) in cases {
        assert_eq!(single_after_typing(SmartQuotes::De, before), after);
    }
}

#[test]
fn smart_single_quotes_en_follow_spec_examples() {
    let cases = [
        ("Er sagte |", "Er sagte ‘|’"),
        ("“Er sagte |”", "“Er sagte ‘|’”"),
        ("‘Hallo|’", "‘Hallo’|"),
        ("'Hallo|'", "'Hallo'|"),
        ("Wie geht|", "Wie geht’|"),
        ("“Wie geht|”", "“Wie geht’|”"),
        ("‘Hallo|", "‘Hallo’|"),
    ];
    for (before, after) in cases {
        assert_eq!(single_after_typing(SmartQuotes::En, before), after);
    }
}

#[test]
fn smart_single_quotes_pair_at_every_opening_position() {
    let cases = [
        ("|", "‚|‘"),
        ("a\n|b", "a\n‚|‘b"),
        ("a |", "a ‚|‘"),
        ("(|", "(‚|‘"),
        ("[|", "[‚|‘"),
        ("{|", "{‚|‘"),
        // After an opener of either kind.
        ("„|“", "„‚|‘“"),
        ("‚|", "‚‚|‘"),
    ];
    for (before, after) in cases {
        assert_eq!(single_after_typing(SmartQuotes::De, before), after);
    }
    assert_eq!(single_after_typing(SmartQuotes::En, "“|”"), "“‘|’”");
}

#[test]
fn smart_double_quote_opens_pair_after_single_opener() {
    assert_eq!(quote_after_typing(SmartQuotes::De, "‚|‘"), "‚„|“‘");
    assert_eq!(quote_after_typing(SmartQuotes::En, "‘|’"), "‘“|”’");
    // After a closer it is a closer.
    assert_eq!(quote_after_typing(SmartQuotes::De, "‚a‘|"), "‚a‘“|");
}

#[test]
fn smart_single_quote_does_not_skip_other_style_closer() {
    // `’` is the English closer but the German apostrophe.
    assert_eq!(single_after_typing(SmartQuotes::De, "a|’"), "a’|’");
    assert_eq!(single_after_typing(SmartQuotes::En, "‘a|’"), "‘a’|");
}

#[test]
fn smart_single_quote_off_keeps_straight_behaviour() {
    assert_eq!(single_after_typing(SmartQuotes::Off, "a |"), "a '|'");
    assert_eq!(single_after_typing(SmartQuotes::Off, "geht|"), "geht'|");
    assert_eq!(single_after_typing(SmartQuotes::Off, "a |‚"), "a '|'‚");
}

#[test]
fn smart_single_quotes_backspace_deletes_adjacent_pair() {
    let backspace = |executor: &mut CommandExecutor| {
        assert!(executor.execute(Command::DeleteBackward).success);
    };
    assert_eq!(
        smart_quote_outcome(SmartQuotes::De, "a ‚|‘ b", backspace),
        "a | b"
    );
    assert_eq!(
        smart_quote_outcome(SmartQuotes::En, "a ‘|’ b", backspace),
        "a | b"
    );
    // Only the active style's pair counts.
    assert_eq!(
        smart_quote_outcome(SmartQuotes::En, "a ‚|‘ b", backspace),
        "a |‘ b"
    );
    // Not adjacent: deletes one character.
    assert_eq!(
        smart_quote_outcome(SmartQuotes::De, "‚x|‘", backspace),
        "‚|‘"
    );
    assert_eq!(
        smart_quote_outcome(SmartQuotes::Off, "a ‚|‘ b", backspace),
        "a |‘ b"
    );
}

#[test]
fn smart_single_quotes_nested_pairs_both_ways() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.set_smart_quotes(SmartQuotes::De);
    let block_id = cursor_block_id(&executor);
    type_quote(&mut executor);
    type_single_quote(&mut executor);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "„‚‘“"
    );
    type_quote(&mut executor);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "„‚„“‘“"
    );
}

#[test]
fn smart_single_quotes_stay_straight_in_excluded_contexts() {
    let cases = [
        ("`a |b`", "`a '|'b`"),
        ("`a|b`", "`a'|b`"),
        ("```\nx |\n```", "```\nx '|'\n```"),
        ("{{video |}}", "{{video '|'}}"),
        ("key:: |", "key:: '|'"),
        ("[[a |]]", "[[a '|']]"),
        ("[a](http://x |)", "[a](http://x '|')"),
    ];
    for (marked, expected) in cases {
        for style in [SmartQuotes::Off, SmartQuotes::De, SmartQuotes::En] {
            assert_eq!(
                single_after_typing(style, marked),
                expected,
                "style {style:?}, before {marked:?}"
            );
        }
    }
}

// ===== Typographic quotes: excluded contexts (spec 190B) =====

/// In an excluded context, `"` yields the straight `spec/20` §4.7 result for
/// every style, including `"off"`.
fn assert_quote_stays_straight(marked: &str, expected: &str) {
    for style in [SmartQuotes::Off, SmartQuotes::De, SmartQuotes::En] {
        assert_eq!(
            quote_after_typing(style, marked),
            expected,
            "style {style:?}, before {marked:?}"
        );
    }
}

fn assert_quote_stays_straight_all(cases: &[(&str, &str)]) {
    for (marked, expected) in cases {
        assert_quote_stays_straight(marked, expected);
    }
}

#[test]
fn smart_quotes_stay_straight_in_inline_code() {
    assert_quote_stays_straight_all(&[
        ("`a|b`", "`a\"|\"b`"),
        // Between two adjacent backticks, as after typing a backtick pair.
        ("`|`", "`\"|\"`"),
        // Skip over a straight quote, as in §4.7.
        ("`a|\"`", "`a\"|`"),
        ("text `code |` text", "text `code \"|\"` text"),
    ]);
}

#[test]
fn smart_quotes_replace_again_around_inline_code() {
    let cases = [
        ("`a`|", "`a`“|"),
        ("x |`a`", "x „|“`a`"),
        ("`a` |", "`a` „|“"),
        // An unclosed backtick opens no span.
        ("`a|", "`a“|"),
    ];
    for (before, after) in cases {
        assert_eq!(quote_after_typing(SmartQuotes::De, before), after);
    }
}

#[test]
fn smart_quotes_stay_straight_in_code_blocks() {
    assert_quote_stays_straight_all(&[
        ("```\nx|\n```", "```\nx\"|\"\n```"),
        ("```rust\n|\n```", "```rust\n\"|\"\n```"),
        ("Text\n```\nx|\n```\nafter", "Text\n```\nx\"|\"\n```\nafter"),
        // Up to and including the closing fence line.
        ("```\nx\n```|", "```\nx\n```\"|\""),
        ("```\nx\n|```", "```\nx\n\"|\"```"),
        // Unclosed fence runs to the block end.
        ("```\nx|", "```\nx\"|\""),
        ("```rust\n|", "```rust\n\"|\""),
        ("```\nx\ny\n|\nz", "```\nx\ny\n\"|\"\nz"),
        // Mermaid blocks are fenced blocks.
        ("```mermaid\nA --> B|", "```mermaid\nA --> B\"|\""),
        ("  ```\n  x|", "  ```\n  x\"|\""),
        // A second snippet in the same block.
        (
            "```\na\n```\ntext\n```\nb|",
            "```\na\n```\ntext\n```\nb\"|\"",
        ),
    ]);
}

#[test]
fn smart_quotes_replace_again_around_code_blocks() {
    let cases = [
        // The opening fence line itself is not excluded.
        ("```rust|", "```rust“|"),
        ("Text |\n```\nx\n```", "Text „|“\n```\nx\n```"),
        ("```\nx\n```\n|", "```\nx\n```\n„|“"),
        ("```\nx\n```\nafter |", "```\nx\n```\nafter „|“"),
    ];
    for (before, after) in cases {
        assert_eq!(quote_after_typing(SmartQuotes::De, before), after);
    }
}

#[test]
fn smart_quotes_stay_straight_in_macros_and_queries() {
    assert_quote_stays_straight_all(&[
        // A block whose text starts with `{{` is excluded as a whole.
        ("{{video |}}", "{{video \"|\"}}"),
        (
            "{{query\nFROM pages\nWHERE a HAS |\n}}",
            "{{query\nFROM pages\nWHERE a HAS \"|\"\n}}",
        ),
        ("{{query\nWHERE a = |", "{{query\nWHERE a = \"|\""),
        ("{{a}} b |", "{{a}} b \"|\""),
        ("|{{a}}", "\"|\"{{a}}"),
        // Inside `{{ }}` or after an unclosed `{{` on the logical line.
        ("a {{b |}} c", "a {{b \"|\"}} c"),
        ("a {{|}}", "a {{\"|\"}}"),
        ("a {{b|}}", "a {{b\"|\"}}"),
        ("a {{b |", "a {{b \"|\""),
        ("x\na {{b |\ny", "x\na {{b \"|\"\ny"),
    ]);
}

#[test]
fn smart_quotes_replace_again_around_macros() {
    let cases = [
        ("a {{b}} |", "a {{b}} „|“"),
        ("a {{b}}|", "a {{b}}“|"),
        // Before `{{`.
        ("a |{{b}}", "a „|“{{b}}"),
        // An unclosed `{{` does not reach the next logical line.
        ("a {{b\nc |", "a {{b\nc „|“"),
    ];
    for (before, after) in cases {
        assert_eq!(quote_after_typing(SmartQuotes::De, before), after);
    }
}

#[test]
fn smart_quotes_stay_straight_on_property_lines() {
    assert_quote_stays_straight_all(&[
        ("key:: |", "key:: \"|\""),
        ("key::|", "key::\"|\""),
        ("text\nkey:: v|", "text\nkey:: v\"|\""),
        ("text\n  key:: v|\nmore", "text\n  key:: v\"|\"\nmore"),
        ("ke|y:: v", "ke\"|\"y:: v"),
        ("a\nid:: |\nb", "a\nid:: \"|\"\nb"),
    ]);
}

#[test]
fn smart_quotes_replace_again_outside_property_lines() {
    let cases = [
        ("key:: v\n|", "key:: v\n„|“"),
        ("key:: v\nafter |", "key:: v\nafter „|“"),
        // The key is a run of non-whitespace characters.
        ("a key:: |", "a key:: „|“"),
        ("key :: |", "key :: „|“"),
        ("::x |", "::x „|“"),
        // `::` must be followed by a space or the line end (`spec/95` §3.1).
        ("std::vec::Vec is |", "std::vec::Vec is „|“"),
        ("key::|x", "key::“|x"),
    ];
    for (before, after) in cases {
        assert_eq!(quote_after_typing(SmartQuotes::De, before), after);
    }
}

#[test]
fn smart_quotes_stay_straight_in_page_links() {
    assert_quote_stays_straight_all(&[
        ("[[a|]]", "[[a\"|\"]]"),
        ("[[|]]", "[[\"|\"]]"),
        ("see [[Page |]] now", "see [[Page \"|\"]] now"),
        // Unclosed `[[` on the logical line.
        ("[[a|", "[[a\"|\""),
        ("x\nsee [[a |\ny", "x\nsee [[a \"|\"\ny"),
    ]);
}

#[test]
fn smart_quotes_replace_again_around_page_links() {
    let cases = [
        ("[[a]] |", "[[a]] „|“"),
        ("[[a]]|", "[[a]]“|"),
        ("see |[[a]]", "see „|“[[a]]"),
        // An unclosed `[[` does not reach the next logical line.
        ("see [[a\nb |", "see [[a\nb „|“"),
    ];
    for (before, after) in cases {
        assert_eq!(quote_after_typing(SmartQuotes::De, before), after);
    }
}

#[test]
fn smart_quotes_stay_straight_in_markdown_link_destinations() {
    assert_quote_stays_straight_all(&[
        ("[a](http://x|)", "[a](http://x\"|\")"),
        ("[a](|)", "[a](\"|\")"),
        // Optional title: opening and closing quote stay straight.
        ("[a](http://x |)", "[a](http://x \"|\")"),
        ("[a](http://x \"t|\")", "[a](http://x \"t\"|)"),
        // Angle-bracket destination.
        ("[a](<http://x y|>)", "[a](<http://x y\"|\">)"),
        // Image.
        ("![alt](p.png|)", "![alt](p.png\"|\")"),
        // Page link and block reference destinations.
        ("[a]([[P|]])", "[a]([[P\"|\"]])"),
        ("[a](((id|)))", "[a](((id\"|\")))"),
        // Nested brackets in the label and parentheses in the destination.
        ("[a [b] c](http://x/(1)|)", "[a [b] c](http://x/(1)\"|\")"),
        ("see [a](x|) and [b](y)", "see [a](x\"|\") and [b](y)"),
    ]);
}

#[test]
fn smart_quotes_replace_again_around_markdown_links() {
    let cases = [
        // The label `[…]` is not excluded.
        ("[a|](x)", "[a“|](x)"),
        ("[|a](x)", "[„|“a](x)"),
        ("[a |](x)", "[a „|“](x)"),
        ("[a](x)|", "[a](x)“|"),
        ("[a](x) |", "[a](x) „|“"),
        ("![alt](p.png) |", "![alt](p.png) „|“"),
        // `](` without an opening `[` or without a closing `)` is no link.
        ("a](x |)", "a](x „|“)"),
        ("[a](x |", "[a](x „|“"),
        ("[a](<x y |)", "[a](<x y „|“)"),
    ];
    for (before, after) in cases {
        assert_eq!(quote_after_typing(SmartQuotes::De, before), after);
    }
}

#[test]
fn smart_quotes_apply_in_headings_quote_blocks_and_tasks() {
    let cases = [
        ("# Title |", "# Title „|“"),
        ("## Title „a|“", "## Title „a“|"),
        ("> quote |", "> quote „|“"),
        ("> quote\n> more |", "> quote\n> more „|“"),
        ("TODO write |", "TODO write „|“"),
        ("DONE write|", "DONE write“|"),
    ];
    for (before, after) in cases {
        assert_eq!(quote_after_typing(SmartQuotes::De, before), after);
    }
}

#[test]
fn smart_quotes_wrap_selection_straight_in_excluded_context() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.set_smart_quotes(SmartQuotes::De);
    let block_id = cursor_block_id(&executor);
    executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str("`abc`");
    set_cursor(&mut executor, block_id, 4);
    if let EditorMode::Edit { char_selection, .. } = &mut executor.editor_mode {
        *char_selection = Some(CharSelection { anchor_offset: 1 });
    }

    type_quote(&mut executor);

    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "`\"abc\"`"
    );
    assert_eq!(cursor_byte_offset(&executor), 5);
}

#[test]
fn test_insert_page_link_reuses_existing_closing_brackets() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "[[]]");
    set_cursor(&mut executor, block_id, 2);
    executor.page_link_autocomplete = Some(PageLinkAutocompleteState {
        block_id,
        start_offset: 0,
        query: "".to_string(),
    });

    let result = executor.execute(Command::InsertPageLink {
        title: "Alpha".to_string(),
    });
    assert!(result.success);

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "[[Alpha]]");
    assert_eq!(cursor_byte_offset(&executor), "[[Alpha]]".len());
}

#[test]
fn test_insert_page_link_inserts_closing_when_missing() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "[[Al");
    set_cursor(&mut executor, block_id, 4);
    executor.page_link_autocomplete = Some(PageLinkAutocompleteState {
        block_id,
        start_offset: 0,
        query: "Al".to_string(),
    });

    let result = executor.execute(Command::InsertPageLink {
        title: "Alpha".to_string(),
    });
    assert!(result.success);

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "[[Alpha]]");
    assert_eq!(cursor_byte_offset(&executor), "[[Alpha]]".len());
}

#[test]
fn test_insert_tag_autocomplete_replaces_query_only() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "#Al");
    set_cursor(&mut executor, block_id, "#Al".len());
    executor.tag_autocomplete = Some(TagAutocompleteState {
        block_id,
        start_offset: 0,
        query: "Al".to_string(),
    });

    let result = executor.execute(Command::InsertTagAutocomplete {
        tag: "Alpha".to_string(),
    });
    assert!(result.success);

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "#Alpha");
    assert_eq!(cursor_byte_offset(&executor), "#Alpha".len());
}

#[test]
fn test_insert_tag_autocomplete_preserves_following_text() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "#novel rest");
    set_cursor(&mut executor, block_id, "#novel".len());
    executor.tag_autocomplete = Some(TagAutocompleteState {
        block_id,
        start_offset: 0,
        query: "novel".to_string(),
    });

    let result = executor.execute(Command::InsertTagAutocomplete {
        tag: "novel".to_string(),
    });
    assert!(result.success);

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "#novel rest");
    assert_eq!(cursor_byte_offset(&executor), "#novel".len());
}

#[test]
fn test_insert_property_autocomplete_replaces_property_key_and_adds_delimiter() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = crate::core::document::PageKey::from_name("Props");
    executor.document.get_or_create_page("Props".to_string());
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(page_key.clone());
    let property_id = executor
        .document
        .add_property_block(&page_key, "sta")
        .unwrap();
    set_cursor(&mut executor, property_id, 3);
    executor.property_autocomplete = Some(PropertyAutocompleteState {
        block_id: property_id,
        kind: PropertyAutocompleteKind::Key,
        replace_start: 0,
        replace_end: 3,
        query: "sta".to_string(),
        property_key: None,
        prefix: false,
    });

    let result = executor.execute(Command::InsertPropertyAutocomplete {
        replacement: "status:: ".to_string(),
    });
    assert!(result.success);

    let block = executor.document.get_block(&property_id).unwrap();
    assert_eq!(block.text_content(), "status:: ");
    assert_eq!(cursor_byte_offset(&executor), "status:: ".len());
}

#[test]
fn test_insert_property_autocomplete_replaces_only_active_value_segment() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = crate::core::document::PageKey::from_name("Props");
    executor.document.get_or_create_page("Props".to_string());
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(page_key.clone());
    let property_id = executor
        .document
        .add_property_block(&page_key, "tags:: alpha, pro")
        .unwrap();
    set_cursor(&mut executor, property_id, "tags:: alpha, pro".len());
    executor.property_autocomplete = Some(PropertyAutocompleteState {
        block_id: property_id,
        kind: PropertyAutocompleteKind::Value,
        replace_start: "tags:: alpha, ".len(),
        replace_end: "tags:: alpha, pro".len(),
        query: "pro".to_string(),
        property_key: Some("tags".to_string()),
        prefix: false,
    });

    let result = executor.execute(Command::InsertPropertyAutocomplete {
        replacement: "project".to_string(),
    });
    assert!(result.success);

    let block = executor.document.get_block(&property_id).unwrap();
    assert_eq!(block.text_content(), "tags:: alpha, project");
    assert_eq!(cursor_byte_offset(&executor), "tags:: alpha, project".len());
}

#[test]
fn prefix_property_autocomplete_replaces_prefix_and_supports_undo_redo() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = crate::core::document::PageKey::from_name("Props");
    executor.document.get_or_create_page("Props".to_string());
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(page_key.clone());
    let property_id = executor
        .document
        .add_property_block(&page_key, "::sta")
        .unwrap();
    set_cursor(&mut executor, property_id, "::sta".len());
    executor.property_autocomplete = Some(PropertyAutocompleteState {
        block_id: property_id,
        kind: PropertyAutocompleteKind::Key,
        replace_start: 0,
        replace_end: "::sta".len(),
        query: "sta".to_string(),
        property_key: None,
        prefix: true,
    });

    assert!(
        executor
            .execute(Command::InsertPropertyAutocomplete {
                replacement: "status:: ".to_string(),
            })
            .success
    );
    assert_eq!(
        executor
            .document
            .get_block(&property_id)
            .unwrap()
            .text_content(),
        "status:: "
    );
    assert_eq!(cursor_byte_offset(&executor), "status:: ".len());
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&property_id)
            .unwrap()
            .text_content(),
        "::sta"
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor
            .document
            .get_block(&property_id)
            .unwrap()
            .text_content(),
        "status:: "
    );
}

#[test]
fn prefix_property_autocomplete_rejects_stale_state() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let page_key = crate::core::document::PageKey::from_name("Props");
    executor.document.get_or_create_page("Props".to_string());
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(page_key.clone());
    let property_id = executor
        .document
        .add_property_block(&page_key, "::sta")
        .unwrap();
    set_cursor(&mut executor, property_id, "::sta".len());
    executor.refresh_property_autocomplete();
    executor.document.get_block_mut(&property_id).unwrap().text =
        crate::core::text::TextBuffer::from_str("ordinary text");
    let result = executor.execute(Command::InsertPropertyAutocomplete {
        replacement: "status:: ".to_string(),
    });
    assert!(!result.success);
    assert_eq!(
        executor
            .document
            .get_block(&property_id)
            .unwrap()
            .text_content(),
        "ordinary text"
    );
}

#[test]
fn prefix_autocomplete_rejects_ineligible_sources_without_mutation() {
    #[derive(Clone, Copy)]
    enum Ineligibility {
        WrongBlockType,
        JournalPage,
        DifferentActivePage,
        ReadOnlyView,
    }

    for reason in [
        Ineligibility::WrongBlockType,
        Ineligibility::JournalPage,
        Ineligibility::DifferentActivePage,
        Ineligibility::ReadOnlyView,
    ] {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let page_key = crate::core::document::PageKey::from_name("Props");
        executor.document.get_or_create_page("Props".to_string());
        executor.view_mode = crate::core::view_mode::ViewMode::single_page(page_key.clone());
        let block = executor
            .document
            .add_property_block(&page_key, "::sta")
            .unwrap();
        set_cursor(&mut executor, block, "::sta".len());
        executor.property_autocomplete = Some(PropertyAutocompleteState {
            block_id: block,
            kind: PropertyAutocompleteKind::Key,
            replace_start: 0,
            replace_end: "::sta".len(),
            query: "sta".into(),
            property_key: None,
            prefix: true,
        });
        let original_state = executor.property_autocomplete.clone().unwrap();
        let original_text = executor.document.get_block(&block).unwrap().text_content();

        match reason {
            Ineligibility::WrongBlockType => {
                executor.document.get_block_mut(&block).unwrap().block_type =
                    crate::core::document::BlockType::Normal;
            }
            Ineligibility::JournalPage => {
                executor.document.get_page_mut(&page_key).unwrap().origin =
                    crate::core::document::PageOrigin::LocalJournal;
            }
            Ineligibility::DifferentActivePage => {
                executor.view_mode = crate::core::view_mode::ViewMode::single_page(
                    crate::core::document::PageKey::from_name("Other"),
                );
            }
            Ineligibility::ReadOnlyView => {
                executor.view_mode = crate::core::view_mode::ViewMode::TasksOverview {
                    page_title: "Tasks".into(),
                };
            }
        }

        let undo_count = executor.undo_stack_len();
        let result = executor.execute(Command::InsertPropertyAutocomplete {
            replacement: "status:: ".into(),
        });
        assert!(!result.success);
        assert_eq!(
            executor.document.get_block(&block).unwrap().text_content(),
            original_text
        );
        assert_eq!(executor.undo_stack_len(), undo_count);
        assert_eq!(
            executor.property_autocomplete.as_ref(),
            Some(&original_state)
        );
    }
}

#[test]
fn test_insert_text_advances_cursor() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    executor.execute(Command::InsertText {
        text: "a".to_string(),
    });
    assert_eq!(cursor_byte_offset(&executor), 1);

    executor.execute(Command::InsertText {
        text: "b".to_string(),
    });
    assert_eq!(cursor_byte_offset(&executor), 2);

    executor.execute(Command::InsertText {
        text: "c".to_string(),
    });
    assert_eq!(cursor_byte_offset(&executor), 3);

    let block = executor
        .document
        .get_block(&cursor_block_id(&executor))
        .unwrap();
    assert_eq!(block.text_content(), "abc");
}

#[test]
fn test_coalesced_insert_text_undo_restores_pre_typing_state() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    executor.execute(Command::InsertText {
        text: "a".to_string(),
    });
    executor.execute(Command::InsertText {
        text: "b".to_string(),
    });
    executor.execute(Command::InsertText {
        text: "c".to_string(),
    });

    assert_eq!(executor.undo_stack_len(), 1);

    let undo_result = executor.execute(Command::Undo);
    assert!(undo_result.success);

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "");
    assert_eq!(cursor_byte_offset(&executor), 0);
    assert!(matches!(executor.editor_mode(), EditorMode::Edit { .. }));
}

#[test]
fn test_coalesced_insert_text_redo_restores_full_typed_text() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    executor.execute(Command::InsertText {
        text: "a".to_string(),
    });
    executor.execute(Command::InsertText {
        text: "b".to_string(),
    });
    executor.execute(Command::InsertText {
        text: "c".to_string(),
    });

    let undo_result = executor.execute(Command::Undo);
    assert!(undo_result.success);

    let redo_result = executor.execute(Command::Redo);
    assert!(redo_result.success);

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "abc");
    assert_eq!(cursor_byte_offset(&executor), 3);
    assert!(matches!(executor.editor_mode(), EditorMode::Edit { .. }));
}

#[test]
fn test_insert_text_unicode() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    // Insert emoji
    let result = executor.execute(Command::InsertText {
        text: "👍".to_string(),
    });

    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 4); // Emoji is 4 bytes

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "👍");
}

#[test]
fn test_insert_text_records_transaction() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    assert_eq!(executor.undo_stack_len(), 0);

    executor.execute(Command::InsertText {
        text: "test".to_string(),
    });

    assert_eq!(executor.undo_stack_len(), 1);
    assert!(executor.can_undo());
}

#[test]
fn test_insert_text_invalidates_block() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    let result = executor.execute(Command::InsertText {
        text: "test".to_string(),
    });

    assert!(result.success);
    assert!(!result.invalidations.invalidations.is_empty());

    // Check that the block is invalidated
    let has_block_invalidation = result
        .invalidations
        .invalidations
        .iter()
        .any(|inv| matches!(inv, Invalidation::Block(id) if *id == block_id));
    assert!(has_block_invalidation);
}

#[test]
fn test_delete_backward_basic() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    // Insert some text first
    executor.execute(Command::InsertText {
        text: "hello".to_string(),
    });
    assert_eq!(cursor_byte_offset(&executor), 5);

    // Delete backward
    let result = executor.execute(Command::DeleteBackward);

    assert!(result.success);
    assert_eq!(cursor_byte_offset(&executor), 4); // Cursor moved back

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "hell");
}

#[test]
fn test_delete_backward_multiple() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    executor.execute(Command::InsertText {
        text: "abc".to_string(),
    });

    executor.execute(Command::DeleteBackward);
    executor.execute(Command::DeleteBackward);

    assert_eq!(cursor_byte_offset(&executor), 1);

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "a");
}

#[test]
fn test_delete_backward_at_start_no_previous_fails() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Cursor is at start (offset 0) of the only block (no previous sibling)
    assert_eq!(cursor_byte_offset(&executor), 0);

    // Delete backward should fail (no previous block to merge with)
    let result = executor.execute(Command::DeleteBackward);

    assert!(!result.success);
}

#[test]
fn test_delete_backward_grapheme_aware() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    // Insert emoji (4 bytes)
    executor.execute(Command::InsertText {
        text: "👍".to_string(),
    });
    assert_eq!(cursor_byte_offset(&executor), 4);

    // Delete backward should delete entire emoji
    executor.execute(Command::DeleteBackward);

    assert_eq!(cursor_byte_offset(&executor), 0);

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "");
}

#[test]
fn test_delete_backward_records_transaction() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    executor.execute(Command::InsertText {
        text: "test".to_string(),
    });
    let undo_count = executor.undo_stack_len();

    executor.execute(Command::DeleteBackward);

    assert_eq!(executor.undo_stack_len(), undo_count + 1);
    assert!(executor.can_undo());
}

#[test]
fn test_insert_and_delete_undo() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    // Insert text
    executor.execute(Command::InsertText {
        text: "hello".to_string(),
    });
    assert_eq!(cursor_byte_offset(&executor), 5);

    // Undo insert
    executor.execute(Command::Undo);

    assert_eq!(cursor_byte_offset(&executor), 0);
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "");
}

#[test]
fn test_delete_backward_undo() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    // Insert and delete
    executor.execute(Command::InsertText {
        text: "hello".to_string(),
    });
    executor.execute(Command::DeleteBackward);

    assert_eq!(cursor_byte_offset(&executor), 4);
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "hell");

    // Undo delete
    executor.execute(Command::Undo);

    assert_eq!(cursor_byte_offset(&executor), 5);
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "hello");
}

#[test]
fn test_insert_delete_redo() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let block_id = cursor_block_id(&executor);

    // Insert, undo, redo
    executor.execute(Command::InsertText {
        text: "test".to_string(),
    });
    executor.execute(Command::Undo);
    executor.execute(Command::Redo);

    assert_eq!(cursor_byte_offset(&executor), 4);
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "test");
}
