# Project Status

Version: `0.194.7`

## Current

Initiative 194 (numbered lists, `spec/194-numbered-lists.md`) is complete as
`0.194.0` and merged into `main`, not yet released. The latest release tag is
`v0.193.0`.
Development runs in the public `Sinota` repository; `Sinota-Dev` remains a
frozen private archive.

## Next

Run `./check.sh` once where cargo-deny can lock its advisory database (it cannot
in the agent sandbox) before `main` is pushed.

Then one bugfix, found by reading and not reproduced: a character selection can
outlive a change of its text, so the next deletion hits unselected text or
panics. Page rename rewrites links in the cursor's block and keeps the offsets
(`execute_confirm_rename_page`); history back/forward and the return from the
page properties restore a stored selection without checking it
(`navigation_history.rs`, `page_property.rs`).

Later, found by reading in the 0.194.5 review: Redo of Enter in a property block
creates a normal block, which is then saved as content instead of frontmatter
(`UndoSplit` in `undo.rs` does not store the block type); deleting a selection
that adds or removes a block's template status leaves its children wrongly
indexed until the next rebuild (`sync_link_index_after_mutation`).

Later, found by reading for 0.194.7: when the cursor or selection changed
between Undo and Redo, the opposite step of a text edit or of moving several
blocks is built from the wrong blocks (`inverse_delta_for` in `undo.rs`), so a
later Undo or Redo has no effect or moves another block; Redo of deleting a
block excerpt root without children probably restores its text
(`ExcerptRootClear`); block excerpt targets in view state and navigation history
keep the old page key after a page rename; undo steps of a deleted page stay in
the history and apply to a later page of the same name.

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
(highlight cache in `span_helpers.rs`); page search highlights behind a block
reference use offsets in the stored text as offsets in the resolved text
(`add_page_search_spans`); with a hand-typed `list:: numbered`
between table rows, table row selection and the table editor see only the rows
above it; the children of a block with an unclosed code fence are read back as
part of its text after save and reload, and merging a code block behind text
leaves its fence unclosed; block selection can leave a block excerpt with
Shift+Up/Down; a
reload can move the cursor of a block excerpt to a matching block outside it.

No push, tag or release without an explicit request.

## Blockers

None.
