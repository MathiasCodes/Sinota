# Project Status

## Current

Package 7 of the backlog defects, needless conflict copies and lost or repeated alerts, is
analysed and specified. Its open task files are in `spec/tasks/`. The implemented fixes wait
for the tests by hand below; the user has passed those of all fixes before.

## Next

Implement the tasks of package 7 in this order, each as a simple bugfix:

1. `FIX-copy-if-loadable`
2. `FIX-lost-notice`
3. `FIX-rejected-file-warning`
4. `FIX-recovery-own-save`
5. `FIX-exit-returned-id`

After it, the user decides on package 9, what is left on disconnected drives.

## Waiting for the user

- Set `jobs = 4` under `[build]` in `~/.cargo/config.toml`, so that builds cannot
  exhaust the memory even if an agent forgets the limit in `AGENTS.md`.
- Before the next push, run the full `./check.sh` outside the agent sandbox.
- Test by hand: edit a page, wait for the autosave and change its file outside Sinota right
  after it. The page must show the external text, without a conflict copy. Do the same while
  typing on: one conflict copy must hold your text.
- Run `./check-docker.sh` once; agents have no access to Docker. It has to install
  cargo-deny, and tests which rely on file permissions have to pass or skip as root.
- Decisions: see the first section of the backlog.

## Blockers

None.
