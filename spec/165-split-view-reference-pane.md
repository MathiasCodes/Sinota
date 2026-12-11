# Split View / Reference Pane

## Depends on
  - `spec/20-editor-interaction.md` (view targets, editor modes, scrolling)
  - `spec/40-rendering-pipeline.md` (layout, viewport rendering, wrap caches)
  - `spec/50-command-model.md` (command dispatch)
  - `spec/67-navigation-history.md` (navigation history)
  - `spec/90-application-lifecycle.md` (runtime and startup state)

---

## 1. Goal

Split View lets users keep a page or virtual view visible as context while working
in another view. It supports comparison, reading source material while writing,
and manual transfer of information without repeatedly replacing the current view.

Split View presents at most two panes:
- an **active pane**, which is the only pane that accepts ordinary navigation and,
  when its target supports editing, editing commands;
- a **reference pane**, which remains visible and independently scrollable but
  is not editable while inactive.

A pane may render a normal page, Journal Stream, or an existing virtual view.
Both panes always read from the same in-memory workspace document; Split View
never creates a document copy or independent draft.

---

## 2. Core Invariant

At every time, Sinota has **at most one editable pane**.

- The active pane is the sole owner of Select/Edit mode, selection, and cursor
  input.
- Exactly one pane is active; zero or one pane is editable depending on whether
  the active target supports editing.
- The reference pane is read-only while inactive.
- Activating the reference pane makes it the active pane and makes the former
  active pane the reference pane.
- Sinota does not support, and does not plan to support, multiple simultaneously
  editable panes, multiple cursors, or concurrent pane-local edit sessions.

This is a permanent product boundary, not an MVP-only restriction.

---

## 3. Pane State

Each pane owns independent runtime-only view state:
- current `ViewTarget` and view mode;
- selection or cursor state where the pane is active;
- scroll position;
- a read-only source-reveal position for a source-backed target, where applicable;
- SinglePage main-content/backlinks cursor context where applicable;
- Journal Stream anchor, loaded-range state, and stream cursor context where
  applicable;
- page-search query, match collection, and active match where applicable;
- pane-local back/forward navigation history.

Pane state is never persisted across application restart. This includes Split
View visibility, pane targets, active-pane identity, scroll positions, and
Journal Stream runtime state.

### 3.1 Shared Document State

Both panes observe the same workspace document.

- Editing in the active pane updates the rendered content in both panes on the
  next applicable render.
- The same page or view target may be shown in both panes, including at different
  scroll positions.
- Save, reload, undo, redo, and external document changes operate on the shared
  document state, not on pane-local copies.
- Undo and redo remain document-wide commands. They apply to the shared command
  history and do not become pane-local histories.

### 3.2 Pane-Local Navigation History

`NavigateBack` and `NavigateForward` operate only on the active pane's history.
Activating or scrolling the reference pane does not mutate either pane's history.
A navigation action that replaces a pane target updates only that pane's history.

---

## 4. Layout and Visibility

### 4.1 Standard Layout

When Split View is first opened and the terminal has sufficient usable width,
Sinota keeps the current active target in the left pane and opens the reference
target in the right pane. A clear visual separator divides the two viewport
areas.

Left/right screen position is stable while Split View remains open. Switching
focus changes which pane has the active or reference role; it does not swap pane
contents or move either pane to the other side.

The active pane has a persistent, subtle, one-cell-wide vertical accent rail in
its reserved pane-chrome column. The rail runs continuously over the visible pane
height and replaces repeated triangle or arrow glyphs. The inactive pane has no
accent rail, remains fully legible, and must not appear disabled or erroneous.

The accent rail uses `visual.split_view.focus_indicator_color`. Bundled themes
provide a palette-appropriate value for that field. If the field is absent, the
effective global `visual.text_color` is used, followed by the terminal default
foreground when no global text color is configured. The rail changes only paint;
it must not alter pane geometry, wrapping, cursor mapping, or mouse mapping.

The status bar describes the active pane's target and interaction mode. It also
provides a compact indication that Split View is active and exposes the available
pane-focus command.

### 4.2 Narrow Terminal Behavior

Split View must not make either visible viewport unusably narrow.

- The implementation defines and tests a minimum usable width for each pane and
  for the shared separator/chrome.
- Below the resulting terminal-width threshold, only the active pane is rendered.
- The reference pane is temporarily hidden, not closed. Its target and runtime
  state remain available in memory.
- When sufficient width becomes available again, the reference pane reappears
  with its previous target and pane-local state.
- A terminal resize must preserve the active pane's logical cursor/selection
  position and must not turn the reference pane into the active pane.

---

## 5. Focus, Scrolling, and Mouse Behavior

### 5.1 Pane Activation

A dedicated `FocusOtherPane` command switches which visible pane is active.
It never opens, closes, or replaces a view target.

