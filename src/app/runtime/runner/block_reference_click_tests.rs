// Clicks on blocks that show resolved block references
// (`spec/20-editor-interaction.md` §10.3).

use super::code_block_click_tests::{Fixture, WIDTH, find, fixture};
use crate::core::document::BlockId;

/// A block with `source`, where each `{}` references the next of `targets`;
/// `None` references a block that does not exist.
fn referencing(source: &str, targets: &[Option<&str>]) -> (Fixture, String) {
    let mut fixture = fixture("", false, true, true);
    let mut parts = source.split("{}");
    let mut text = parts.next().unwrap().to_string();
    for (target, part) in targets.iter().zip(parts) {
        let id = match target {
            Some(target) => fixture.executor.document.create_block_with_text(target),
            None => BlockId::new(),
        };
        text.push_str(&format!("(({id})){part}"));
    }
    fixture
        .executor
        .document
        .get_block_mut(&fixture.code)
        .unwrap()
        .insert_text(0, &text);
    (fixture, text)
}

/// Byte range of the `index`th reference in `text`.
fn reference(text: &str, index: usize) -> (usize, usize) {
    let (start, _) = text.match_indices("((").nth(index).unwrap();
    (start, start + text[start..].find("))").unwrap() + 2)
}

/// Click `column` cells behind the start of the painted `needle`.
fn click_at(fixture: &mut Fixture, needle: &str, column: u16) -> usize {
    let buffer = fixture.render_unfocused();
    let (x, y) = find(&buffer, needle);
    fixture.click(x + column, y);
    let (block, offset) = fixture.cursor();
    assert_eq!(block, fixture.code);
    offset
}

fn click_right_of(fixture: &mut Fixture, needle: &str) -> usize {
    let buffer = fixture.render_unfocused();
    let (_, y) = find(&buffer, needle);
    fixture.click(WIDTH - 1, y);
    fixture.cursor().1
}

fn assert_clicks_on_text(fixture: &mut Fixture, needles: &[&str]) {
    for needle in needles {
        let buffer = fixture.render_unfocused();
        fixture.assert_click_on(&buffer, needle);
    }
}

#[test]
fn clicks_around_a_longer_reference_hit_the_clicked_character() {
    let target = "a considerably longer referenced first line";
    let (mut fixture, text) = referencing("vor {} nach", &[Some(target)]);
    // The displayed text is longer than `((id))`.
    assert!(target.len() > 40);
    assert_clicks_on_text(&mut fixture, &["vor", "nach", "ach"]);
    for needle in ["a consid", "longer", "line"] {
        assert_eq!(
            click_at(&mut fixture, needle, 0),
            reference(&text, 0).0,
            "{needle}"
        );
    }
    assert_eq!(click_right_of(&mut fixture, "nach"), text.len());
}

#[test]
fn clicks_around_shorter_references_hit_the_clicked_character() {
    let (mut fixture, text) = referencing("eins {} zwei {} drei", &[Some("ab"), Some("cd")]);
    assert_clicks_on_text(&mut fixture, &["eins", "zwei", "ei ", "drei"]);
    for (needle, index) in [("ab", 0), ("cd", 1)] {
        for column in [0, 1] {
            assert_eq!(
                click_at(&mut fixture, needle, column),
                reference(&text, index).0
            );
        }
    }
    assert_eq!(click_right_of(&mut fixture, "drei"), text.len());
}

#[test]
fn a_click_right_of_a_trailing_reference_lands_behind_it() {
    // Each needle lies on the last visual line of the reference.
    for (target, needle) in [
        ("ab", "vor"),
        ("a considerably longer referenced line that wraps", "wraps"),
        ("", "vor"),
    ] {
        let (mut fixture, text) = referencing("vor {}", &[Some(target)]);
        assert_eq!(
            click_right_of(&mut fixture, needle),
            text.len(),
            "{target:?}"
        );
    }
}

