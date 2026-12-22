# Project Status

Version: `0.191.1`

## Current

Initiative 191 (single quotes and apostrophe, `spec/190-typographic-quotes.md`)
is complete as `0.191.0` and merged into `main`. Bugfix `0.191.1` upgrades
git2 to 0.22 (libgit2 2.0) for RUSTSEC-2026-0706. `0.190.0` is the first
official release (tag `v0.190.0`); `0.190.1`, `0.191.0` and `0.191.1` are not
yet released. Development runs in the public `Sinota` repository;
`Sinota-Dev` remains a frozen private archive.

## Next

No initiative in progress; choose the next one with the user. Before the next
release, test Git sync manually (status, commit, pull with auto-stash, push)
on top of libgit2 2.0.

Later: decide smart quotes in table editor cells; quote folding in page-link
and tag autocomplete and the property browser; check the 30-minute CI
timeout; test the `check-docker.sh` cargo-deny install; neutralise "Logseq" in
`src/core` comments; spec question on line breaks in table-cell links
(`spec/70` §3.1); Quick Open block word boundaries recognise only ASCII
punctuation; no TQ8 regression test for the table editor and dialogs.
No push, tag or release without an explicit request.

## Blockers

None.
