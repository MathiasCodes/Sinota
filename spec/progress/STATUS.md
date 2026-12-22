# Project Status

Version: `0.194.0-initiative`

## Current

Initiative 194 (numbered lists, `spec/194-numbered-lists.md`) on branch
`feature/init-194-numbered-lists`; tasks 194A–194F, see
`spec/tasks/INIT-194-numbered-lists.md`.
`0.190.0` was the first official release; the latest release tag is
`v0.193.0`.
Development runs in the public `Sinota` repository; `Sinota-Dev` remains a
frozen private archive.

## Next

194F (clicks on displayed code blocks), then 194C to 194E in order. 194A and
194B are done.

Later: Undo of a cockpit fold or `Ctrl+T` also restores block text
changed meanwhile by non-undoable commands such as page rename; Redo of a text
edit issued from the cockpit leaves the text unchanged (seen in 192A); cockpit
page jump moves by task count, not screen height; decide smart quotes in table
editor cells; quote folding in page-link and tag autocomplete and the property
browser; check the 30-minute CI timeout; test the `check-docker.sh` cargo-deny
install; neutralise "Logseq" in `src/core` comments; spec question on line
breaks in table-cell links (`spec/70` §3.1); Quick Open block word boundaries
recognise only ASCII punctuation; no TQ8 regression test for the table editor
and dialogs. No push, tag or release without an explicit request.

## Blockers

None.
