# Project Status

Version: `0.194.0`

## Current

Initiative 194 (numbered lists, `spec/194-numbered-lists.md`) is complete as
`0.194.0` on branch `feature/init-194-numbered-lists`, not yet merged into
`main`. The latest release tag is `v0.193.0`.
Development runs in the public `Sinota` repository; `Sinota-Dev` remains a
frozen private archive.

## Next

Run `./check.sh` once where cargo-deny can lock its advisory database (it cannot
in the agent sandbox), then merge `feature/init-194-numbered-lists` into `main`.

Then three bugfixes, all older than 194, found by reading and not reproduced:

1. Shift+Ctrl+Left/Right across a block boundary keeps the anchor offset of the
   old block (`char_selection.rs`), so Delete, cut or typing can remove the wrong
   text or probably panic. Suggested: stop at the boundary like Shift+Left/Right,
   state it in `spec/20-editor-interaction.md` §11.1 and adapt the test
   `extending_a_selection_by_a_word_into_the_owner_stops_before_the_line`.
2. Clicks behind a block reference `((id))` use an offset in the resolved text as
   an offset in the stored text (`ClickToPosition` does not check it), so the
   cursor lands wrongly and possibly inside a UTF-8 character.
3. Undo of a block merge recreates the merged block with a temporary ID and
   expanded (`undo.rs`, `UndoMerge`), so `id::` and `collapsed::` are missing
   after the next save and references to it can break.

Later: Undo of a cockpit fold or `Ctrl+T` also restores block text
changed meanwhile by non-undoable commands such as page rename; Redo of a text
edit issued from the cockpit leaves the text unchanged (seen in 192A); cockpit
page jump moves by task count, not screen height; decide smart quotes in table
editor cells; quote folding in page-link and tag autocomplete and the property
browser; check the 30-minute CI timeout; test the `check-docker.sh` cargo-deny
install; neutralise "Logseq" in `src/core` comments; spec question on line
breaks in table-cell links (`spec/70` §3.1); Quick Open block word boundaries
recognise only ASCII punctuation; no TQ8 regression test for the table editor
and dialogs; URL-launcher timing tests in `open_first_link_tests.rs` failed once
and passed on later runs; decide whether Enter at the end of a task's title
should keep its `due::`, `priority::` and `time::` lines (they move into the new
block).

Later, read in the code during 194 but not tested: clicks on non-focused query
blocks probably do nothing (freshness stamp missing in the click lookup); the
borderless `[lang]` label is not reserved in the wrap width; several snippets in
one block share the line-number width of the first; syntax colours of a code
block behind a block reference can be shifted after the referenced text changes
(highlight cache in `span_helpers.rs`); with a hand-typed `list:: numbered`
between table rows, table row selection and the table editor see only the rows
above it; the children of a block with an unclosed code fence are read back as
part of its text after save and reload, and merging a code block behind text
leaves its fence unclosed; block selection can leave a block excerpt with
Shift+Up/Down; undo steps recorded before a page rename keep the old page key; a
reload can move the cursor of a block excerpt to a matching block outside it.

No push, tag or release without an explicit request.

## Blockers

None.
