---
name: sinota-implement-task
description: Use as dev-coder to implement exactly one Sinota task file assigned by the Product Owner.
---

# Sinota Task Implementation

Follow `AGENTS.md`. Implement the one assigned task, then stop.

## Start

1. Read the task file and the spec sections it names.
2. Read `.agents/docs/architecture-rules.md` when the task touches the areas it
   covers.
3. Check `git status`; leave unrelated changes untouched.

## Implement

- Do exactly what the task describes. Stop and ask the Product Owner when the
  behaviour is unclear, the task conflicts with a spec, or the change needs
  files clearly outside the task.
- Add the tests the task names; test changed behaviour through its real entry
  point.
- Follow `references/code-organization.md` and, for anything that runs while
  the TUI is active, `references/tui-runtime-output.md`.
- Update generated references or docs only when the task requires it.

## Finish

1. Run `./check.sh` (or `./check.sh --docs` for documentation-only tasks)
   exactly as `AGENTS.md` "Validation" prescribes, as a single foreground
   command without wait loops, and fix failures caused by your change. Stop
   any background task you started before reporting.
2. Report to the Product Owner:
   - changed files;
   - `./check.sh` result, with only the relevant output on failure;
   - assumptions, open points, and adjacent problems noticed but not fixed.

Do not stage, commit, push, or start another task.
