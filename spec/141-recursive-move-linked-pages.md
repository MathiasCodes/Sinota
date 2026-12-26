# Recursive Move Linked Pages

## Depends on
  - `spec/10-core-architecture.md`
  - `spec/20-editor-interaction.md`
  - `spec/40-rendering-pipeline.md`
  - `spec/50-command-model.md`
  - `spec/95-persistence.md`

---

## 1. Goal

Extend the move-to-workspace flow so users can inspect and select linked pages
to move together with the currently open source page.

The selection surface must:
- derive linked pages recursively from outgoing page references
- render the result as a deterministic tree
- allow per-node include/exclude decisions
- support efficient bulk selection controls and scrolling

---

## 2. Scope

### 2.1 In Scope

- Recursive traversal of outgoing page links starting from the currently open
  normal page
- Cycle-safe, duplicate-safe tree derivation for move preview
- Tree rendering inside the move-to-workspace dialog
- Keyboard navigation across tree rows
- Per-node include/exclude toggles
- Two dedicated dialog commands:
  - select all linked pages
  - deselect all linked pages
- Multi-page move execution for the checked subset
- Preservation of the existing placeholder-page option for the root page
- Workspace-local markdown image assets for moved pages

### 2.2 Out of Scope

- Arbitrary graph-editing UX beyond include/exclude selection
- Partial subtree copy between different target workspaces in one run
- Cross-workspace link rewriting
- Persisting linked-page checkbox state across dialog invocations
- Moving arbitrary non-image attachments that are not referenced through
  Markdown image syntax

---

## 3. Recursive Linked-Page Discovery

### 3.1 Traversal Root

The traversal root is the currently open normal page on which the
move-to-workspace dialog was opened.

### 3.2 Traversal Source

Linked pages are derived from recognized outgoing page links already tracked by
Sinota's block-level link extraction/indexing.

Traversal uses only page-link targets:
- `[[Page Name]]`
- Markdown links with wiki target, such as `[Label]([[Page Name]])`

Block references and HTTP links are excluded.

### 3.3 Inclusion Rules

Traversal candidates MUST satisfy all of the following:
- normal page in the current workspace document
- not the root page itself
- not already visited earlier in the same traversal

Journal pages are excluded from traversal and from the rendered tree.
Virtual targets without concrete current-workspace pages are excluded.

### 3.4 Recursion Safety

Traversal MUST be cycle-safe and duplicate-safe:
- each canonical page key appears at most once in the rendered tree
- once a page has been attached anywhere in the tree, later references to the
  same page do not create a second node
- a page becomes "visited" when it is first attached to the tree, not after
  its descendants have been processed
- recursive loops terminate deterministically

### 3.5 Ordering

Traversal uses deterministic pre-order depth-first search starting from the
root page.

Outgoing page-link targets for a page are considered in the same first-seen
order produced by Sinota's existing root-block/block traversal and block-level
link extraction for that page.

The first traversal step that discovers a page determines both:
- the parent under which the page is attached
- the page's final position in the rendered tree

If a later edge reaches a page that was already attached earlier in the same
traversal, that later edge is ignored and does not reparent or duplicate the
page.

If two candidate child pages would otherwise compare equal at the same
discovery step, canonical page key breaks ties.

The same source document state must always yield the same tree order.

---

## 4. Move Dialog Tree UX

### 4.1 Layout

The move-to-workspace dialog continues to show:
- target-workspace path input
- placeholder-page yes/no control for the root page

Below those controls, the dialog adds a scrollable tree section titled for
linked pages.

Above the tree, the dialog shows one short full-sentence explanation that makes
the execution semantics explicit: checked linked pages are moved together with
the root page.

Each visible tree row represents exactly one linked page node and includes:
- tree indentation / branch presentation
- page display name
- a checkbox-like include/exclude indicator

The placeholder-page control uses the checkbox itself as the yes/no indicator.
The label text must not append redundant `Yes` / `No` wording.

The dialog keeps one empty spacer line directly below the placeholder checkbox
before the linked-page explanation line begins.

The dialog does not reserve empty space below the linked-page tree when no
dialog-local validation hint is visible.

### 4.2 Default Checkbox State

The default assumption is optimistic bulk move:
- all discovered linked-page nodes start checked

The root page is always part of the move command and is not represented as a
toggleable tree row.

### 4.3 Navigation

While the dialog is open, users can:
- move focus and selection through the whole dialog with `Up` / `Down`
- toggle the active row with `Space`
- use `Tab` path autocomplete in the target-workspace input, matching the
  existing workspace-switcher path-completion behavior

The tree is read-only apart from include/exclude state.

`Up` / `Down` semantics:
- the keys move between target path input, placeholder toggle, and linked-page
  tree rows as one linear dialog navigation surface
- within the linked-page tree, `Up` / `Down` continue row-wise navigation
- pressing `Up` on the first tree row moves focus to the placeholder toggle
- pressing `Down` on the placeholder toggle moves focus into the first tree row
  when linked pages exist

### 4.4 Bulk Commands

The dialog exposes two dedicated commands:
- `MovePageToWorkspaceSelectAllLinkedPages`
- `MovePageToWorkspaceDeselectAllLinkedPages`

Semantics:
- both commands affect only linked-page tree nodes, never the root page
- select-all checks every currently discovered linked page
- deselect-all unchecks every currently discovered linked page
- both commands are available only while the move-to-workspace dialog is open

