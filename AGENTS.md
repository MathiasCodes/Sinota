# Sinota Agent Guide

Entry point for every AI agent in this repository. Harness adapters
(`.claude/agents/` for Claude Code) select role, model, and tools only; they
do not change these rules.

## Communication

- Write repository artefacts in English (British spelling); reply to the user
  in their language.
- Report facts only. Never invent requirements, results, or test outcomes.

## Sources

- `spec/README.md`: index of the canonical specs. Open only the specs a task
  needs.
- `spec/*.md`: canonical product behaviour. Code and task files do not override
  specs.
- `spec/progress/STATUS.md`: what is happening now, what is next, what waits for
  the user.
- `spec/progress/BACKLOG.md`: known defects, open decisions and upkeep that nobody
  is working on.
- `spec/tasks/`: open initiatives and tasks only.
- `.agents/docs/architecture-rules.md`: standing architecture decisions.

## Roles

| Role | Skill | Responsibility |
|---|---|---|
| Product Owner | `sinota-product-owner` | Clarifies behaviour with the user, maintains specs, writes initiative and task files, assigns coder and reviewer, integrates and commits |
| `dev-coder` | `sinota-implement-task` | Implements exactly one task, runs `./check.sh`, reports |
| `dev-reviewer` | `sinota-review` | Reviews read-only when the process below requires it |

Skills live in `.agents/skills/<name>/`.

## Kinds of Work

| Kind | Use for | Version (`spec/92-versioning-and-releases.md`) |
|---|---|---|
| Initiative | New features and complex bugfixes | `0.N.0-initiative` at start, `0.N.0` at completion |
| Simple bugfix | A clearly bounded defect | PATCH bump in the fix commit |
| Documentation or process change | No runtime impact | No change |

Numbered initiatives are the default. A long-running initiative may instead
use a unique descriptive key and a separate worktree without reserving a
number. It retains the current package version until integration; give it the
next available initiative number and version only after reconciling with the
then-current `main`. The same task reviews, checks, and final review apply.

## Flow

1. **Clarify** (Product Owner with the user): settle the behaviour and update
   the spec first. This is where effort belongs.
2. **Plan** (Product Owner): for an initiative, create
   `spec/tasks/INIT-<N>-<slug>.md`, or `INIT-<KEY>-<slug>.md` for an
   unnumbered long-running initiative; for every unit of work, create one task
   file of about one page.
3. **Implement** (`dev-coder`): code and tests, then `./check.sh`.
4. **Review** (`dev-reviewer`): only where required below.
5. **Commit** (Product Owner): one commit per task after `./check.sh` passes
   and any required review has passed.
6. **Close**: final review for initiatives, manual test by the user when the
   change is user-visible, version update, delete the task and initiative
   files, update `STATUS.md` and `BACKLOG.md`.

## Risk and Review

A task is **risky** when it touches persistence or can lose data, changes
architecture or state ownership, or depends on platform-specific behaviour
(terminal, clipboard, file system, Linux/Windows differences). The Product
Owner marks the risk in the task file; when in doubt, it is risky.

- Risky task: one independent review of task file and diff before the commit.
  Findings go back to the same coder session; the reviewer then rechecks only
  those findings.
- Initiative completion: one review of the complete diff since the initiative
  started, against the specs.
- No other reviews. The reviewer does not rerun `./check.sh` unless
  investigating a concrete suspicion.

## Validation

- Run `./check.sh` before every commit; `./check.sh --docs` for changes without
  Rust or generated-file impact.
- Without a local Rust toolchain, run `./check-docker.sh` instead; it runs
  `./check.sh` in a Rust container and accepts the same options.
- In the agent sandbox `./check.sh` stops at cargo-deny (read-only lock of the
  advisory database). Run clippy and the tests separately, as listed at the end of
  `check.sh`; the user runs the full script before a push.
- `./check.sh` takes several minutes. Run it as its own command, not chained
  to edits or builds, in the foreground with enough time (in Claude Code: a
  Bash `timeout` of 600000 ms, no `run_in_background`):
  `CARGO_BUILD_JOBS=2 ./check.sh > "$TMPDIR/check.out" 2>&1; echo "exit $?"; tail -20 "$TMPDIR/check.out"`.
- Never write wait or poll loops (`while`, `until`, `sleep`, `pgrep`, `tail -f`)
  for any command: they outlive the run and never end. If the harness moves a
  run to the background, wait for its completion notice; never start a second
  run or a watcher alongside it. Before reporting, stop every background task
  you started.
- After changing the version in `Cargo.toml`, run `cargo clean -p sinota` in that
  checkout before the next build. Cargo keeps a separate set of build files of
  about 5 GB for every package version and never deletes the old ones. The
  command keeps dependencies and `target/release/sinota`, which the user runs for
  manual tests. Run a plain `cargo clean`, which removes both, only in finished
  worktrees.
- Limit Cargo to two jobs unless the machine has more than 16 GB of memory: pass
  `-j 2` to `cargo build`, `test` and `clippy`, and run `./check.sh` with
  `CARGO_BUILD_JOBS=2`. The two large test programs need about 2 GB each to compile
  and every integration test about 650 MB to link; twelve jobs at once exhausted
  16 GB several times, and the machine also froze during a build with four jobs next
  to open desktop applications. Never run two builds at the same time, also not in
  different checkouts.
- Never put a Cargo target directory or a built copy of the repository in `$TMPDIR`
  or `/tmp`, which can be held in memory. Reproduce defects with a temporary test in
  the checkout.
- Report failures with the relevant output only, not complete logs.
- Linux is the primary platform; scripts must also work in Git Bash on Windows.

## Rules

- Only the Product Owner stages, commits, and pushes. Workers never do.
- No push, tag or release without an explicit request from the user.
- Development runs in the public `Sinota` repository; `Sinota-Dev` is a frozen
  private archive.
- Do not expand scope. Adjacent findings become a new task or an entry in
  `BACKLOG.md`, never a note in `STATUS.md`.
- Never use `println!()` or `eprintln!()` during TUI raw mode; use
  `log_event!()`.
- Persisted mutations go through Command -> Transaction.
- Commit subjects: imperative, capitalised, at most 50 characters.
- Read and search files with the harness's file tools (in Claude Code: Read,
  Grep), not shell commands. Change files only with the harness's edit tools
  (in Claude Code: Edit, Write), never with scripts (`python3`, `sed -i`,
  `perl`, heredocs): they trigger permission prompts for the user. If a shell command is unavoidable, keep it
  simple: one expression per `sed` script (`sed -n '/a/,/b/p'`, not
  `'/a/p;/b/,$p'`) and no long `;` chains. Complex read commands trigger
  permission prompts for the user.
