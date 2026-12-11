# Versioning and Release Policy

## 1. Goals And Non-Goals

Define predictable pre-release version transitions, keep package/version displays synchronized, and provide manually started versioned releases. This does not specify automatic release publication on pushes, changelog format, or general branching/tagging.

## 2. Version Model

Sinota remains pre-release until explicitly declaring `1.0.0`; major remains `0`. Delivered initiative `N` uses `0.N.0`. An active numbered initiative uses `0.N.0-initiative`; Git commits identify intermediate states. `Cargo.toml` is the application-version source.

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

Nothing bumps MAJOR during pre-release. Moving to `1.0.0` requires an explicit release decision.

## 4. Version Transition Points

1. Numbered initiative start: `0.N.0-initiative`.
2. Initiative task commits: unchanged.
3. Initiative completion: `0.N.0`.
4. Simple bugfix: PATCH bump.

An unnumbered long-running initiative defers point 1 until its integration
preparation; it is not a release-version transition while provisional.

No other event changes the package version. Example: numbered initiative 153 starts `0.153.0-initiative`, stays there through its tasks, completes as `0.153.0`; a later simple bugfix produces `0.153.1`.

## 5. Package Synchronization

Synchronize `Cargo.lock` with `Cargo.toml` whenever a version change requires it, and verify that the user-visible version derives from the package.

## 6. Public Release

- A separate, manually started GitHub Actions workflow (`release.yml`) in the
  public `Sinota` repository publishes prebuilt Windows x64 and Linux x64
  binaries as one GitHub Release. It uses no secrets, private paths or tokens
  other than the run's own `GITHUB_TOKEN`.
- The workflow runs only from the default branch. The release version comes
  from the selected commit's `Cargo.toml`, without changing the package
  version, and `Cargo.lock` must carry the same `sinota` version. Only a
  completed `0.N.P` version is eligible; an active `-initiative` version is
  not.
- The release uses tag `v<version>` at exactly the commit built. An existing
  tag or release with that version causes the run to fail before building;
  it must not overwrite or update a previous release or tag. Both are checked
  through the GitHub API with the workflow token (not anonymous `git
  ls-remote`, which fails in private repositories); only an explicit HTTP 404
  counts as absent.
- Release publication reserves that tag exclusively at the built commit; a
  concurrent tag creation or an inconclusive GitHub lookup fails closed. If
  publication fails after tag creation, leave the tag for manual diagnosis
  rather than deleting or replacing it automatically.
- Each platform is built from the same commit with the locked release profile
  on its native runner, and `cargo test --locked` passes on each platform
  before that platform's package is built. The Windows package is `sinota-windows-x64-<version>.zip`
  containing `sinota.exe` at its root; the Linux package is
  `sinota-linux-x64-<version>.tar.gz` containing `sinota` at its root. Each
  package is verified before publication. A failed build, test run or package
  verification must not create a tag or release; publication requires both
  platform builds to succeed.
- After all builds succeed, the workflow publishes both packages immediately
  as one GitHub **pre-release**, not a draft. The publication job alone has
  write permission. No separate confirmation is required once the workflow
  has been started.
- README explains how to download and run a GitHub Release without
  installing Rust, and states the Linux binary's runtime requirements.
- Every action used by a workflow in `.github/workflows/` (release and CI)
  is pinned to a full 40-character commit SHA, followed by a comment naming
  the tag or branch it was taken from. Tags and branches are never used as
  the reference; updating an action means replacing the SHA and comment.