### 4.5 Scrolling

The linked-page tree viewport MUST:
- support vertical scrolling for trees longer than the visible tree area
- keep the active row visible during keyboard navigation
- render a scrollbar consistent with other scrollable overlays such as the
  Command List
- keep dialog frame size stable while scrolling or toggling rows

### 4.6 Status Bar Integration

The move-to-workspace dialog does not render its own in-dialog shortcut footer.

While the dialog is open, the global Sinota status bar becomes
move-dialog-aware and shows only the shortcuts that are available for the
current dialog interaction state.

---

## 5. Multi-Page Move Execution

### 5.1 Selected Move Set

On confirm, the move set consists of:
- the root page
- every checked linked-page node

Unchecked linked-page nodes remain in the current workspace.

### 5.2 Execution Semantics

For each selected page, Sinota moves the page into the chosen target workspace
using the existing normal-page filename rules.

The root page continues to honor the placeholder-page option.

Linked pages use remove mode only in this initiative:
- moved linked pages are removed from the source workspace/document after
  successful destination persistence
- no placeholder pages are left behind for non-root linked pages in this
  initiative

If the root page is removed from the current workspace/document because
placeholder mode is off, Sinota should apply one of these behaviors:
- if the target workspace is a mounted directory configured in the current
  workspace mount config, keep the root page open and switch that page's origin
  to the mounted target
- otherwise, restore the most recent valid navigation-history target instead of
  opening an arbitrary remaining page

History semantics for the non-mounted fallback:
- the moved-away root page must not be inserted into forward history as a
  navigable target
- any moved-away linked pages and the moved-away root page are removed from
  back/forward history entries before the history fallback is resolved
- if no valid back-history target remains, Sinota falls back to the existing
  remaining-page/default-page behavior

### 5.3 Collision And Failure Rules

The confirm action MUST validate the full selected move set before mutating:
- no selected page may resolve to a destination file that already exists
- no selected page may conflict with another selected page's destination path
- target workspace path must still differ from current workspace
- no selected page may have a source file which was changed outside Sinota
  (`96-file-reload.md` §4.3)
- if the target workspace path does not exist yet, mutation is allowed only
  after the user explicitly confirms creation in the move-to-workspace dialog

The dialog MUST surface linked-page destination collisions before confirm:
- a linked page whose target file already exists in the resolved target
  workspace starts unchecked
- collision rows cannot be checked by individual row toggle or select-all
- collision rows remain visible in the tree with a localized inline hint so the
  user can decide whether to leave those pages in the source workspace

If any selected page fails validation or persistence, the command must abort
without partial in-memory removal.

### 5.4 Link Semantics

This initiative does not rewrite page links.
Moved pages keep their existing content exactly, including links to pages that
were not selected.

### 5.5 Asset Semantics

Move-to-workspace must also handle workspace-local assets referenced through
Markdown image syntax in moved pages:
- `![alt](assets/file.png)`
- `![alt](../assets/file.png)`
- other relative Markdown image targets that resolve to local files inside the
  current workspace

Rules:
- the Markdown content of moved pages is not rewritten
- referenced image assets must therefore be made available at target paths that
  preserve the existing relative references under the target workspace
- absolute paths, URLs, and relative image targets that resolve outside the
  current workspace are left untouched and are not copied or moved by this
  command

Source-retention rules:
- if a workspace-local referenced asset is used only by pages in the selected
  move set, the asset is moved into the target workspace and removed from the
  source workspace
- if a referenced asset is also used by at least one page that remains in the
  source workspace, the asset is copied into the target workspace but retained
  in the source workspace

Validation and failure rules:
- asset target-path collisions are validated before mutating source files
- asset target collisions against selected page targets or other selected asset
  targets abort the command without side effects
- target asset-write failure or source-asset cleanup failure aborts the command
  without partial source/document mutation
- a source asset is removed only after its copy has been flushed to the disk, and
  only if both still have the same content. If another program has saved the asset
  in between, the command is aborted and the newer version stays

---

## 6. Architecture Constraints

- Recursive link discovery must be implementable and testable in the headless
  core first.
- The dialog tree state must be represented explicitly, not inferred ad hoc in
  the renderer.
- Rendering and scrolling behavior should reuse established overlay patterns
  where practical.
- Tests must cover cycle handling, duplicate suppression, default checkbox
  state, bulk commands, and dialog scrolling behavior.

---

## 7. Acceptance Criteria

- RMLP-S1: Opening the move dialog shows a recursive linked-page tree for the
  current root page.
- RMLP-S2: Each linked page appears at most once even when reachable through
  multiple paths or cycles.
- RMLP-S3: All linked-page tree nodes start checked by default.
- RMLP-S4: Users can move through the tree, toggle individual rows, and use
  dedicated select-all / deselect-all commands.
- RMLP-S5: Long trees scroll correctly with a visible scrollbar and stable
  dialog geometry.
- RMLP-S6: Confirm moves exactly the root page plus the checked linked pages.
- RMLP-S7: Existing placeholder-page behavior for the root page remains
  functional.
- RMLP-S8: Linked pages that already exist in the target workspace are visible
  but unavailable in the dialog and are never included in the submitted move
  set unless a future spec defines an overwrite/merge flow.
