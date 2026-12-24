//! Redo of Enter restores the created block (`spec/30-text-buffer.md` §8 B3),
//! and Undo and Redo leave a block alone which an external change has put on
//! another page (`spec/95-persistence.md` MP8b-2).

use super::merge_undo_tests::{BlockState, Fixture};
use crate::core::commands::types::MultiBlockSelection;
use crate::core::commands::{Command, EditorMode};
use crate::core::config::AppConfig;
use crate::core::document::{BlockId, BlockIdType, BlockType, PageKey};
use crate::core::reload::{import_new_page, reload_page};
use crate::core::view_mode::ViewMode;

const ID: &str = "7932eb1d-027d-4df5-a4eb-54b2e98bbf31";
const PROPERTIES: &str = "alias:: other\nstatus:: active\n\n- content\n";

/// Enter, then Undo and Redo twice with a save after each step.
fn assert_enter_round_trip(fixture: &mut Fixture, block: BlockId, byte_offset: usize) {
    fixture.edit(block, byte_offset);
    let before = fixture.state();
    let saved_before = fixture.save();

    fixture.run(Command::SplitBlock);
    let after = fixture.state();
    let saved_after = fixture.save();
    assert_eq!(after.len(), before.len() + 1);

    for _ in 0..2 {
        fixture.run(Command::Undo);
        assert_eq!(fixture.state(), before);
        assert_eq!(fixture.save(), saved_before);

        fixture.run(Command::Redo);
        assert_eq!(fixture.state(), after);
        assert_eq!(fixture.save(), saved_after);
    }
}

#[test]
fn redo_of_enter_in_a_property_line_restores_a_property_line() {
    for byte_offset in [0, "status:: ac".len(), "status:: active".len()] {
        let mut fixture = Fixture::new(PROPERTIES);
        let block = fixture.block("status:: active");
        assert_enter_round_trip(&mut fixture, block, byte_offset);
    }
}

#[test]
fn redo_of_enter_in_a_normal_block_restores_the_block() {
    for byte_offset in [0, "con".len(), "content".len()] {
        let mut fixture = Fixture::new(PROPERTIES);
        let block = fixture.block("content");
        assert_enter_round_trip(&mut fixture, block, byte_offset);
    }
}

#[test]
fn text_typed_on_a_new_property_line_is_redone_in_the_frontmatter() {
    let mut fixture = Fixture::new(PROPERTIES);
    let block = fixture.block("status:: active");
    fixture.edit(block, "status:: active".len());

    fixture.run(Command::SplitBlock);
    fixture.run(Command::InsertText { text: "x".into() });
    let typed = fixture.state();
    let saved_typed = fixture.save();
    assert_eq!(typed[2].block_type, BlockType::Property);

    fixture.run(Command::Undo);
    fixture.run(Command::Undo);
    fixture.run(Command::Redo);
    fixture.run(Command::Redo);

    assert_eq!(fixture.state(), typed);
    assert_eq!(fixture.save(), saved_typed);
}

#[test]
fn redo_of_enter_keeps_an_id_made_permanent_in_between() {
    let mut fixture = Fixture::new("- before\n");
    let block = fixture.block("before");
    fixture.edit(block, "before".len());
    fixture.run(Command::SplitBlock);
    fixture.run(Command::CopyBlockReference);
    let promoted = fixture.state();
    let saved_promoted = fixture.save();
    let created = promoted[1].id;
    assert_eq!(promoted[1].id_type, BlockIdType::Permanent);
    assert!(saved_promoted.contains(&format!("id:: {created}")));

    for _ in 0..2 {
        fixture.run(Command::Undo);
        fixture.run(Command::Redo);
        assert_eq!(fixture.state(), promoted);
        assert_eq!(fixture.save(), saved_promoted);
    }
}

#[test]
fn redo_of_enter_keeps_the_id_of_a_content_block_created_below_the_frontmatter() {
    let mut fixture = Fixture::new("alias:: other\n");
    let alias = fixture.block("alias:: other");
    // Loading added an empty content block; the page is to have none.
    let empty = fixture.block("");
    fixture.executor.document.remove_root_block(&empty);
    fixture.executor.document.remove_block(&empty);
    fixture.edit(alias, "alias:: other".len());
    fixture.run(Command::SplitBlock);
    // Enter on the empty property line leaves the frontmatter.
    fixture.run(Command::SplitBlock);
    fixture.run(Command::CopyBlockReference);
    let promoted = fixture.state();
    let saved_promoted = fixture.save();
    let created = promoted.last().unwrap().id;
    assert!(saved_promoted.contains(&format!("id:: {created}")));

    for _ in 0..2 {
        fixture.run(Command::Undo);
        fixture.run(Command::Redo);
        assert_eq!(fixture.state(), promoted);
        assert_eq!(fixture.save(), saved_promoted);
    }
}

