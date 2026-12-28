# FIX-recovery-other-path — Recover text of a workspace under another path

Initiative: none · Risk: risky: decides into which workspace unsaved text is recovered

## Goal

Unsaved text in the local state directory is recovered also if the drive of its workspace
has got another letter or mount point since.

## Context

- Specs: `spec/95-persistence.md` §10.4 (While the workspace cannot be written)
- Code: `read_fallbacks`, `FallbackWorkspace` and `RecoveryFallbacks`
  (`src/core/persistence/recovery_fallback.rs`), `known_files` and `most_exist`
  (`src/core/persistence/disconnected.rs`), `take_over_fallbacks`
  (`src/app/runtime/recovery_store.rs`), `locales/`
- Cause: `read_fallbacks` skips every artifact whose recorded path is not the opened one.
- Reproduced: store unsaved text outside the workspace, rename the folder of the workspace
  and open it. Nothing is recovered and nothing is reported.

## Acceptance Criteria

1. An artifact for another path is recovered if all of this applies:
   - It names at least three files which are not journals.
   - At least three quarters of them exist in the opened workspace.
   - Fewer than half of them exist at the recorded path, also if that is missing.
2. A notice then names the former path, in English and German. It is shown once per artifact
   and opening, and other alerts are not lost.
3. Any other artifact for another path stays where it is, without a message.
4. A recovered page whose file still matches the recorded base takes the text. If the file
   has changed, a conflict copy is written, as for the same path.
5. Afterwards the artifact is treated like one for the same path: it stays until its text is
   saved or in another artifact, and is then removed.
6. Artifacts for the same path behave as before, also the warning about missing files.
7. Two workspaces which share only journals, or only one or two page names, never get text of
   each other.

## Tests

- Criteria 1 and 3 to 7 in `src/core/persistence/recovery_fallback_tests.rs`, with cases on
  both sides of each limit.
- Criterion 2 in
  `src/app/runtime/workspace_switch/tests/recovery_fallback_switch_tests.rs`.

## Out of Scope

- An identity of the workspace which is stored in its own folder.
- Telling a copy of the workspace from the workspace itself.