A primary mouse click inside the inactive pane activates that pane only. That
activation click must not position a cursor, change selection, enter Edit mode,
or mutate content. A later click after the pane is active follows the existing
single-pane mouse semantics, including text-position cursor placement and normal
mode entry.

A primary mouse click inside the already-active pane follows existing single-pane
mouse semantics directly and does not add a separate activation-only step.

### 5.2 Reference Scrolling

The reference pane can be inspected without changing the active editing target.

- Mouse-wheel events scroll the pane under the pointer without changing active
  pane identity, selection, or cursor.
- Dedicated `ScrollReferencePaneUp` and `ScrollReferencePaneDown` commands
  scroll the reference pane without activating it.
- Reference scrolling follows the same viewport and Journal Stream boundary
  loading rules as ordinary scrolling, but does not move the active pane's
  cursor or selection.
- Key commands that are not explicitly reference-scroll commands apply only to
  the active pane.

---

## 6. Opening and Navigation Semantics

### 6.1 Ordinary Navigation

Existing page opening, link following, Quick Open selection, query-result opening,
and other normal navigation actions replace the target in the active pane only.
They must not overwrite the reference pane implicitly.

### 6.2 Explicit Reference Opening

Sinota provides the following explicit commands:
- `OpenCurrentTargetInReferencePane` — show the active pane's current target in
  the reference pane without replacing the active target;
- `OpenInReferencePane` — open an explicitly chosen page, link target, or
  selectable virtual result in the reference pane;
- `OpenActionableTargetInReferencePane` — resolve the same one actionable target
  exposed by `OpenActionableTarget` on the active cursor or selected
  virtual/source row, including deterministic ambiguity outcomes during target
  lookup,
  but replace only the inactive/reference pane for pane-capable targets and
  no-op for external targets as specified below;
- `CloseReferencePane` — hide Split View and retain only the active-pane target
  as the normal single-pane view.

Opening a target in the reference pane updates that pane's local navigation
history according to the same target-change rules as ordinary navigation. It
does not move focus to the reference pane unless the initiating command
explicitly says so.

### 6.3 Default Keybindings and Discoverability

Split View lifecycle and reference-opening commands are available in the standard
keymap and are listed in the F1/`?` Command List when their normal conditions are
met:

- `Ctrl+K o` — `OpenCurrentTargetInReferencePane`;
- `Ctrl+K Enter` — `OpenActionableTargetInReferencePane`;
- `Ctrl+K Tab` — `FocusOtherPane`;
- `Ctrl+K c` — `CloseReferencePane`;
- `Ctrl+K Up` / `Ctrl+K Down` — `ScrollReferencePaneUp` /
  `ScrollReferencePaneDown`;

All bindings remain configurable and may be disabled through the existing keymap
configuration. They must not conflict with existing default bindings.

`OpenActionableTargetInReferencePane` and the direct `Ctrl+O`
`OpenActionableTarget` command share one resolver contract:

- Edit mode resolves only the link exactly under the cursor.
- A selected virtual/source-backed row resolves the same source or target as its
  ordinary active-pane activation path.
- An ordinary selected content block does not resolve its first link implicitly;
  indexed-link commands remain explicit.
- No actionable target is a silent successful no-op. Ambiguous page/alias
  lookup, missing blocks, missing-page materialization, warnings, and
  source-reveal behavior retain the ordinary semantics defined in
  `spec/65-link-navigation.md`.
- HTTP, FTP, `file://`, and video macro targets are not pane-capable. The
  reference command resolves them but returns successful no-op without launching
  an external application, changing either pane/history, or emitting a URL-open
  failure. When runtime availability can identify the exact external target, the
  Command List omits the reference action for both configured bindings and unbound
  registry entries while retaining the active action; direct key dispatch remains
  a defensive successful no-op. Ordinary active opening retains external-launch
  behavior.
- The reference variant changes only the destination pane and that pane's local
  history. Active target, active focus, and active-pane history remain unchanged.
- Every named surface resolver must be audited and covered for both active and
  reference opening before the new default is accepted.

For an existing or ambiguous page target, the reference pane enters Select mode
with no selected block and no source reveal. Ambiguity emits the ordinary global
warning; the warning is feedback rather than pane state. Existing page and block
targets do not clear global undo/redo when opened only in the reference pane.

For a missing page target, reference execution materializes the page and root block
in the shared `Document`, preserving the source mount origin. It marks the created
target page dirty, rebuilds the link index, invalidates affected caches, reconciles
both pane states against the updated document, and clears global undo/redo. It then
opens the page in the reference pane in Select mode with no selected block. Active
target, mode, focus, navigation history, and scroll remain unchanged except for
normalization required by the shared-document mutation.

