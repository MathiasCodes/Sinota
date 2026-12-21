# Public Alpha Readiness (Initiative 188)

## Depends on

- `11-data-integrity.md`, `15-configuration.md`, `92-versioning-and-releases.md`
- `95-persistence.md`, `96-file-reload.md`, `97-workspace-management.md`
- `147-mountable-markdown-directories.md`, `180-task-cockpit.md`

## 1. Goal and Release Boundary

Prepare a public, explicitly experimental pre-1.0 Sinota Alpha suitable for
ongoing note-taking: document the Markdown format Sinota writes today and
close the known paths to silent data loss. The Alpha promises no format
stability; users are advised to keep backups or version control. The
application version `0.N.P` is independent of the workspace data-format
version.

Development moves completely to the public `Sinota` repository, which then
is the only development repository. Its current content (a root commit
with `LICENSE`, 2026-03-08) is replaced by a snapshot of `Sinota-Dev` as a
new root commit. The private history is not transferred; `Sinota-Dev`
stays private as a frozen archive after the switch. The snapshot contains
everything the development flow needs (code, tests, specs, agent guide and
skills, check scripts, CI), minus the excluded paths of §7.

This initiative does not authorise public pushes, tags, releases, or the
force-push that replaces the public history. Publication requires the user's explicit approval after review.

## 2. Alpha Criteria

1. Native Markdown v1 documented as current behaviour, with versioned
   fixtures and executable round-trip tests.
2. No silent data loss on the known paths: external-edit conflicts, failed
   system trash, competing staged saves and platform-reserved page names.
   Duplicate block IDs follow `95-persistence.md` §10.3.
3. A workspace format marker that stops an older Sinota from opening a
   newer workspace format.
4. An audited snapshot for the public repository in which the complete
   development flow works, with Linux/Windows CI and accurate documentation.
5. A public release workflow that publishes prebuilt Windows x64 and Linux
   x64 binaries as a GitHub release (`92-versioning-and-releases.md` §6).

## 3. Native Markdown Format v1

Publish `docs/markdown-format.md` as the user-facing description of the
format, derived from `95-persistence.md` and the existing parser/serializer.
v1 describes what Sinota reads and writes today; tolerated malformed or
foreign syntax is documented as tolerated, not promised.

Cover, with positive and negative examples:
- `pages/*.md`, `journals/YYYY_MM_DD.md`, optional year directories,
  content roots, page-key escaping and supported filenames.
- Bullet blocks, canonical four-space indentation, continuation lines,
  fenced snippets and `key:: value` page properties (not YAML).
- Optional permanent `id:: UUID`, `((UUID))` references and page aliases.
- Reserved lowercase `id::` (valid UUID) and `collapsed::` block metadata
  outside fenced snippets versus ordinary block-text properties such as
  `due::`, `priority::`, `template::` and unknown keys. Invalid `id::`
  values remain block text.
- Allowed normalisation, including indentation and line-ending handling.

Valid native v1 content remains readable in later versions or is converted
by an explicit safe migration. Unknown ordinary properties remain text and
are preserved. Persistent references must not silently change target.
Arbitrary third-party Markdown is not guaranteed to survive a save.

**Product decision 2026-10-31:** Keep `id::` and `collapsed::` reserved
for block metadata; all other properties remain ordinary block text.

**Product decision 2026-11-01:** Native v1 code fences open and close with
exactly three backticks, optionally with a language identifier on the
opening line. Tilde fences or longer backtick delimiters remain foreign
syntax; tolerant parsing of them does not establish a compatibility promise.

**Product decision 2026-11-01:** Native page content begins directly
with a `- ` block or with valid `key:: value` / `key::` frontmatter
lines and blank separators before that block. Free-standing headings
or prose in the preamble are foreign Markdown. Existing tolerant
parsing remains for backwards compatibility, without a native v1
compatibility promise for such input.

**Product decision 2026-12-07:** Foreign Markdown in mounted roots stays
writable. Opening a file never rewrites it. The Alpha does not detect or
block saves that would normalise or lose foreign constructs; the
documentation names this limit and recommends version control or backups
for mounted foreign Markdown. Save guards may follow after the Alpha.

## 4. Workspace Format Marker

`.sinota/workspace.toml` with `format_version = 1`; no per-page format
frontmatter. Owning specification: `97-workspace-management.md` §2.6.

