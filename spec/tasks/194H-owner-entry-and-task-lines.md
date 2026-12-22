# 194H — Cursor entry and task lines respect the numbering line

Initiative: 194 · Risk: risky: writes source text through task commands and
changes cursor targets

## Goal

Entering a numbered owner and typing does not damage its `list:: numbered` line,
and task commands keep it the last line. Today Enter in Select mode puts the
cursor behind the line, so typing gives `list:: numberedx` and ends the
numbering.

## Context

- Specs: `spec/194-numbered-lists.md` §6 (entering the block, task properties);
  `spec/20-editor-interaction.md` §4.6; `spec/184-task-time-tracking.md`
- Found in the final review of the initiative by reading the code.
- `end_before_numbering_line` (`src/core/format/list_numbering.rs`) gives the
  position; it returns the text length for every other block.
- Cursor entry at `text.len_bytes()`: `src/core/commands/selection/mode.rs`
  (Select to Edit, tag source, about 166 and 261),
  `src/core/commands/navigation/cursor_nav.rs` (about 64, Left from the first
  child), `navigation/word_nav.rs` (about 39), `tasks_overview.rs` (about 97).
  Check for further entries from another block.
- Task lines: `edit_task_property` (`editing/task_properties.rs`) and
  `editing/task_tracking.rs` (about 82-91).
- Leftovers of 194E and 194F: the unused parameter `_code_line_number` in
  `src/ui/renderer/helpers/row_mapping.rs`, and the duplicated computation of
  merge point and incoming text in `src/core/commands/mod.rs`.

## Acceptance Criteria

1. Every command that places the cursor at the end of another block's text, or
   enters Edit mode there, places it before an effective trailing numbering
   line. Vertical movement, clicks and End inside the block are unchanged.
2. Setting a due date or priority and starting or resuming time tracking on a
   task with an effective trailing numbering line insert their line before it;
   existing lines are changed in place as before. The list stays numbered, and
   Undo and Redo are exact.
3. Blocks without an effective trailing numbering line behave as before.
4. The leftovers named above are removed without a change in behaviour.
5. `./check.sh` passes.

## Tests

- Each entry of criterion 1 followed by typing: the text is in the title and the
  list stays numbered.
- Due date, priority and time tracking on a numbered task, with Undo and Redo;
  then Enter at the end of the title: the list stays numbered.
- Gaps named by the final review:
  - Split View with a numbered list in both panes, on the same page, after the
    list grows from 9 to 10 items.
  - A chain on the root list of a journal day: toggle, Enter, type, Delete
    merge, then Undo and Redo of all steps, checking text and shown numbers.
  - Renumbering after moving and deleting a block.

## Out of Scope

- The same cursor rule for other property lines.