#[test]
fn clicks_behind_an_empty_reference_hit_the_clicked_character() {
    let (mut fixture, _) = referencing("vor{}nach", &[Some("")]);
    assert_clicks_on_text(&mut fixture, &["vor", "nach", "ach"]);
}

#[test]
fn clicks_around_a_missing_block_and_visible_markers() {
    let (mut fixture, text) = referencing("vor {} nach", &[None]);
    assert_clicks_on_text(&mut fixture, &["vor", "nach"]);
    assert_eq!(
        click_at(&mut fixture, "not found", 0),
        reference(&text, 0).0
    );

    for markers in [true, false] {
        let (mut fixture, text) = referencing("vor {} nach", &[Some("ziel")]);
        fixture.config.visual.links.markers.block_ref = markers;
        assert_clicks_on_text(&mut fixture, &["vor", "nach"]);
        let shown = if markers { "((ziel))" } else { "ziel" };
        for column in 0..shown.len() as u16 {
            assert_eq!(click_at(&mut fixture, shown, column), reference(&text, 0).0);
        }
    }
}

#[test]
fn clicks_with_wide_and_multi_byte_characters() {
    let (mut fixture, text) = referencing("Über 漢 {} ＡＢ Zeile", &[Some("ü字ö")]);
    assert_clicks_on_text(&mut fixture, &["ber", "漢", "Ｂ", "Zeile"]);
    // Both cells of the wide character in the middle of the reference.
    for column in [0, 1] {
        assert_eq!(click_at(&mut fixture, "字", column), reference(&text, 0).0);
    }
}

#[test]
fn clicks_on_wrapped_rows_around_a_reference() {
    let target = "Anfang dann viele Wörter die sicher umbrochen werden bis zum Ende";
    let (mut fixture, text) = referencing("davor {} dahinter und {}", &[Some(target), Some("ab")]);
    let buffer = fixture.render_unfocused();
    let first = find(&buffer, "Anfang").1;
    let last = find(&buffer, "Ende").1;
    assert_ne!(first, last);
    assert_clicks_on_text(&mut fixture, &["davor", "dahinter", "und"]);
    assert_eq!(click_at(&mut fixture, "Ende", 0), reference(&text, 0).0);
    // The reference continues on the next visual line.
    assert_eq!(
        click_right_of(&mut fixture, "Anfang"),
        reference(&text, 0).0
    );
    assert_eq!(click_right_of(&mut fixture, "und"), text.len());

    // The visual line ends with the end of the reference, also when wrapping
    // dropped whitespace at its end.
    for target in ["ein kurzes Ziel", "ein kurzes Ziel   "] {
        let (mut fixture, text) = referencing(
            "{} Donaudampfschifffahrtsgesellschaftskapitänsmütze",
            &[Some(target)],
        );
        assert_eq!(
            click_right_of(&mut fixture, "Ziel"),
            reference(&text, 0).1,
            "{target:?}"
        );
    }
}

#[test]
fn clicks_with_a_hidden_numbering_line_next_to_references() {
    for source in [
        "Über {} eins\nlist:: numbered\nzwei {} drei",
        "Titel\nlist:: numbered\n{} hinten {} Ende",
        "{} vorne {}\nlist:: numbered\nEnde hinten",
    ] {
        for target in ["ab", "ein längeres Ziel 漢字", ""] {
            let (mut fixture, text) = referencing(source, &[Some(target), Some("cd")]);
            for needle in ["eins", "zwei", "drei", "hinten", "Ende", "vorne", "Titel"] {
                if text.contains(needle) {
                    assert_clicks_on_text(&mut fixture, &[needle]);
                }
            }
            if !target.is_empty() {
                // A longer target wraps; click one of its words.
                let word = target.split(' ').nth(1).unwrap_or(target);
                assert_eq!(click_at(&mut fixture, word, 0), reference(&text, 0).0);
            }
            assert_eq!(click_at(&mut fixture, "cd", 1), reference(&text, 1).0);
        }
    }
}

