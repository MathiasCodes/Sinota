# Project Status

## Current

The fixes of package 9, what was left on disconnected drives, are implemented. Scenarios with
a drive have replaced the tests by hand (`tests/user_scenarios_pty/`) and have passed on Linux
and Windows.

## Next

Two tests of the file watcher failed in the first run of the CI on Windows for these commits.
They expected what only Linux does, and are corrected. The next run has to confirm that.

## Waiting for the user

- Push, so that the CI runs again on Windows. Agents cannot read its log.
- Read the English and German text of the dialog which asks before a new workspace is created
  at a start without the drive (`confirm_missing_message` in `locales/`).
- Run `./check-docker.sh` once; agents have no access to Docker. It has to install
  cargo-deny, and tests which rely on file permissions have to pass or skip as root.
- Decisions: see the first section of the backlog.

## Blockers

None.
