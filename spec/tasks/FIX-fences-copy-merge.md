# FIX-fences-copy-merge — Keep code fences intact when copying and merging

Initiative: none · Risk: normal

## Goal

Copying a block with an open code fence does not turn the blocks after it into code, and
merging a block with a code block damages no fence line.

## Context

- Specs: `spec/70-clipboard-integration.md` §5.2, `spec/20-editor-interaction.md` §4.4.2,
  `spec/95-persistence.md` §9.4, `spec/194-numbered-lists.md` §6
- Code, copying: `serialize_block_subtree` (`src/core/commands/clipboard.rs`); the rule for an
  open fence is in `format_block` (`src/core/markdown/serializer.rs`) and must not be
  written a second time.
- Code, merging: `merge_point_and_incoming`, `execute_merge_at_block_start` and
  `execute_merge_at_block_end` (`src/core/commands/mod.rs`),
  `execute_delete_word_backward_merge` and `execute_delete_word_forward_merge`
  (`src/core/commands/editing/text_ops.rs`)
- Reproduced, copying: a block with the text ` ```rust ` and `let x = 1;` and a child is
  copied and pasted in Select mode. The pasted block has no child; `- Child` is a line of
  its code.
- Reproduced, merging: Backspace at the start of a code block behind the block `text` gives
  `` text```rust ``, and the former closing fence opens a snippet. Backspace at the start of
  `after` behind a code block gives `` ```after ``.

## Acceptance Criteria

1. Copy and Cut add a closing line to every block with an open snippet, also to a child and
   to one of several selected blocks. Pasting then gives the same blocks and hierarchy.
2. Blocks whose snippets are closed are copied exactly as before.
3. Both reproduced merges put a line break between the texts, with Backspace, Delete,
   Ctrl+Backspace and Ctrl+Delete, and the cursor is where `spec/20` §4.4.2 puts it.
4. No line break is added if no fence line is at the merge point, if one text is empty or if
   the first ends with a line break.
5. If the first block ends with a numbering line, the text goes before that line as before,
   and the fence line stays a line of its own.
6. Undo restores both blocks with text, children and cursor, and Redo merges them again.

## Tests

- Copy, Cut and paste with an open fence in a parent, a child and a multi-block selection, in
  `src/core/commands/tests/clipboard_tests/block_selection_tests.rs`.
- A table of merges for the four commands, with Undo and Redo, next to the existing merge
  tests.

## Out of Scope

- Merging property blocks.
- Files with an open fence written outside Sinota: the reader keeps its rule (`spec/95` §9.4).