#[test]
fn a_click_right_of_a_reference_before_a_trailing_hidden_line() {
    let (mut fixture, text) = referencing("vor {}\nlist:: numbered", &[Some("ab")]);
    assert_eq!(click_right_of(&mut fixture, "vor"), reference(&text, 0).1);
}

#[test]
fn clicks_on_code_blocks_tables_and_callouts_behind_a_reference() {
    for (source, needles) in [
        (
            "{}\n```rust\nlet alpha = 1;\nlet beta = 2;\n```\nOutro",
            &["alpha", "beta", "Outro"][..],
        ),
        (
            "{} Kopf\n| a | b |\n|---|---|\n| Wert | Zelle |\nOutro",
            &["Kopf", "Wert", "Zelle", "Outro"],
        ),
        (
            "WARNING: {} Kopf\nzweite Zeile",
            &["Kopf", "zweite", "Zeile"],
        ),
    ] {
        for target in ["ab", "ein deutlich längeres Ziel als vorher"] {
            let (mut fixture, _) = referencing(source, &[Some(target)]);
            assert_clicks_on_text(&mut fixture, needles);
        }
    }
}

#[test]
fn clicks_around_a_reference_in_the_journal_stream() {
    let (mut fixture, text) = referencing(
        "vor {} nach",
        &[Some("ein deutlich längeres Ziel als vorher")],
    );
    fixture.show_journal_stream();
    let buffer = fixture.render_stream();
    fixture.assert_click_on(&buffer, "vor");
    fixture.assert_click_on(&buffer, "nach");
    let (x, y) = find(&buffer, "deutlich");
    fixture.click(x, y);
    assert_eq!(fixture.cursor(), (fixture.code, reference(&text, 0).0));
}

#[test]
fn cached_rows_follow_text_moved_between_referenced_blocks() {
    let (mut fixture, text) = referencing("{} {}", &[Some("a b"), Some("c")]);
    fixture.render_unfocused();
    let [first, second] = [0, 1].map(|index| {
        let (start, end) = reference(&text, index);
        BlockId::from_uuid(text[start + 2..end - 2].parse().unwrap())
    });
    // The resolved text stays `a b c`; only the reference boundaries move.
    let document = &mut fixture.executor.document;
    document.get_block_mut(&first).unwrap().delete_text(1, 3);
    document
        .get_block_mut(&second)
        .unwrap()
        .insert_text(0, "b ");

    assert_eq!(click_at(&mut fixture, "a b c", 2), reference(&text, 1).0);
}

#[test]
fn clicks_around_table_cells_hidden_markers_and_link_symbols() {
    // Source, target of the reference, needle on the reference, needles in
    // the stored text behind it.
    for (source, target, shown, behind) in [
        (
            "| a | b |\n|---|---|\n| {} Rest | Nachbar |",
            "Ziel",
            "Ziel",
            &["Rest", "Nachbar"][..],
        ),
        ("**{}** x", "ab", "ab", &[" x"]),
        ("{} x", "**fett**", "fett", &[" x"]),
        ("{} danach", "https://example.com", "example", &["danach"]),
    ] {
        let (mut fixture, text) = referencing(source, &[Some(target)]);
        assert_eq!(
            click_at(&mut fixture, shown, 1),
            reference(&text, 0).0,
            "{source:?}"
        );
        for needle in behind {
            // A leading space keeps the needle apart from `anchor`.
            let buffer = fixture.render_unfocused();
            fixture.assert_click_on(&buffer, needle);
        }
    }
}

#[test]
fn a_click_on_the_padding_of_a_cell_ending_with_a_reference_is_its_end() {
    let (mut fixture, text) = referencing(
        "| {} | n |\n|---|---|\n| eine breite Zelle | m |",
        &[Some("ab")],
    );
    assert_eq!(click_at(&mut fixture, "ab", 4), reference(&text, 0).1);
}
