# Development Setup

How to build and check Sinota from source. For installing a prebuilt binary,
see `README.md`.

## Toolchain

- Rust 1.92 or newer (`rust-version` in `Cargo.toml`), edition 2024. CI uses
  1.92.0.
- `rustfmt` and `clippy` components (needed by `./check.sh`).
- `cargo-deny` (CI uses 0.22.3; needs Rust 1.95 or newer to build from
  source, so prefer a prebuilt package): `./check.sh` runs
  `cargo deny check licenses advisories` and needs network access to fetch the
  advisory database.
- `bash` 4+ and `git`. On Windows, use Git Bash for the check scripts.
- Optional on Linux Wayland: `wl-clipboard` for reliable clipboard behaviour.
- Optional: Docker, to run the checks in a Rust container without a local
  toolchain.

## Build and Run

```bash
cargo build
cargo run
```

## Checks

Run the repository checks before proposing a change:

```bash
./check.sh          # full checks, takes several minutes
./check.sh --docs   # documentation-only changes
./check-docker.sh   # the same checks in a Rust container
```

`./check.sh --help` lists all options. CI (`.github/workflows/ci.yml`) calls
the shared workflow of
[release-tools](https://github.com/MathiasCodes/release-tools): it runs the
checks on Linux and builds and tests on Windows and Linux.

## Versions

- The application version in `Cargo.toml` is `MAJOR.N.PATCH` with the
  initiative number `N`, and is independent of the workspace data format
  version (`format_version = 1` in `.sinota/workspace.toml`).
- A completed release has a plain version such as `0.190.0`; an initiative in
  progress carries a `-initiative` suffix. See
  `spec/92-versioning-and-releases.md`.

## Releases

Releases are built by the shared release workflow of
[release-tools](https://github.com/MathiasCodes/release-tools). With a
completed version committed on `main` (`Cargo.toml` and `Cargo.lock`), tag
and push:

```bash
git tag -a v0.190.0 -m "Release 0.190.0"
git push origin v0.190.0
```

The workflow checks the tag against the package version, builds and tests
Windows x64 and Linux x64 from the tagged commit, and publishes both packages
with `SHA256SUMS` as a GitHub release. If a run fails, delete the draft
release (if any) and the tag (`git push --delete origin v0.190.0`,
`git tag -d v0.190.0`), fix the cause and tag again.

`ci.yml` and `release.yml` pin release-tools to a commit SHA. To take over a
new release-tools version, replace the SHA and its comment in both files.

## Repository Layout

- `src/`: application code (headless core and TUI frontend).
- `tests/`: integration tests and the versioned Markdown fixtures in
  `tests/fixtures/markdown-v1/`.
- `docs/`: user-facing documentation, including `docs/markdown-format.md`.
- `spec/`: canonical product specifications (`spec/README.md` is the index).
- `AGENTS.md`: the guide for AI agents working in this repository.
- `COMMANDS.md`, `STANDARD_KEYMAP.md`, `keymap.example.toml`: generated
  references; `./check.sh` verifies they are up to date.
