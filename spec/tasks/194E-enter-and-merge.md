# 194E — Enter and merging keep the line

Initiative: 194 · Risk: risky: changes how block text is split and joined, with
delta-based undo

## Goal

Pressing Enter in the owner of a numbered list, or merging a block into it,
does not move or damage its `list:: numbered` line.

## Context

- Specs: `spec/194-numbered-lists.md` §6; `spec/20-editor-interaction.md`
  §4.1, §4.3, §4.4; `spec/144-block-excerpt-view.md` §7.3
- Depends on 194B (recognition).
- Without this task, Enter at the end of `Einkaufsliste` counts as "middle of
  block", because the property line follows: the line moves into the new block
  and the list loses its numbers. Merging the first child produces
  `list:: numberedMilch`.
- Code: `execute_split_block` in
  `src/core/commands/structure/split_merge.rs`;
  `execute_merge_at_block_start` and `execute_merge_at_block_end` in
  `src/core/commands/mod.rs`; `execute_delete_word_backward_merge` and
  `execute_delete_word_forward_merge` in
  `src/core/commands/editing/text_ops.rs`.
- Merge undo uses `BlockStructureOp::UndoMerge` with `merged_offset_before`,
  `merged_text_before` and `merged_text_after`; these must describe the new
  merge point.

## Acceptance Criteria

1. NL-9 of `spec/194-numbered-lists.md` §7.
2. Enter at the end of the text before the line creates a new first child when
   the block has children, otherwise a new sibling (heading rule unchanged);
   Enter in the middle leaves the line at the end of the upper block.
3. Delete, Backspace, Ctrl+Delete and Ctrl+Backspace merges join the texts
   before the line; the cursor is at the merge point and reparenting is
   unchanged.
4. Delete and Ctrl+Delete at the end of the text before the line act as at the
   end of the block: Delete merges the first child or next block, Ctrl+Delete
   the next block on the same level; they do nothing when there is none. The
   line is never joined to the text, also not by Ctrl+Delete inside the last
   word. A merged block's own trailing numbering line is dropped.
5. With the cursor inside or behind the line, and for blocks without an
   effective trailing line, Enter behaves as before.
6. Undo and Redo restore text, structure and cursor exactly.
7. `./check.sh` passes.

## Tests

- Split: end of title with and without children, middle of title, start of
  block, cursor in and behind the line, heading owner, excerpt root.
- Merge: all four commands, with a child, with a sibling, with children to
  reparent, with multi-byte text; Undo and Redo for each.
- A regression test that `due::` lines behave as before.

## Out of Scope

- The same behaviour for other property lines (`due::`, `priority::`,
  `time::`).
