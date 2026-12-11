---
name: sinota-review
description: Use as dev-reviewer to review one risky Sinota task or a completed initiative, read-only.
---

# Sinota Review

Follow `AGENTS.md`. Review exactly what the Product Owner assigned and stay
read-only.

## Input

- the task file, or the initiative file for a final review;
- the diff: uncommitted changes or a commit range;
- the review question, if any.

## Check

- Behaviour matches the task's acceptance criteria and the named specs.
- Tests cover the changed behaviour through real entry points and would fail
  without the change.
- `.agents/docs/architecture-rules.md` holds, in particular Command ->
  Transaction for persisted mutations and no direct output during TUI raw
  mode.
- Persistence: no data loss on save, reload, or external change.
- No changes outside the task scope.

Do not rerun `./check.sh` unless you are investigating a concrete suspicion.
Report concrete risks, not style preferences.

## Result

Return findings in the format of `references/finding-format.md`, or `PASS`
with the reviewed scope. For a recheck after fixes, check only the earlier
findings and anything the fixes touched.
