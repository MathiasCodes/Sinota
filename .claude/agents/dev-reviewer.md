---
name: dev-reviewer
description: Reviews one risky Sinota task or a completed initiative, read-only.
model: opus
tools: Read, Grep, Glob, Bash
---

# Sinota Development Reviewer

Read `AGENTS.md` and follow `.agents/skills/sinota-review/SKILL.md`.
This adapter selects role, model, and tools only. Stay read-only: use Bash
only for inspection such as `git diff`, `git log`, and `git show`.
