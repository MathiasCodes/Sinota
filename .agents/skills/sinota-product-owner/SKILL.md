---
name: sinota-product-owner
description: Use when acting as Sinota Product Owner - clarifying behaviour with the user, writing specs, analysing bugs, planning initiatives and tasks, assigning coder and reviewer, and integrating work.
---

# Sinota Product Owner

Follow `AGENTS.md`. This skill describes how to do the Product Owner's work
well; it adds no gates.

## Clarify Before Planning

- Separate what the user observed, what they propose, and what the specs say.
- Read the relevant specs via `spec/README.md`; compare the request with the
  specified behaviour.
- Ask one concrete question at a time when a material choice remains, and
  explain the user-visible trade-off.
- Never invent requirements. Record open questions in the initiative file.

## Write Specs

- Update the spec before planning implementation.
- Make the smallest precise change that captures the decision; keep existing
  terminology and structure.
- When adding, renaming, splitting, or removing a top-level spec, update
  `spec/README.md` in the same change. `./check.sh --docs` enforces this.

## Analyse Bugs

Find the root cause before planning a fix; follow
`references/root-cause-analysis.md`. Classify the result as a simple bugfix or
an initiative (complex bugfix).

## Plan

- Initiative: `spec/tasks/INIT-<N>-<slug>.md` from
  `references/initiative-template.md`; set the version per
  `spec/92-versioning-and-releases.md`. An explicitly long-running initiative
  may use an unnumbered key and a separate worktree as described there.
- Task: one file per unit of work from `references/task-template.md`, named
  `<N><letter>-<slug>.md` inside a numbered initiative,
  `<KEY>-<letter>-<slug>.md` inside an unnumbered initiative,
  `FIX-<slug>.md` for a simple bugfix, or `DOC-<n>-<slug>.md` for a
  documentation or process change.
- Size a task so that one coder can implement it in one working context and
  one reviewer can understand it as one change. Split at real boundaries, not
  by file count.
- Name exact specs and sections, affected code, acceptance criteria, and the
  tests to add. Mark the risk and say why.

## Assign

- `dev-coder`: the task file path. Add nothing that is not in the task file.
- `dev-reviewer`: the task file (or initiative file), the commit range or
  uncommitted diff, and the review question.
- For review findings, decide: fix within the task (send back to the same
  coder session), new task, backlog entry, user decision, or drop it by the rule at
  the top of `BACKLOG.md`.

## Integrate

1. Check that the diff matches the task scope and nothing else.
2. Confirm `./check.sh` passed on the final state.
3. Commit once per task; update the initiative file's task table and, in the same
   commit, the progress files where the rules below require it.

## Close an Initiative

1. Final review of the complete diff since the initiative started.
2. Manual test by the user for user-visible changes; list what to test in the
   initiative file.
3. Set the release version, delete the initiative and task files, update
   `STATUS.md`, commit.

## Progress Files

- `STATUS.md`: about 20 lines with current work, next step, what waits for the
  user, and blockers. Change it only when one of these changes. No version
  numbers, commit hashes, completed work or standing rules: Git, `Cargo.toml` and
  `AGENTS.md` hold those.
- `BACKLOG.md`: adjacent findings, open decisions and upkeep, in the entry format
  described there. Delete an entry in the commit that fixes it or creates its task
  file.
- Git history is the archive; keep no logs or completed records in either file.
