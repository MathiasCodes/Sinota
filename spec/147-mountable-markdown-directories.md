# Mountable Markdown Directories

## Depends on
  - 15-configuration.md (configuration loading conventions)
  - 60-content-formatting.md (page-link syntax)
  - 61-indexing-links-backlinks.md (page links, aliases, backlinks)
  - 65-link-navigation.md (follow-link behavior)
  - 66-page-link-autocomplete.md (page autocomplete)
  - 67-navigation-history.md (history targets)
  - 75-backlinks-ui.md (backlink rendering)
  - 80-journal-model.md (journals remain workspace-local)
  - 95-persistence.md (Markdown file loading and saving)
  - 97-workspace-management.md (active workspace lifecycle)

---

## 1. Goals & Non-Goals

### Goals
- Allow one active workspace to mount any number of external Markdown
  directories.
- Give every mount a user-defined alias, such as `kb` for
  `~/notes/knowledge`.
- Treat mounted Markdown pages as ordinary read-write pages for editing,
  saving, rename, delete, navigation, backlinks, Quick Open, and page-link
  autocomplete.
- Keep page-link syntax unchanged: `[[Page Name]]` remains the canonical link
  format.
- Require page-link targets to be globally unambiguous across the active
  workspace and all mounted directories.
- Preserve workspace separation: private and work workspaces remain separate
  repositories while both can mount the same knowledge repository.

### Non-Goals
- Read-only or permission modes for mounts.
- Namespaced link syntax such as `[[kb:Page Name]]`.
- A full workspace inside a mount: mounted directories do not have journals,
  workspace-local UI state, recent targets, or terminal-title identity.
- Cross-workspace link rewrites for workspaces that are not currently open.
- AI egress/privacy policy. Mounts are a storage and navigation feature only.

---

## 2. Conceptual Model

A Sinota workspace is the user's active working context. It owns journals,
workspace-local UI state, and the local normal-page directory.

A mount is an additional **content root**:

```text
active workspace
  local normal pages: <workspace>/pages/
  local journals:     <workspace>/journals/
  mounts:
    kb:               ~/notes/knowledge/
    team:             ../shared-team-notes/
```

All loaded pages share one in-memory document and one global `PageKey`
namespace. The mount alias identifies the owning content root for display,
diagnostics, file watching, and persistence. The alias does not participate in
link resolution in this initiative.

---

## 3. Mount Configuration

Mounts are configured per workspace in:

```text
<workspace>/.sinota/mounts.toml
```

Format:

```toml
version = 1

[mounts.kb]
path = "~/notes/knowledge"

[mounts.team]
path = "../shared-team-notes"
```

Rules:
- Missing `mounts.toml` means no mounts.
- The file is workspace-local configuration, not global configuration and not
  UI state. It may be versioned by the user's workspace repository if desired.
- `version` defaults to `1` when omitted.
- Mount aliases MUST be unique.
- Mount aliases MUST contain only ASCII letters, ASCII digits, `_`, and `-`,
  and MUST NOT be empty.
- Mount paths MAY be absolute.
- On Linux/macOS, a leading `~` resolves to the current user's home directory.
- Environment variables are expanded using the same conventions as workspace
  path resolution.
- Relative mount paths resolve against the active workspace root.
- A mount path MUST resolve to an existing readable directory.
- The same canonical directory MUST NOT be mounted more than once in the same
  workspace, even under different aliases.
- A mount path that resolves to the active workspace root is invalid.

Invalid mount configuration is a workspace-open error. Sinota MUST surface a
clear user-visible error and MUST NOT continue with a partially mounted
document.

---

## 4. File Discovery

### 4.1 Local Workspace Files

Local workspace discovery remains unchanged:
- journal pages are loaded from the configured journal directory
- normal pages are loaded from the configured pages directory
- root-level `.md` files are loaded for backward compatibility

### 4.2 Mounted Files

Each mount is scanned recursively for `.md` files. Subfolders which the user has no
permission to read are left out, for example `lost+found` if the mount is the root of a
drive (`95-persistence.md` §2.1).

Mounted files are loaded as normal pages. They are not journal pages even when
their filename looks date-like.

