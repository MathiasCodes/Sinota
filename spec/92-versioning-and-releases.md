# Versioning and Release Policy

## 1. Goals And Non-Goals

Define predictable version transitions, keep package/version displays synchronized, and provide versioned releases started by a version tag. This does not specify automatic release publication on branch pushes, changelog format, or general branching.

## 2. Version Model

Versions have the form `MAJOR.N.PATCH`. `N` is always the number of the delivered initiative: delivered initiative `N` uses `MAJOR.N.0`, and an active numbered initiative uses `MAJOR.N.0-initiative`; Git commits identify intermediate states. `N` is not reset when MAJOR increases (for example `1.205.3` is followed by `2.206.0`). This deliberately deviates from Semantic Versioning, which resets MINOR on a MAJOR increase; ordering stays correct because `N` only grows. MAJOR remains `0` until explicitly declaring `1.0.0`. `Cargo.toml` is the application-version source.

## 3. Kinds of Work

### 3.1 Initiatives

New features and complex bugfixes are initiatives. For a numbered initiative,
set `0.N.0-initiative` at the start and keep that version unchanged through its
task commits. At completion, after the user's manual test where one is
required, set `0.N.0`.

For an explicitly long-running parallel initiative, the Product Owner MAY
instead start an unnumbered initiative with a unique descriptive work key in
its own branch and worktree. Do not reserve `N` or bump the package version for
this provisional work. Use `INIT-<KEY>-<slug>.md` and `<KEY>-<letter>-<slug>.md`
for its open plan and tasks, with a matching unnumbered canonical feature spec.
Keep the package version aligned with the current `main` when incorporating
changes from `main`; do not publish a release from the provisional branch.
Task-sized commits, validation and risk-based reviews remain mandatory.
Before integration, reconcile the complete work against the then-current
`main`, give it the next available `N`, rename its open plan, task and feature
spec references, set `0.N.0-initiative` in the manifest and lockfile, and
validate the final integrated state. Complete it as `0.N.0` only after the
normal initiative review and acceptance gates. Do not rewrite existing Git
history merely to change provisional task identifiers.

### 3.2 Simple Bugfixes

A simple bugfix without an initiative increments PATCH in its fix commit.

### 3.3 Changes Without Runtime Impact

Documentation, planning, process, and test-only changes do not change the version unless explicitly requested. An initiative start or completion may synchronize the version after intervening bugfixes.

### 3.4 Major Version

MAJOR changes only by explicit decision, never as a side effect of other work. Moving to `1.0.0` requires an explicit release decision. After `1.0.0`, an increase signals incompatible changes to configuration, keymaps or data formats.

## 4. Version Transition Points

1. Numbered initiative start: `MAJOR.N.0-initiative`.
2. Initiative task commits: unchanged.
3. Initiative completion: `MAJOR.N.0`.
4. Simple bugfix: PATCH bump.

An unnumbered long-running initiative defers point 1 until its integration
preparation; it is not a release-version transition while provisional.

No other event changes the package version. Example: numbered initiative 153 starts `0.153.0-initiative`, stays there through its tasks, completes as `0.153.0`; a later simple bugfix produces `0.153.1`.

## 5. Package Synchronization

Synchronize `Cargo.lock` with `Cargo.toml` whenever a version change requires it, and verify that the user-visible version derives from the package.

## 6. Public Release

- Releases of the public `Sinota` repository are built by the shared release
  workflow of `MathiasCodes/release-tools` (`rust-release.yml`), called from
  `release.yml`. It publishes prebuilt Windows x64 and Linux x64 binaries as
  one GitHub release and uses no secrets, private paths or tokens other than
  the run's own `GITHUB_TOKEN`.
- A release starts when a maintainer pushes the tag `v<version>`. The tagged
  commit must be on the default branch, the tag must match the `Cargo.toml`
  version, and `Cargo.lock` must carry the same `sinota` version. Only a
  completed version (without suffix) is tagged; an active `-initiative`
  version is never tagged.
- A release that already exists for the tag, including a draft, causes the
  run to fail; a previous release is never overwritten or updated. Immutable
  releases are enabled for the repository.
- Each platform is built from the tagged commit with the locked release
  profile on its native runner (Windows: `windows-latest` with MSVC; Linux:
  `ubuntu-24.04`), and `cargo test --locked` passes on each platform before
  that platform's package is built. `sinota --version` must print
  `sinota <version>`. The Windows executable must not import
  `VCRUNTIME140.dll`; `build.rs` links the VC++ runtime statically.
- The Windows package is `sinota-<version>-x86_64-pc-windows-msvc.zip`, the
  Linux package `sinota-<version>-x86_64-unknown-linux-gnu.tar.gz`. Each
  contains the executable, `README.md` and `LICENSE` at its root. The release
  also carries `SHA256SUMS` for both packages.
- The workflow first creates a draft release with all packages and publishes
  it only after every platform has succeeded. Releases are regular GitHub
  releases, not pre-releases, also while MAJOR is `0`. A failed run leaves at
  most a draft and the tag; the maintainer deletes both, fixes the cause and
  tags again.
- README explains how to download and run a GitHub release without
  installing Rust, and states the Linux binary's runtime requirements.
- Every action and reusable workflow used by a workflow in
  `.github/workflows/` (release and CI, including the release-tools
  workflows) is pinned to a full 40-character commit SHA, followed by a
  comment naming the tag or branch it was taken from. Tags and branches are
  never used as the reference; updating means replacing the SHA and comment.
  CI and release use the same release-tools commit.