- A workspace without the marker is an existing v1 workspace, not an empty
  one; Sinota adds the marker when opening it, without changing any page.
- A supported version opens normally.
- A newer or unreadable `format_version` stops the workspace from opening,
  with an actionable message. Nothing in it is written.

Version fields of other sidecar files (mounts, recovery, UI state) are out of
scope for the Alpha; they are covered by the workspace marker.

## 5. Data-Integrity Invariants

Contradictions in older domain specs (notably `96-file-reload.md` §4.3 and
`95-persistence.md` §7.3) must be resolved in those specifications
**before** runtime changes.

1. **IDs:** Permanent block IDs are unique across loaded pages, mounts
   and recovery overlays. Duplicates are repaired as specified in
   `95-persistence.md` §10.3: the first occurrence keeps the ID, every later
   occurrence becomes a temporary copy, no block is lost, `((id))` references
   keep their target and each repair is logged. The next regular save of the
   copy's page no longer writes its `id::` line.
2. **External edits:** If both local dirty and disk versions diverge from the
   agreed base, ordinary save/autosave must not overwrite either version.
   Sinota saves the local version as a conflict copy, loads the disk version
   and tells the user (`96-file-reload.md` §4.3); a merge UI is not required.
3. **Atomic saves:** Staging paths are unique per save attempt; a save never
   removes another save's staged file. Failed staging does not truncate the
   destination.
4. **Deletion:** When the default system-trash operation fails, abort delete.
   Permanent deletion requires the explicit hard-delete strategy.
5. **Page names:** Names that cannot be stored on a supported platform
   (forbidden characters, Windows-reserved basenames such as `CON` or `NUL`)
   fail clearly on create and rename before anything is written
   (`95-persistence.md` §7.1). Trailing dots or spaces are allowed, as the
   `.md` suffix keeps such filenames valid.

## 6. Tests and Evidence

Versioned fixtures for the native structure, journals, links, task
properties, Unicode, aliases, file naming and unknown properties, tested by
semantic load-save-load through the real persistence path. Each safety task
adds its own failure-path tests. Risky tasks require independent review and
`./check.sh` evidence; test Linux and Windows paths.

## 7. Repository Switch and Infrastructure

The snapshot is built from the tracked files of one identified `Sinota-Dev`
commit (never from untracked or ignored files), minus a reviewed exclusion
list of personal or obsolete paths. Before the snapshot is cut, `Sinota-Dev`
is made self-consistent for a single public repository: no references to a
separate private repository, no private release machinery, no
`sync-public-repo.sh`. `./check.sh` must pass on the snapshot itself.

A one-time migration script builds the snapshot as a single new root commit
in a local checkout of the public repository, shows the complete file list
and the diff against the current public tree first (dry run), never pushes,
and never replaces the public `.git/`.

Audit the **snapshot**, plus the existing public-repository history, for
credentials, personal content (names, e-mail addresses, absolute paths,
private notes in specs), licence and dependency issues. Add public CI, a
public release workflow for prebuilt binaries (`92-versioning-and-releases.md`
§6), and accurate README/SETUP/SECURITY/CONTRIBUTING documents.
Preparing the workflow must not publish a release.

Public commits record the author identity from the Git configuration; the
user sets the intended public address before the first public commit.

## 8. Open Product Decisions

None.

**Decided 2026-12-07:** The first Alpha ships prebuilt binaries for
Windows x64 and Linux x64 as GitHub releases of the public repository. The snapshot replaces the public
`LICENSE`-only history as a new root commit; the force-push needs the
user's approval at publication. `LICENSE` states no copyright year.

**Decided 2026-12-10:** The public identity is the GitHub handle
`MathiasCodes`: it is the `LICENSE` copyright holder and the author name of
the snapshot commit, with the account's GitHub `users.noreply` address.

**Decided 2026-12-08:** There will be one repository: development moves
completely to the public `Sinota` repository. The private history is not
transferred, because private data in it cannot be ruled out; `Sinota-Dev`
remains a private archive. This supersedes the separate private
development and public distribution repositories.

## 9. Completion

An initiative-wide review, `./check.sh`, actual Linux/Windows evidence (a
`cargo test --locked` run on Windows with Git Bash on `PATH`, recorded before
closing) and the user's manual test of a **backed-up real workspace** are required.
A migration-ready, audited snapshot is the outcome; the push and the switch
of development to the public repository are a later decision.