#[test]
fn redo_of_enter_puts_a_root_block_back_as_a_root_block() {
    let mut fixture = Fixture::new("- before\n");
    let before = fixture.block("before");
    fixture.edit(before, "before".len());
    fixture.run(Command::SplitBlock);
    let split = fixture.state();
    fixture.run(Command::Indent);
    // The block stays indented without an undo step for it.
    fixture.executor.undo_stack.pop();

    fixture.run(Command::Undo);
    fixture.run(Command::Redo);

    assert_eq!(fixture.state(), split);
}

#[derive(Debug, Clone, Copy)]
enum Arrival {
    /// The receiving page is in the document and its file changes.
    Reload,
    /// The receiving page is a new file.
    Import,
}

const ARRIVALS: [Arrival; 2] = [Arrival::Reload, Arrival::Import];

fn other_page() -> PageKey {
    PageKey::from_name("Other")
}

fn import_other(fixture: &mut Fixture, content: &str) {
    let path = fixture.workspace.path().join("pages/Other.md");
    std::fs::write(&path, content).unwrap();
    import_new_page(
        &mut fixture.executor.document,
        &other_page(),
        &path,
        fixture.workspace.path(),
        &AppConfig::default(),
        None,
    )
    .unwrap();
}

/// Bring `content` into page "Other" as an external change does.
fn receive(fixture: &mut Fixture, arrival: Arrival, content: &str) {
    match arrival {
        Arrival::Reload => {
            import_other(fixture, "- placeholder\n");
            std::fs::write(fixture.workspace.path().join("pages/Other.md"), content).unwrap();
            reload_page(
                &mut fixture.executor.document,
                &other_page(),
                fixture.workspace.path(),
                None,
                &AppConfig::default(),
            )
            .unwrap();
        }
        Arrival::Import => import_other(fixture, content),
    }
    fixture.executor.clear_history_for_page(&other_page());
}

fn moved_block(id: BlockId) -> String {
    format!("- moved\n  id:: {id}\n    - kid\n")
}

/// Run Undo and then Redo as far as they go. Page "Other" never changes and
/// the own page receives none of its blocks.
fn assert_other_page_untouched(fixture: &mut Fixture) {
    let other = fixture.state_of(&other_page());
    let check = |fixture: &Fixture| {
        assert_eq!(fixture.state_of(&other_page()), other);
        assert!(
            fixture.state().iter().all(|block| other
                .iter()
                .all(|moved: &BlockState| moved.id != block.id && moved.text != block.text)),
            "own page received a block of the other page"
        );
    };
    while fixture.executor.execute(Command::Undo).success {
        check(fixture);
    }
    while fixture.executor.execute(Command::Redo).success {
        check(fixture);
    }
    check(fixture);
}

fn select(fixture: &mut Fixture, block: BlockId) {
    fixture.executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block),
        multi_block_selection: None,
        table_row_selection: None,
    });
}

/// Run `remove`, which takes the block `moved` off page "Target", save and let
/// "Other" receive it. No step may be left which involves that block.
fn assert_removed_block_is_left_alone(
    target: &str,
    moved: &str,
    remove: impl Fn(&mut Fixture, BlockId),
) {
    for arrival in ARRIVALS {
        let mut fixture = Fixture::new(target);
        let id = fixture.block(moved);
        remove(&mut fixture, id);
        assert!(
            fixture.executor.document.get_block(&id).is_none(),
            "{moved:?} is still there"
        );
        fixture.save();

        receive(&mut fixture, arrival, &moved_block(id));

        assert_eq!(fixture.executor.undo_stack_len(), 0, "{arrival:?}");
        assert_eq!(fixture.state_of(&other_page())[0].id, id);
        assert_other_page_untouched(&mut fixture);
    }
}

fn merge_target() -> String {
    format!("- before\n- merged\n  id:: {ID}\n    - one\n- after\n")
}