The page display name is derived from the Markdown file stem using the same
normal-page filename rules as workspace-local normal pages. Directory names
inside the mount do not namespace the page. Therefore:

```text
kb/tools/Ripgrep.md
kb/articles/Ripgrep.md
```

is a duplicate page-name error.

When `persistence.respect_gitignore` is enabled, Sinota MUST apply gitignore
filtering independently per content root:
- the active workspace root uses the workspace-root `.gitignore`
- each mount root uses that mount root's `.gitignore`

Each filter applies only within its own root.

---

## 5. Global Uniqueness

Sinota MUST validate global page-link uniqueness after loading local workspace
pages and all mounted pages.

The validation set includes:
- page keys derived from local normal pages
- page keys derived from local journal pages
- page keys derived from mounted pages
- page aliases from local and mounted normal pages

Duplicate page keys are fatal.

Alias collisions are also fatal for this initiative. This includes:
- two pages declaring the same alias
- an alias matching another page's real page key
- an alias matching a journal page key

Fatal duplicate errors MUST include enough context to fix the issue:
- conflicting canonical page key or alias
- each conflicting source path
- each conflicting content root alias (`local` for the active workspace)

This intentionally tightens the earlier alias behavior from
`spec/95-persistence.md` for mounted documents. Link resolution must be
unambiguous when mounts are active.

---

## 6. Page Origin And Persistence

Each loaded page MUST carry its owning content root:

```text
local workspace normal page
local workspace journal page
mounted page from alias "kb"
mounted page from alias "team"
```

Persistence writes a page back to its owning root:
- local normal pages save to the configured local pages directory
- local journal pages save to the configured local journal directory
- mounted pages save back to their original mounted Markdown file

Mounted pages are read-write in this initiative. The same mutation commands
that work for local normal pages MUST work for mounted pages unless explicitly
excluded below.

### 6.1 Rename

Rename is allowed for local and mounted normal pages. It remains disallowed for
journal pages.

Renaming a mounted page renames the file inside that mount, preserving the
file's current parent directory within the mount root. Link rewriting applies
across the currently loaded document: local pages, local journals, and all
mounted pages. Sinota does not rewrite links in other workspaces that are not
currently open.

The rename target key MUST pass global uniqueness validation before any file or
in-memory mutation occurs.

### 6.2 Delete

Delete is allowed for local normal pages, mounted pages, and local journal
pages. Deleting a mounted page removes the file from the mounted directory via
the configured page-delete strategy.

### 6.3 Move To Another Workspace

`MovePageToWorkspace` remains scoped to local normal pages in this initiative.
Mounted pages are excluded because a mount is not itself a Sinota workspace.

### 6.4 Creating New Pages

Implicit page creation remains flow-specific:
- Following a virtual `[[Page Name]]` from a local workspace page creates the
  new page in the active workspace's local normal pages directory.
- Following a virtual `[[Page Name]]` from a mounted page creates the new page
  in that mounted page's owning mount root.

Choosing a mount as the target for other new-page creation flows is a future
extension.
External tools, including AI agents, may still create Markdown files directly
inside a mounted directory; Sinota imports them through the mount file watcher.

### 6.5 Assets

Asset management is content-root-local in this initiative.

- Local pages use the active workspace's configured asset directory.
- Mounted pages use the same configured asset directory name inside their
  owning mount root.
- Clipboard image paste on a mounted page writes the image file into that
  mount's asset directory and inserts a workspace-relative Markdown image link
  that resolves inside the mount root.
- If the asset directory does not yet exist inside the owning content root,
  Sinota creates it on demand.

Mounted asset roots are part of the mounted structure and travel with the
mount. A mounted knowledge directory can therefore contain both pages and the
asset directory those pages reference without depending on the active
workspace root.

---

## 7. Navigation, Search, And UI

Mounted pages participate transparently in:
- page-link following
- block-reference following
- Quick Open page results
- content search results
- page-link autocomplete
- backlinks
- navigation history
- pinned and recent targets

Because page keys are globally unique, existing history and view targets MAY
continue to use `PageKey` as their page identity. UI surfaces that show
multiple page candidates SHOULD include the content-root alias as secondary
metadata, for example:

