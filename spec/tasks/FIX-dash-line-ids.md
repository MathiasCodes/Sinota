# FIX-dash-line-ids — Keep the ID with its block and detect the indentation unit

Initiative: none · Risk: risky: changes what is written to page files and how they are read

## Goal

A `- ` line in the text of a block no longer takes over the ID and the collapsed state of the
block, and a fence line shaped like a property no longer changes the hierarchy of a page.

## Context

- Specs: `spec/95-persistence.md` §3.2, §8.1, §8.2, §9.3, §9.4
- Code: `format_block` (`src/core/markdown/serializer.rs`), `parse_lines_into_blocks` and
  `detect_indentation_width` (`src/core/markdown/parser/structure.rs`)
- Cause of the wrong ID: metadata is written after the whole text. The reader starts a new
  block at the `- ` line and gives it the metadata that follows.
- Reproduced: a block with a permanent ID and the lines `Original` and `- item` is saved and
  loaded. `item` has the ID, `Original` has none.
- Cause of the wrong unit: `detect_indentation_width` skips a line shaped like a property
  before it looks for a fence. The opening line `` ```:: x `` is skipped, so the code is
  scanned and the closing line opens a snippet.
- Reproduced: a snippet opened by `` ```:: x `` with the line `- item` indented by six
  spaces, followed by blocks indented by 4 and 8 spaces. The block at 8 becomes a sibling of
  the one at 4.

## Acceptance Criteria

1. After the first reproduction, `Original` has the ID and `item` has a temporary one. The
   same holds for the collapsed state.
2. The metadata stands directly before the first `- ` line, or line with only `-`, outside a
   snippet. Such a line inside a snippet does not count.
3. A metadata-shaped line in the text before that line does not win over the written one.
4. A file without such a line is written exactly as before.
5. Saving and loading twice gives the same file and the same blocks.
6. This applies to page files and the recovery artifact.
7. The second reproduction gives the same hierarchy as with the opening line `` ```yaml ``.

## Tests

- `format_block` tests for criteria 2 to 4 in `serializer.rs`, including an open fence before
  and behind the `- ` line.
- Save and load tests for criteria 1 and 5 in `src/core/persistence/tests.rs`.
- A test for criterion 7 in `src/core/markdown/parser_tests.rs`.

## Out of Scope

- A `- ` line still starts a new block on the next load (`spec/95` §8.1), and the children of
  the original block can then belong to it.