#[test]
fn a_merged_block_which_moved_is_left_alone() {
    for (command, cursor_block, at_end) in [
        (Command::DeleteBackward, "merged", false),
        (Command::DeleteForward, "before", true),
        (Command::DeleteWordBackward, "merged", false),
        (Command::DeleteWordForward, "before", true),
    ] {
        assert_removed_block_is_left_alone(&merge_target(), "merged", |fixture, _| {
            let block = fixture.block(cursor_block);
            fixture.edit(block, if at_end { cursor_block.len() } else { 0 });
            fixture.run(command.clone());
        });
    }
}

#[test]
fn a_merged_property_line_which_moved_is_left_alone() {
    assert_removed_block_is_left_alone(PROPERTIES, "status:: active", |fixture, id| {
        fixture.edit(id, 0);
        fixture.run(Command::MergeWithPrevious);
    });
}

#[test]
fn a_deleted_subtree_which_moved_is_left_alone() {
    assert_removed_block_is_left_alone(&merge_target(), "merged", |fixture, id| {
        select(fixture, id);
        fixture.run(Command::DeleteSelectionSubtree);
    });
}

#[test]
fn one_moved_block_of_a_multi_block_deletion_is_left_alone() {
    let target = format!("- first\n- parent\n    - child\n      id:: {ID}\n- last\n");
    assert_removed_block_is_left_alone(&target, "child", |fixture, _| {
        let selected = vec![fixture.block("first"), fixture.block("parent")];
        fixture.executor.set_editor_mode(EditorMode::Select {
            selected_block: Some(selected[0]),
            multi_block_selection: Some(MultiBlockSelection {
                anchor_block_id: selected[0],
                selected_block_ids: selected,
            }),
            table_row_selection: None,
        });
        fixture.run(Command::DeleteMultiBlockSelection);
    });
}

#[test]
fn a_tree_operation_and_typed_text_on_a_moved_block_are_dropped() {
    assert_removed_block_is_left_alone(&merge_target(), "merged", |fixture, id| {
        fixture.edit(id, 0);
        fixture.run(Command::Indent);
        fixture.run(Command::InsertText { text: "x".into() });
        select(fixture, id);
        fixture.run(Command::DeleteSelectionSubtree);
    });
}

#[test]
fn enter_whose_created_block_moved_is_left_alone() {
    for arrival in ARRIVALS {
        let mut fixture = Fixture::new("- before\n");
        let before = fixture.block("before");
        fixture.edit(before, "before".len());
        fixture.run(Command::SplitBlock);
        let created = fixture.state()[1].id;
        select(&mut fixture, created);
        fixture.run(Command::DeleteSelectionSubtree);
        fixture.save();

        receive(&mut fixture, arrival, &moved_block(created));

        assert_eq!(fixture.executor.undo_stack_len(), 0, "{arrival:?}");
        assert_other_page_untouched(&mut fixture);
    }
}

#[test]
fn redo_steps_for_a_block_which_moved_after_undo_are_dropped() {
    for follow_up in [
        Command::Indent,
        Command::InsertText { text: "x".into() },
        Command::DeleteSelectionSubtree,
        Command::DeleteBackward,
    ] {
        for arrival in ARRIVALS {
            let mut fixture = Fixture::new("- before\n");
            let before = fixture.block("before");
            fixture.edit(before, "before".len());
            fixture.run(Command::SplitBlock);
            let created = fixture.state()[1].id;
            if follow_up == Command::DeleteSelectionSubtree {
                select(&mut fixture, created);
            }
            fixture.run(follow_up.clone());
            fixture.run(Command::Undo);
            fixture.run(Command::Undo);
            assert_eq!(fixture.executor.redo_stack_len(), 2, "{follow_up:?}");

            receive(&mut fixture, arrival, &moved_block(created));

            assert_eq!(fixture.executor.redo_stack_len(), 0, "{follow_up:?}");
            assert_other_page_untouched(&mut fixture);
        }
    }
}

#[test]
fn steps_which_do_not_concern_the_received_page_stay() {
    for arrival in ARRIVALS {
        let mut fixture = Fixture::new("- before\n- after\n");
        let before = fixture.block("before");
        let after = fixture.block("after");
        let initial = fixture.state();
        fixture.edit(before, "before".len());
        fixture.run(Command::SplitBlock);
        fixture.run(Command::InsertText { text: "x".into() });
        select(&mut fixture, after);
        fixture.run(Command::DeleteSelectionSubtree);
        let steps = fixture.executor.undo_stack_len();

        receive(&mut fixture, arrival, "- unrelated\n");

        assert_eq!(fixture.executor.undo_stack_len(), steps, "{arrival:?}");
        for _ in 0..steps {
            fixture.run(Command::Undo);
        }
        assert_eq!(fixture.state(), initial);
    }
}

