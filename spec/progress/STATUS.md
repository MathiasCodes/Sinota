# Project Status

Version: `0.191.0`

## Current

Initiative 191 (single quotes and apostrophe, `spec/190-typographic-quotes.md`)
is complete as `0.191.0` on branch `feature/init-191-single-quotes`, not yet
merged into `main`. `0.190.0` is the first official release (tag `v0.190.0`);
`0.190.1` and `0.191.0` are not yet released. Development runs in the public
`Sinota` repository; `Sinota-Dev` remains a frozen private archive.

## Next

Merge `feature/init-191-single-quotes` into `main` (user decision). Before
the next release: `cargo deny` fails on RUSTSEC-2026-0706 (git2 0.21, unsound
`DiffBinaryFile::data()`, not used by Sinota).

Later: decide smart quotes in table editor cells; quote folding in page-link
and tag autocomplete and the property browser; check the 30-minute CI
timeout; test the `check-docker.sh` cargo-deny install; neutralise "Logseq" in
`src/core` comments; spec question on line breaks in table-cell links
(`spec/70` §3.1); Quick Open block word boundaries recognise only ASCII
punctuation; no TQ8 regression test for the table editor and dialogs.
No push, tag or release without an explicit request.

## Blockers

None.
