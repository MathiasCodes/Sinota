# Project Status

## Current

Package 7 of the backlog defects, needless conflict copies and lost or repeated alerts, is
analysed and specified. Its open task files are in `spec/tasks/`. The implemented fixes wait
for the tests by hand below; the user has passed those of all fixes before.

## Next

Implement the last task of package 7, `FIX-exit-returned-id`, as a simple bugfix.

After it, the user decides on package 9, what is left on disconnected drives.

## Waiting for the user

- Set `jobs = 4` under `[build]` in `~/.cargo/config.toml`, so that builds cannot
  exhaust the memory even if an agent forgets the limit in `AGENTS.md`.
- Before the next push, run the full `./check.sh` outside the agent sandbox.
- Test by hand: edit a page, wait for the autosave and change its file outside Sinota right
  after it. The page must show the external text, without a conflict copy. Do the same while
  typing on: one conflict copy must hold your text.
- Test by hand: edit page A, and before the autosave give its file, outside Sinota, a line
  `alias:: B`, where B is another page. One alert must name page and cause, and no conflict
  copy may appear while you type on. After the line is removed, A must show the external
  text and one conflict copy your latest text. Do it again and quit instead: one copy.
- Test by hand: make the terminal so low that the alert box shows only one of two alerts, for
  example with two pages as in the test before. After dismissing it, the other must appear.
- Test by hand: create a new page file outside Sinota with a line `alias:: B`, where B is
  another page. One warning must appear, and none after an unrelated line is added to
  `.gitignore`. After the file is deleted and created again, the warning must appear again.
- Test by hand: type in a page, go on typing over the moment of the autosave and end Sinota
  with `kill -9` right after it. The next start must recover the text, except what was typed
  in the last second, without a conflict copy.
- Run `./check-docker.sh` once; agents have no access to Docker. It has to install
  cargo-deny, and tests which rely on file permissions have to pass or skip as root.
- Decisions: see the first section of the backlog.

## Blockers

None.