/// Run Undo and then Redo as far as they go and check the saved file of the own
/// page after each step.
fn assert_every_saved_file(fixture: &mut Fixture, check: impl Fn(&str)) {
    while fixture.executor.execute(Command::Undo).success {
        check(&fixture.save());
    }
    while fixture.executor.execute(Command::Redo).success {
        check(&fixture.save());
    }
    check(&fixture.save());
}

#[test]
fn an_outdent_before_a_removed_deletion_is_dropped_with_it() {
    let target = format!("- p\n    - q\n      id:: {ID}\n    - x\n");
    for arrival in ARRIVALS {
        let mut fixture = Fixture::new(&target);
        let (p, q, x) = (fixture.block("p"), fixture.block("q"), fixture.block("x"));
        fixture.edit(x, 0);
        fixture.run(Command::Outdent);
        select(&mut fixture, p);
        fixture.run(Command::DeleteSelectionSubtree);
        let saved = fixture.save();
        assert_eq!(saved, "- x\n");

        receive(&mut fixture, arrival, &moved_block(q));

        assert_every_saved_file(&mut fixture, |file| assert_eq!(file, saved));
    }
}

#[test]
fn steps_before_a_removed_merge_are_dropped_with_it() {
    let target = format!("- before\n- merged\n  id:: {ID}\n    - one\n");
    for arrival in ARRIVALS {
        let mut fixture = Fixture::new(&target);
        let (before, merged) = (fixture.block("before"), fixture.block("merged"));
        fixture.edit(before, "before".len());
        fixture.run(Command::SplitBlock);
        fixture.run(Command::InsertText { text: "x".into() });
        fixture.run(Command::DeleteForward);
        let saved = fixture.save();
        assert!(saved.contains("one"), "{saved}");

        receive(&mut fixture, arrival, &moved_block(merged));

        assert_every_saved_file(&mut fixture, |file| assert_eq!(file, saved));
    }
}

#[test]
fn an_indent_before_a_removed_deletion_is_dropped_with_it() {
    let target = format!("- a\n- d\n  id:: {ID}\n");
    for arrival in ARRIVALS {
        let mut fixture = Fixture::new(&target);
        let (a, d) = (fixture.block("a"), fixture.block("d"));
        fixture.edit(a, "a".len());
        fixture.run(Command::SplitBlock);
        let created = fixture.state()[1].id;
        fixture.executor.set_editor_mode(EditorMode::Select {
            selected_block: Some(created),
            multi_block_selection: Some(MultiBlockSelection {
                anchor_block_id: created,
                selected_block_ids: vec![created, d],
            }),
            table_row_selection: None,
        });
        fixture.run(Command::IndentMultiBlockSelection);
        select(&mut fixture, d);
        fixture.run(Command::DeleteSelectionSubtree);
        let saved = fixture.save();

        receive(&mut fixture, arrival, &moved_block(d));

        assert_every_saved_file(&mut fixture, |file| assert_eq!(file, saved));
    }
}

/// Type `text` at the end of `block`, which may be on another page.
fn type_at_end(fixture: &mut Fixture, page: &PageKey, block: BlockId, text: &str) {
    fixture.executor.view_mode = ViewMode::single_page(page.clone());
    place_at_end(fixture, block);
    fixture.run(Command::InsertText { text: text.into() });
}

fn place_at_end(fixture: &mut Fixture, block: BlockId) {
    let end = text_of(fixture, block).len();
    fixture.edit(block, end);
}

fn text_of(fixture: &Fixture, block: BlockId) -> String {
    let block = fixture.executor.document.get_block(&block).unwrap();
    block.text_content()
}

#[test]
fn newer_steps_and_steps_on_a_third_page_stay_undoable() {
    for arrival in ARRIVALS {
        let mut fixture = Fixture::new(&format!("- merged\n  id:: {ID}\n- after\n"));
        let (merged, after) = (fixture.block("merged"), fixture.block("after"));
        let third = PageKey::from_name("Source");
        let source = fixture.state_of(&third)[0].id;
        let source_text = text_of(&fixture, source);
        type_at_end(&mut fixture, &third, source, " third");
        fixture.executor.view_mode = ViewMode::single_page(fixture.page.clone());
        select(&mut fixture, merged);
        fixture.run(Command::DeleteSelectionSubtree);
        let saved_removed = fixture.save();
        let target = fixture.page.clone();
        type_at_end(&mut fixture, &target, after, " newer");

        receive(&mut fixture, arrival, &moved_block(merged));

        assert_eq!(fixture.executor.undo_stack_len(), 2, "{arrival:?}");
        fixture.run(Command::Undo);
        assert_eq!(fixture.save(), saved_removed);
        fixture.run(Command::Undo);
        assert_eq!(text_of(&fixture, source), source_text);
        assert_eq!(fixture.save(), saved_removed);
    }
}

