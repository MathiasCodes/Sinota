# Project Status

Version: `0.188.1`

## Current

Initiative 188 (Public Alpha Readiness) is complete: native Markdown v1,
data-loss fixes, workspace format marker, reserved page names, public
documents, CI, release workflow and the snapshot audit
(`docs/alpha-audit.md`). Linux manual test and Windows CI evidence passed.
Private pre-release `v0.188.1` built; Windows manual test of its binary
passed (2026-12-10).
Development moves to the public `Sinota` repository (decision 2026-12-08).
No public repository changes are authorised.

## Next

Pre-publication decisions are settled (2026-12-10): author `MathiasCodes`
with its GitHub `users.noreply` address, also the `LICENSE` holder (spec 188
§8); workflow actions pinned to SHAs (spec/92 §6); no GitHub environment
while there is a single maintainer; paste note in `spec/concepts/`;
`docs/alpha-audit.md` excluded from the snapshot; origin mentions of
`Sinota-Dev` in spec 188 stay.

1. User: push `main` to the private origin and confirm CI with the pinned
   actions is green.
2. User: approve building and force-pushing the snapshot to public `Sinota`
   (replaces its history); set the public identity in that checkout first.
3. User: enable private vulnerability reporting in public `Sinota`; then
   approve the switch of development.

Later: delete the migration script after the switch (it rejects a Windows
8.3 short `--target` path); check the 30-minute CI timeout; test the
`check-docker.sh` cargo-deny install; neutralise "Logseq" in `src/core`
comments; spec question on line breaks in table-cell links (`spec/70`
§3.1). Remote branches `initiative-183` and `work/public-alpha-readiness`
can be deleted on request.
Do not publish or write to public `Sinota` without explicit user approval.
No push without an explicit request.

## Blockers

None.
