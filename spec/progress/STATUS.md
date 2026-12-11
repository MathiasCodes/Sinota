# Project Status

Version: `0.189.0`

## Current

Development has moved to the public `Sinota` repository (switch approved
2026-12-11). The audited snapshot of Initiative 188 is its root commit
`6e3cff8`; CI passed on it. Private vulnerability reporting is enabled.
`Sinota-Dev` remains a frozen private archive. No initiative is open.
`0.189.0` marks the public start, distinct from the private pre-release
`0.188.1` (user request); the next initiative is 190.

## Next

1. Delete `migrate-to-single-repo.sh` and `tests/migrate_to_single_repo.rs`;
   the switch is done.

Later: first public pre-release via the release workflow (user decision);
check the 30-minute CI timeout; test the `check-docker.sh` cargo-deny install;
neutralise "Logseq" in `src/core` comments; spec question on line breaks in
table-cell links (`spec/70` §3.1).
No push, tag or release without an explicit request.

## Blockers

None.