#[test]
fn redo_steps_after_a_removed_one_are_dropped_and_the_others_stay() {
    for arrival in ARRIVALS {
        let mut fixture = Fixture::new("- before\n- after\n");
        let (before, after) = (fixture.block("before"), fixture.block("after"));
        let target = fixture.page.clone();
        let third = PageKey::from_name("Source");
        let source = fixture.state_of(&third)[0].id;
        let source_text = text_of(&fixture, source);

        type_at_end(&mut fixture, &target, before, " older");
        let saved_older = fixture.save();
        place_at_end(&mut fixture, before);
        fixture.run(Command::SplitBlock);
        let created = fixture.state()[1].id;
        type_at_end(&mut fixture, &target, after, " newer");
        type_at_end(&mut fixture, &third, source, " third");

        // Redo of a text edit needs the cursor where the edit was made.
        for block in [source, after, created, before] {
            place_at_end(&mut fixture, block);
            fixture.run(Command::Undo);
        }
        assert_eq!(fixture.executor.redo_stack_len(), 4);
        let saved_initial = fixture.save();

        receive(&mut fixture, arrival, &moved_block(created));

        assert_eq!(fixture.executor.redo_stack_len(), 2, "{arrival:?}");
        fixture.run(Command::Redo);
        assert_eq!(fixture.save(), saved_older);
        fixture.run(Command::Redo);
        assert_eq!(text_of(&fixture, source), format!("{source_text} third"));
        assert_eq!(fixture.save(), saved_older);
        assert!(!fixture.executor.execute(Command::Redo).success);
        assert_ne!(saved_initial, saved_older);
    }
}

#[test]
fn steps_which_depend_on_a_removed_one_through_another_page_are_dropped() {
    for arrival in ARRIVALS {
        let mut fixture = Fixture::new(&format!("- merged\n  id:: {ID}\n- extra\n- after\n"));
        let target = fixture.page.clone();
        let third = PageKey::from_name("Third");
        let path = fixture.workspace.path().join("pages/Third.md");
        std::fs::write(&path, "- c one\n- c two\n").unwrap();
        import_new_page(
            &mut fixture.executor.document,
            &third,
            &path,
            fixture.workspace.path(),
            &AppConfig::default(),
            None,
        )
        .unwrap();
        let (merged, extra) = (fixture.block("merged"), fixture.block("extra"));
        let c_one = fixture.state_of(&third)[0].id;
        let c_two = fixture.state_of(&third)[1].id;
        let unrelated = PageKey::from_name("Source");
        let source = fixture.state_of(&unrelated)[0].id;
        let source_text = text_of(&fixture, source);

        type_at_end(&mut fixture, &unrelated, source, " unrelated");
        type_at_end(&mut fixture, &third, c_one, " edited");
        // One step which changes both the own and the third page.
        fixture.executor.view_mode = ViewMode::single_page(target);
        fixture.executor.set_editor_mode(EditorMode::Select {
            selected_block: Some(extra),
            multi_block_selection: Some(MultiBlockSelection {
                anchor_block_id: extra,
                selected_block_ids: vec![extra, c_two],
            }),
            table_row_selection: None,
        });
        fixture.run(Command::DeleteMultiBlockSelection);
        select(&mut fixture, merged);
        fixture.run(Command::DeleteSelectionSubtree);
        assert_eq!(fixture.executor.undo_stack_len(), 4);
        let saved = fixture.save();
        let third_content = fixture.state_of(&third);

        receive(&mut fixture, arrival, &moved_block(merged));
        let other_content = fixture.state_of(&other_page());

        assert_eq!(fixture.executor.undo_stack_len(), 1, "{arrival:?}");
        fixture.run(Command::Undo);
        assert_eq!(text_of(&fixture, source), source_text);
        assert_eq!(fixture.save(), saved);
        assert_eq!(fixture.state_of(&third), third_content);
        assert_eq!(fixture.state_of(&other_page()), other_content);
    }
}
