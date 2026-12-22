# Project Status

Version: `0.192.0`

## Current

Initiative 192 (child subtrees and collapse in the task cockpit,
`spec/180-task-cockpit.md` §3.5) is complete as `0.192.0` and merged into
`main`; the user's manual test passed. `0.190.0` is the first official release
(tag `v0.190.0`); `0.190.1`, `0.191.0`, `0.191.1` and `0.192.0` are not yet
released. Development runs in the public `Sinota` repository; `Sinota-Dev`
remains a frozen private archive.

## Next

No initiative in progress; choose the next one with the user.

Later: on ordinary pages a click in Select mode marks the page dirty without a
change (bugfix); Undo of a cockpit fold or `Ctrl+T` also restores block text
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
