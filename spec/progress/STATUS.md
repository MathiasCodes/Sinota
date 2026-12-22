# Project Status

Version: `0.194.0-initiative`

## Current

Initiative 194 (numbered lists, `spec/194-numbered-lists.md`) on branch
`feature/init-194-numbered-lists`; tasks 194A–194G, see
`spec/tasks/INIT-194-numbered-lists.md`.
`0.190.0` was the first official release; the latest release tag is
`v0.193.0`.
Development runs in the public `Sinota` repository; `Sinota-Dev` remains a
frozen private archive.

## Next

194E (Enter and merging keep the line), then the final review and the manual
test. 194A to 194D, 194F and 194G are done.

Next bugfix after 194: clicks behind a block reference `((id))` use an offset in
the resolved text as an offset in the stored text (`ClickToPosition` does not
check it), so the cursor lands wrongly and possibly inside a UTF-8 character;
found by reading in the 194F review, not reproduced.

Later: Undo of a cockpit fold or `Ctrl+T` also restores block text
changed meanwhile by non-undoable commands such as page rename; Redo of a text
edit issued from the cockpit leaves the text unchanged (seen in 192A); cockpit
page jump moves by task count, not screen height; decide smart quotes in table
editor cells; quote folding in page-link and tag autocomplete and the property
browser; check the 30-minute CI timeout; test the `check-docker.sh` cargo-deny
install; neutralise "Logseq" in `src/core` comments; spec question on line
breaks in table-cell links (`spec/70` §3.1); Quick Open block word boundaries
recognise only ASCII punctuation; no TQ8 regression test for the table editor
and dialogs; from 194F, read in the code but not tested: clicks on non-focused
query blocks probably do nothing (freshness stamp missing in the click lookup),
the borderless `[lang]` label is not reserved in the wrap width, and several
snippets in one block share the line-number width of the first; syntax colours
of a code block behind a block reference can be shifted after the referenced
text changes (highlight cache in `span_helpers.rs`); from 194C: with a
hand-typed `list:: numbered` between table rows, table row selection and the
table editor see only the rows above it; from 194D: the children of a block
with an unclosed code fence are read back as part of its text after save and
reload (independent of numbering), block selection can leave a block excerpt
with Shift+Up/Down, and undo steps recorded before a page rename keep the old
page key; from 194G: a reload can move the cursor of a block excerpt to a
matching block outside the excerpt; URL-launcher
timing tests in `open_first_link_tests.rs` failed once and passed on later runs. No push, tag or release without an explicit request.

## Blockers

None.