For an existing block target, the reference pane enters Select mode with no
selected block and sets `source_reveal_block` to the referenced block. For a
missing block, both pane states and histories remain unchanged and the ordinary
global `Block not found` warning is emitted.

For a selected `NamespaceTarget` result row, active and reference actionable opening
resolve the same exact existing descendant `PageKey`. The reference pane opens that
page as `SinglePage` in Select mode with no selected block or source reveal and does
not restore stored page state.

For a selected `TagTarget` source row, active and reference actionable opening
resolve the same exact existing source `PageKey` and `BlockId`. An ordinary-page
source opens in the reference pane as `SinglePage`; a journal-page source opens as
`JournalStream` anchored to the source date with `MainContent` context. Both use
Select mode with no selected block and reveal the exact source block through
`source_reveal_block` without creating an editable selection.

Neither row kind materializes its virtual namespace or tag target, mutates the
document, or clears global undo/redo. A missing or stale row identity is a successful
no-op that changes neither pane nor history. `OpenCurrentTargetInReferencePane`
remains the separate whole-target command; copying the current whole
`NamespaceTarget` or `TagTarget` is not selected-row behavior.

The resolver descriptors execute through the same core command pipeline as other
commands. Until PCK-11 migrates a named Select-mode surface, both resolver variants
return `NoTarget` for Select mode and produce a successful no-op. This interim rule
does not change the registry declarations and must not route through legacy
selected-source fallback commands.

### 6.4 Views and Read-Only Targets

The existing semantics of virtual views remain unchanged:
- a read-only target remains read-only even when it is active;
- a Journal Stream in either pane follows its existing journal semantics;
- source-opening actions from a virtual result follow the explicit active-pane
  or reference-pane opening command used by the user.

When an explicit reference-opening action resolves a source block, the reference
pane reveals that source block while keeping no cursor or editable selection. The
reveal position is runtime-only pane state, survives focus changes while the
pane remains open, and is distinct from active-pane selection and cursor input.

---

## 7. Commands, Overlays, and Global Actions

- Text insertion, deletion, structural edits, clipboard operations, mode entry,
  and commands that act on selection/cursor apply only to the active pane.
- Command Palette, Quick Open, search, autocomplete, dialogs, notifications, and
  other overlays are global application overlays. They target the active pane
  unless the user invokes an explicit reference-opening command.
- Page search is pane-local. Opening, editing, cycling, or closing search in one
  pane does not create, replace, or clear search state in the other pane.
- Global operations without a page-local target, including workspace switching,
  saving, external reload handling, and quit, retain their existing application
  semantics.

---

## 8. Rendering and Performance Constraints

- Each pane is rendered against its own viewport geometry and effective wrap
  width.
- Rendering, cursor mapping, mouse mapping, and caches must include the pane's
  effective layout inputs. A wrapped or mapped result from one pane must never
  be reused in the other pane when their layout inputs differ.
- Split View must preserve incremental rendering: an edit, scroll, or resize
  recomputes only the affected pane regions and shared document-derived state
  that genuinely changed.
- A hidden reference pane must not force continuous rendering work. Its state may
  remain in memory, but it has no on-screen viewport while hidden.
- Journal Stream loading, virtual result rendering, inline-image placement, and
  backlink rendering must remain correct independently in each pane.

---

## 9. Non-Goals

The following are explicitly out of scope and not planned as extensions of Split
View:
- more than two panes;
- more than one simultaneously editable pane;
- multiple cursors or concurrent pane-local edit sessions;
- drag-and-drop or automatic content transfer between panes;
- synchronized scrolling between panes;
- persistent Split View layout, targets, active-pane state, or scroll positions;
- a second document copy, separate draft, or merge workflow.

---

## 10. Acceptance Criteria

- **SV-1:** A user can show an independently scrollable reference target beside
  the active target when terminal width permits.
- **SV-2:** At all times, exactly zero or one pane is editable; when a pane is
  active it is the only pane that accepts editing input.
- **SV-3:** Mouse-wheel and dedicated reference-scroll commands inspect the
  reference pane without changing the active pane's cursor, selection, or focus.
- **SV-4:** Ordinary navigation changes only the active pane; explicit reference
  commands are required to change the reference pane target.
- **SV-5:** Each pane retains independent view, scroll, search, Journal Stream,
  and navigation-history state during the application session.
- **SV-6:** Both panes reflect the same current document state, including edits,
  undo/redo, saves, reloads, and external changes.
- **SV-7:** On narrow terminals, the reference pane is hidden without losing its
  in-memory state and reappears after sufficient resize.
- **SV-8:** Existing single-pane behavior remains unchanged when Split View is
  not visible.
- **SV-9:** Rendering stays correct for different pane widths and does not reuse
  layout-dependent cache entries across incompatible pane geometries.