```text
LLM Tools    kb
Project X    local
```

Backlinks are computed across the full active document. A mounted knowledge
page may therefore show backlinks from the local private/work workspace and
from other mounted pages loaded in the active workspace.

---

## 8. File Watching And External Edits

Sinota MUST watch the active workspace root and every configured mount root.

File events from a mount root are resolved against that mount's content root
before entering the reload/import pipeline. Externally created `.md` files in a
mount are imported as mounted normal pages and must pass global uniqueness
validation before becoming visible in the document. Files in the mount's asset
directory (§6.5) are never pages, neither on startup nor when they appear later.

If the drive of a mount is disconnected while Sinota runs, its pages stay loaded and
nothing is written into the folder left behind. Once the drive is connected again, Sinota
watches the mount again (`96-file-reload.md` §4.2).

For mounted roots, event routing MUST use both canonical page key and event path
identity:
- A create/rename event for a mounted `.md` file whose event path does not match
  any existing page origin path MUST be treated as an import candidate, even if
  another loaded page already has the same canonical page key.
- A modify event for an already loaded mounted page MUST match by both page key
  and owning mounted relative path. If key-only matching is ambiguous, Sinota
  MUST treat the event as an import/duplicate-check candidate rather than
  reloading an arbitrary existing page.
- If an event indicates that a mounted page moved to a different relative path
  in the same mount root, Sinota MUST update the page-origin path metadata
  before subsequent reload/save decisions so persistence and external-change
  detection target the new file path.
- This metadata-only path update MUST NOT emit a user-facing flash message.

If an external file creation or rename introduces a duplicate page key or alias,
Sinota MUST reject that import, keep the existing document unambiguous, and
surface a persistent warning or error.

When duplicate-key or duplicate-alias import is rejected for a mounted event,
Sinota MUST keep the existing in-memory page untouched and MUST surface enough
context to resolve the conflict (at minimum: canonical key/alias, existing page
source path, and conflicting event path).

---

### 8.1 Foreign Markdown safety

Mounted Markdown pages remain editable and writable by default, including
files not originally created by Sinota. There is no mount-level read-only
toggle, unlock action or new approval dialogue.

Opening/importing an external file MUST NOT itself cause a content rewrite.
Saving a page re-serialises it in the native format; constructs outside
that format may be normalised or lost. Saves are not guarded against this;
keep mounted foreign Markdown under version control or backed up.

Sinota does not promise lossless support for arbitrary third-party Markdown.
The native v1 contract and known limitations are documented by initiative
188 in `docs/markdown-format.md`. External concurrent edits remain subject
to the separate conflict rules in `96-file-reload.md`.

---

## 9. Git Integration Boundary

Mounts are content roots for Git integration purposes as specified in
`spec/85-git-integration.md`.

When Git integration is enabled, Git status and Git operations apply
independently to the active workspace root and every configured mount root that
is itself a Git repository. A mount repository participates even when the active
workspace root is not a Git repository.

Mounts remain non-workspace content roots:
- they do not get workspace switcher identity, journals, terminal-title state,
  or workspace-local UI state;
- they may still participate in Git status, fetch, pull/rebase, commit/push,
  and autosave-triggered Git sync when they are Git repositories;
- Sinota does not automatically maintain `.gitignore` files inside mount
  repositories.

---

## 10. Acceptance Criteria

- A private workspace and a work workspace can each mount the same knowledge
  directory via alias `kb`.
- Links from local pages to mounted pages use ordinary `[[Page Name]]` syntax.
- Follow Link, Quick Open, autocomplete, backlinks, and navigation history treat
  mounted pages like local pages.
- Editing a mounted page saves the original Markdown file in the mounted
  directory.
- Duplicate page names across local pages, journals, aliases, and mounted pages
  block workspace opening with a clear error.
- Mounted pages are always read-write; no read-only mode exists in this
  initiative.
- External create/rename collisions in mounted roots do not silently reload an
  unrelated existing page with the same canonical key; they are rejected through
  duplicate import validation with clear conflict context.
