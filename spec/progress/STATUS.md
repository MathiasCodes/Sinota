# Project Status

Version: `0.193.0-initiative`

## Current

Initiative 193 (callout blocks `NOTE:`/`WARNING:` …,
`spec/60-content-formatting.md` §3.4B) on branch
`feature/init-193-callout-blocks`; tasks 193A–193C and the final review are
done; 193D (bar beside the bullet) and 193E (wide default symbols), both from
manual-test feedback, are done, see
`spec/tasks/INIT-193-callout-blocks.md`. `0.190.0` is the first official
release (tag `v0.190.0`); `0.190.1` to `0.192.1` are not yet released.
Development runs in the public `Sinota` repository; `Sinota-Dev` remains a
frozen private archive. The numbered-lists concept lies unmerged on
`feature/numbered-lists`.

## Next

Repeat the manual test of Initiative 193 by the user (list in the initiative
file), then
complete as `0.193.0` and merge into `main`.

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
