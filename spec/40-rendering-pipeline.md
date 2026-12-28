# Rendering Pipeline & Visual-Line Mapping

## Depends on
  - 20-editor-interaction.md (cursor semantics, visual lines)
  - 30-text-buffer.md (rope buffer, grapheme safety, perf budgets)
## Related
  - 85-git-integration.md (Git status display in status bar)
  - 102-inline-image-overlay-redraw.md (targeted redraw guard for overlay/image overlap)
  - 92-versioning-and-releases.md (canonical version source and release policy)

---

## 1. Goals & Non-Goals

### Goals
- Maintain editor feel: keystroke-to-visible-update target < 16ms (hard limit < 50ms)
- Provide stable, correct mapping between:
  - (block_id, byte_offset) ↔ (visual_line_index, visual_column)
- Avoid full re-render of the document on every input
- Support large documents (10k+ blocks) via viewport virtualization
- Ensure consistent cursor placement across soft wraps, block boundaries, and resizing

### Non-Goals
- Rich text styling beyond a minimal inline subset
- Syntax highlighting
- Incremental parsing of complex markup (future)
- Pixel-perfect alignment across all terminals (best-effort)
- Guaranteed inline image rendering on terminals without image-protocol support

---

## 2. Rendering Architecture Overview

The UI SHALL be composed of these conceptual layers:

1. **Document Model**
   - Blocks, tree, ordering, focus block id
2. **Layout Model**
   - Viewport geometry (width/height)
   - Pane layout (e.g., left nav, main editor) — each rendered pane contributes its own effective width/height inputs; Split View semantics are defined in `spec/165-split-view-reference-pane.md`
   - **Status bar** (2-line footer, always visible)
3. **Render Model**
   - A virtual list of renderable rows (visual lines) around focus
4. **Backend**
   - ratatui for layout + widgets
   - crossterm for terminal backend and event loop

Key constraint:
- Rendering MUST be **incremental**: only reflow/recompute what is impacted by an edit or resize.
- Rendering MUST be **terminal-safe**: renderer/status-bar output paths MUST NOT
  emit raw control characters as cell symbols. Control bytes (for example tab
  or escape) are rendered via safe placeholders, and cursor/column width
  calculations MUST stay aligned with this sanitized output.

---

## 2.1 Status Bar

The status bar is a **2-line footer** at the bottom of the terminal, always visible.

### Layout

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                         [Main Viewport Area]                                 │
│                                                                              │
├─────────────────────────────────────────────────────────────────────────────┤
│ Open: C+O | Search: C+F | Commands: F1 | Undo: C+Z | Quit: C+Q             │ ← Line 1
│ page-name…  45.2k chars · 7 backlinks · 2m ago | Git: Clean    | Sinota v0.1.0│ ← Line 2
└─────────────────────────────────────────────────────────────────────────────┘
```

### Line 1: Keyboard Actions
- In the ordinary status-bar state, contains only context-sensitive keyboard
  shortcuts or the current pending multi-key prefix.
- Keyboard hints use compact format with ` | ` separators and may use the full
  line width; no title, page metadata, Git state, application name, or version
  is rendered on this line.
- Existing short-lived flash notifications may temporarily overlay Line 1 as a
  separate runtime notification surface. They do not change the underlying
  action-line content or move persistent information back to Line 1.
- **Exclusions:** Cursor-movement and selection-control commands are never shown in the status bar hint list.

### Line 2: Page And Application Information
- **Left:** Page or view title.
- **Right:** Optional page metadata, optional Git status, and the optional
  application name/version as the rightmost segment.
- **Link-target note:** Link targets are not rendered in the status bar. They
  are rendered via the dedicated Link-Target overlay box (§2.2).
- **Priority:** The page/view title and an active Git segment have higher
  priority than page metadata and the application version. Low-priority
  segments MUST be omitted rather than causing additional title truncation.
- **Low-priority order:** Complete page-metadata entries are admitted in their
  existing order (`chars`, `backlinks`, `last modified`) before the application
  version. When width is insufficient, the version is omitted first, followed
  by metadata entries from right to left. Partial entries are not rendered.
- **Git reservation:** When Git integration is active for at least one
  participating content root, the complete Git segment is reserved before any
  low-priority segment and is never omitted to preserve metadata or version
  text. When the version is present, Git occupies its reserved 15-display-column
  minimum-width field immediately to the version's left and its text is
  left-aligned within that field; longer Git text expands the field rather than
  being clipped. When the low-priority version is omitted, Git becomes the
  rightmost segment and no empty version space remains. If the terminal is
  narrower than the title plus Git segment, low-priority segments are absent
  and the title uses the remaining width with the ordinary ellipsis rule.
- **No-Git case:** When Git integration is disabled or no content root
  participates, no Git segment or Git separator is rendered.
- **Separators:** Metadata entries use ` · `; boundaries to Git and the version
  use ` | `. Separator glyphs use `Color::DarkGray`. No separator or reserved
  field is rendered for an absent optional segment.

### Behavior

#### Page Name
- **SinglePage Mode:** Display name of the current page
- **Journal Stream Mode:** `"Journal"` (no statistics shown)
- **Ellipsis Rule:** Line 2 truncates the title with `…` only after omitting all
  low-priority information that would otherwise consume title space. An active
  Git segment keeps its reserved space.

#### Character Count
- **Counting:** Raw text length (including formatting markers) – `text.len()`
- **Format:** `45.2k chars` with thousand abbreviations (k, M)
- **Abbreviation Rules:**
  - < 1,000: `999 chars`
  - < 10,000: `9.9k chars`
  - < 100,000: `99k chars`
  - < 1,000,000: `999k chars`
  - ≥ 1,000,000: `9.9M chars`
- **Journal Stream:** Not displayed
- **Tasks Overview exception:** Instead of ordinary page character stats,
  `TasksOverview` Line 2 shows compact counts for the currently listed open
  tasks, formatted as `3 TODO · 1 DOING`.

#### Backlink Count
- **Counting:** Number of blocks that link to this page (from `LinkIndex`)
- **Format:** `7 backlinks` (singular: `1 backlink`, zero: `0 backlinks`)
- **Journal Stream:** Not displayed

#### Last Modified Time
- **Source:** File mtime (filesystem timestamp)
- **Format:** Relative time (`2m ago`, `5h ago`, `3d ago`)
- **Time Ranges:**
  - < 60 seconds: `just now`
  - < 60 minutes: `Xm ago`
  - < 24 hours: `Xh ago`
  - < 7 days: `Xd ago`
  - < 4 weeks: `Xw ago`
  - Older: Absolute date (`Dec 31`)
- **Journal Stream:** Not displayed

#### Command Hints (Dynamic)

**Format:** `Label: Key | Label: Key | ...`
- Separator: ` | ` (space, pipe, space)
- Pipe `|` rendered in `Color::DarkGray` (dimmed, same as separator line)
- Labels and keys in normal color (white/default)
- Status-bar hints are action-only. They do not include explanatory sentences,
  warnings, or process descriptions; such prose belongs in dialog-local help
  surfaces when a dialog spec explicitly requires one.

**Source:**
- Derived from the **effective keymap** (user overrides plus the built-in
  standard defaults).
- Derived from commands that are effectively available in the current
  application state, not from a hard-coded per-page hint list.
- Filtered by context:
  - Mode (Edit / Select / Visual)
  - View (Single Page / Journal Stream)
  - Selection presence (none vs some)
  - State-based availability (e.g., link commands only when a link is present)
- Hint ordering MUST also consider current-context relevance. Context includes:
  - current view
  - current editor mode
  - selection presence
  - overlay state (for example Alert Box visibility)
  - active block semantics when a cursor or block selection resolves to a
    concrete source block
- Active block semantics MAY raise command priority when the command is
  especially relevant to that block's current content/structure. Examples:
  - task-status commands for blocks with recognized task keywords
  - link-opening commands for blocks/positions with available links
  - block-structure commands for blocks with relevant children/fold state
- This relevance model MUST remain generic: virtual pages such as Tasks
  Overview, namespace targets, and tag targets participate through ordinary
  command availability and context, without requiring page-name-specific
  status-bar hint special cases.
- **Command List fallback:** Include the effective primary Command List binding
  (`F1` in the built-in standard keymap) when the `OpenCommandList` action is
  available in the current context. Do not offer the fallback while the action
  is unavailable, including while View Search owns input.
- **Alert priority:** While an Alert Box is visible, the effective
  `DismissAlerts` binding is inserted ahead of ordinary hints.
- **View-search priority:** While the View Search field is open, its
  commands (`Esc`, `F3`, `Shift+F3`, and text-input semantics) are treated as
  higher-priority context than ordinary editing hints.
- **Quick-Open overlay priority:** While Quick Open is open, its overlay-scoped
  actions replace ordinary editing hints in the status bar. Reordering actions
  for the currently selected pinned page sort ahead of pin/unpin actions, which
  in turn sort ahead of the generic `Enter` (open) and `Esc` (close) overlay
  hints.
- **Compact modifier labels:** Status-bar hints use compact modifier
  abbreviations to save width:
  - `Ctrl` / `Strg` -> `C`
  - `Alt` -> `A`
  - `Shift` / `Umschalt` -> `S`
  - printable characters remain literal result characters (`?`, `F`, `€`, ...)
  - other key-display surfaces may keep their longer labels while preserving
    the same literal printable-character semantics

**Overflow:**
- Render as many hints as fit across Line 1.
- If not all hints fit, lower-priority hints are dropped; the primary Command
  List hint remains.
- If an Alert Box is visible, `DismissAlerts` has the highest hint priority and
  should be dropped only after all lower-priority ordinary hints have already
  been removed.
- Commands that are merely globally available SHOULD sort behind commands whose
  relevance is raised by the current view/state/block context.

**Multi-Key Sequences:**
- While a sequence is pending, Line 1 replaces ordinary hints with the complete
  pending prefix.
- Available continuations are rendered in the Which-Key overlay (§2.2.1), not
  duplicated into the two-line status bar.

Example:
```
C+K g →
```

**Implementation:**
- `StatusBarData` carries keymap hint entries for normal state.
- `PendingKeyInfo` provides pending prefix + follow-up key labels.

**Extensible:** Additional hints and actions can be added via keymap bindings.

#### Application Version
- **Format:** `Sinota v0.1.0` or, during an initiative, for example
  `Sinota v0.167.0-initiative.2`
- **Source:** `Cargo.toml` version (embedded at compile time)
- **Policy:** The displayed value always tracks the complete compiled package
  version from `Cargo.toml`, including the `-initiative.K` prerelease suffix.
  Version transition authority is exclusively
  `spec/92-versioning-and-releases.md`.

### Performance

#### Caching Strategy
- Statistics are **cached** and only recomputed on invalidation
- **Invalidation Events:**
  - Text change → Character count
  - Page switch → All statistics
  - File reload → Last modified time
  - Link index update → Backlink count

#### Cache Location
- Stored in `CommandExecutor` as `PageStats` struct
- Updated via `Invalidation` hints from commands

### Styling
- **Background:** Uses terminal default background (no explicit background color set)
- **Foreground:** Uses the effective global standard text color
  (`visual.text_color`) when configured, otherwise the terminal default
  foreground
- **Separators:** `|` characters in `Color::DarkGray` (dimmed)
- **Pending key prefix:** Yellow (`Color::Yellow`) for multi-key sequences
- **No mode colors:** Mode is not displayed, so no mode-dependent colors

### Split View Focus Styling

- The active Split View pane uses the continuous vertical accent rail defined in
  `spec/165-split-view-reference-pane.md` §4.1.
- The rail color comes from `visual.split_view.focus_indicator_color` and may be
  overridden by `theme.toml` like other component-specific visual colors.
- Bundled themes define a palette-appropriate rail color rather than relying on a
  fixed named terminal color.
- If no component-specific color is configured, the renderer falls back to the
  effective global `visual.text_color`, then to the terminal default foreground.
- The glyph and line placement are renderer chrome, not theme-configurable layout
  values. Theme configuration changes color only.
- Focus-rail styling must not affect viewport geometry, row composition, wrapping,
  cursor mapping, mouse mapping, or pane activation semantics.

## 2.2 Overlay Info Boxes And Search Field

Four optional overlay UI elements may exist above the viewport:

1. **Alert Box** (warnings/errors)
2. **Link-Target Box** (current link target context)
3. **View Search Field** (interactive view-scoped search input)
4. **Which-Key Overlay** (non-focusable pending-sequence continuations)

All four overlays are hidden by default and appear only when active.

### 2.2.1 Which-Key Overlay

- The Which-Key overlay appears whenever the effective keymap matcher has a
  non-complete pending prefix with one or more valid continuations.
- It is derived from the same effective sequence tree used for dispatch and
  conflict validation; built-in and user-configured prefixes use identical
  rendering.
- It shows the complete pending path plus every immediately valid next key and
  its localized command label. A continuation that is itself only a namespace
  uses registry-owned namespace metadata such as `Git …`. If the descendants do
  not share one declared namespace, it uses the localized generic label
  `Commands …`; labels are never derived from raw command IDs or prefix keys.
- Alphabetic continuation keys use their canonical lowercase display form.
- The overlay does not take focus and has no selected row, input cursor, scrolling,
  command execution, or mouse behavior.
- It is anchored immediately above the status bar and overlays the viewport
  rather than changing document layout, wrapping, pane geometry, or mouse mapping.
- Candidates are deterministically ordered by canonical next-key token. Each
  immediate candidate appears at most once. The implementation may choose its
  deterministic row/column flow, frame, title, width allocation, and height cap;
  these exact geometry choices are not product behavior.
- The overlay renders as many complete candidates as fit inside the content
  viewport. The final visible slot is a localized overflow indicator with the
  omitted count (for example `… +4`). If no usable row exists above the Status
  Bar, the overlay is suppressed and the compact pending Status Bar path remains.
- Acceptance tests assert ordering, completeness where space permits, bounds,
  overflow, and frame cleanup rather than one canonical full-buffer geometry.
- Centered dialogs, palettes, the Table Editor, and focused View Search suppress
  pending-prefix input and therefore suppress this overlay. View Search wins
  defensively if both states coexist transiently, and pending state is cleared
  before the next ordinary frame. Non-focused Alert and Link-Target boxes do not
  suppress Which-Key; where rectangles overlap, Which-Key renders above them.
- Completing or cancelling pending state clears the overlay before the next
  ordinary frame is presented. Frame-to-frame tests MUST prove that no stale
  Which-Key cells remain after cancellation, invalid input, execution, or context
  change.

### Placement
- Each box has an independently configurable corner position:
  - `top_left`, `top_right`, `bottom_left`, `bottom_right`
- Position is resolved against the main content viewport (excluding status bar).
- The View Search Field is fixed to the top-right corner of the main
  content viewport.
- Centered overlay dialogs and the View Search field share the same
  frame style from `visual.overlays`.
- Centered overlay dialogs and the View Search field also share the
  same overlay color family from `visual.overlays`.

### Size and Wrapping
- The View Search Field uses a minimum initial width of **40%** of the
  available viewport width whenever that width still fits within the overlay
  collision and border constraints.
- Maximum width: **80%** of available viewport width.
- Height: dynamic based on wrapped content, capped at **4 visual lines**.
- Content is automatically soft-wrapped to box width.
- If content exceeds 4 lines, the last visible line is truncated with `…`.
- The View Search Field is a compact single-input overlay and is not
  wrapped into a multi-line info box.

### Overlay Color Semantics
- Overlay frame, title, ordinary text, muted/help text, focused controls,
  selection highlight, and inline error text MUST be derived from the shared
  `visual.overlays` configuration.
- Overlay implementations MUST NOT hard-code unrelated per-dialog highlight
  colors once the shared overlay color family is available.
- Ordinary overlay text and text-entry glyphs use the effective global
  standard text color from `visual.text_color`; overlays do not define their
  own ordinary-text color field.
- When an overlay needs a focused state, it uses the configured overlay
  `focus_color` rather than a dialog-specific one-off color.
- When an overlay needs row selection, it uses the configured overlay
  selection foreground/background colors rather than a dialog-specific one-off
  color pair.
- Text-entry cursors in overlays are not separately themeable; they reuse the
  effective global standard text color as their block-cursor emphasis color
  and remain non-blinking.

### Single-Line Overlay Input Rendering
- All single-line overlay inputs use the shared text-input component defined in
  `spec/20-editor-interaction.md` §11.4.
- The visible cursor is rendered at the logical insertion point within the
  current text, not implicitly at the end of the field.
- If the full text does not fit inside the visible field width, the field is
  clipped horizontally and the visible slice auto-scrolls so the cursor remains
  visible.
- Single-line overlay inputs do not soft-wrap into multiple lines.
- Overlay inputs render the cursor directly into the frame buffer and MUST NOT
  rely on the terminal's blinking cursor shape.
- Focused input fields use the shared overlay focus styling; unfocused input
  fields remain readable but less emphasized.

## 2.3 Single-Page Property Boundary Rendering

In `SinglePage` mode on normal pages, leading page-property blocks are rendered
before ordinary content blocks, followed by a non-selectable property/content
separator row when both sections exist.

At the visual boundary between the property area and the first content block:

- Trailing empty property blocks are ignored for rendering
- This applies only to empty property blocks at the end of the leading property
  run, immediately before ordinary content begins
- Internal empty property blocks that are followed by another property block are
  still rendered
- If the active cursor/selection is on such a trailing empty property block, it
  remains rendered so the block can be edited
- The underlying document model and persistence behavior remain unchanged

### 2.2.1 Parent-To-Focus Connector

In `Edit` mode, the viewport MAY render a parent-to-focus connector staircase
for the currently focused block when that block has at least one parent.

Structure:
- one rounded lower corner plus one-cell horizontal connector (`╰─`) on the
  first visual row of each non-root block on the focused ancestor path
- vertical bridge segments (`│`) only on the ancestor-path columns that still
  connect the next corner below to its parent above

Rules:
- The connector applies only to the focused block in `Edit` mode.
- It follows the focused block's full ancestor chain up to the root.
- Root blocks render no connector.
- Each ancestor-path block except the root receives exactly one corner on its
  own first visual row, pointing to that block's direct parent indentation
  column.
- Wrapped continuation rows of an ancestor-path block do not repeat that
  block's corner.
- A bridge segment may remain visible only on rows above the next corner that
  still lie between that child block and its direct parent on the focused
  ancestor path.
- Rows that are not on the focused ancestor path MUST NOT receive a connector
  corner, even if a bridge segment passes through their indentation column.
- Bridge segments SHOULD remain continuous through heading spacing rows and
  through rendered code-block frame rows (for example header/footer border
  rows) when those rows belong to blocks on the active ancestor path above the
  next corner.
- Bridge segments SHOULD also remain continuous through heading
  separator/underline rows that occupy their own visual row and through inline
  image placeholder rows when those rows belong to blocks on the active
  ancestor path above the next corner.
- A path block's own decor rows and continuation rows SHOULD keep any lower
  bridge segment that still needs to pass through that block on its way to the
  next corner, without replacing the block's bullet glyph on the block's own
  first row.
- Layout-only spacing rows and heading separator-above rows that appear before
  an ancestor-path block's own first visual row MUST NOT paint that block's
  corner or any bridge segment that would terminate at that block from a lower
  child, because those segments start on the block row itself.
- Those same pre-block rows MAY still paint the upward bridge segment from that
  block toward its own parent when the focused ancestor staircase continues
  past the block to higher ancestors.
- The connector is rendered inside the existing indentation/prefix zone and
  MUST NOT change text wrapping, row widths, cursor mapping, or display/raw
  text semantics.
- Layout-only spacing rows may remain text-empty, but they still MAY paint
  bridge segments in the prefix zone when those segments connect other
  ancestor-path blocks above and below the row.
- Only row kinds that truly cannot host the connector without layout breakage
  may suppress it; ordinary heading-spacing rows, heading separator rows,
  code-block frame rows, and inline image placeholder rows are not a
  suppression case.

Styling:
- The connector uses `visual.parent_focus_connector.color`.
- `theme.toml` may override only that color.

Non-goals:
- connector rendering in `Select` mode
- global tree guide lines for all blocks
- configurable connector glyphs or style modifiers

### 2.2.2 Quote Rendering

Quote blocks participate in the ordinary block rendering pipeline and add
quote-specific styling only when their text/structure matches the formatting
rules in `spec/60-content-formatting.md`.

Detection inputs:
- A block is treated as a quote block when its first logical line starts with `> `.
- A direct child block whose text starts with `-- ` is treated as the active
  attribution line when its parent is a quote block.
- For the MVP, only the first matching direct child receives attribution-specific rendering.

Focused/edit rendering:
- The raw stored text is rendered unchanged.
- The quote marker `> ` remains visible.
- The attribution marker `-- ` remains visible.
- No typographic marker substitution is performed.

Non-focused/select rendering:
- Quote blocks receive a dedicated quote accent in the prefix/indentation area.
- The preferred default is a subtle left quote bar that does not change block
  ownership, wrap behavior, or selection geometry.
- Quote blocks may additionally use a slightly dimmed or dedicated foreground
  color, but readability and inline-markup recognition must remain intact.
- Attribution blocks render `-- ` as `— `.
- The entire attribution line uses italic styling as a base style.
- Link/page-link styling inside attribution lines is layered on top of the
  italic attribution style rather than replacing it.

Mapping and wrapping constraints:
- Quote rendering must preserve ordinary block visual-line mapping invariants.
- The visual quote accent must not change the stored text or mutate cursor byte offsets.
- Multi-line quote blocks, including explicit blank logical lines, wrap using
  the ordinary per-block soft-wrap pipeline.
- Blank logical lines inside quote blocks remain visible as blank rendered rows
  belonging to the same block.
- Attribution rendering must preserve link hit-testing and navigation semantics
  for page links such as `[[Seneca]]`.

Visual guidance:
- Prefer the visual language commonly used in writing apps: left accent rule,
  modest indentation, restrained color shift.
- Avoid heavy borders or card-like containers for the MVP.
- The quote block should be clearly distinguishable from ordinary prose even
  when no attribution line is present.

### Visibility Rules
- **Alert Box**:
  - Shown when an active warning/error exists.
  - Not auto-hidden by timeout.
  - Persists until user dismisses it (`DismissAlerts`) or app exits.
  - Alerts of saves and save conflicts are drawn at once, also without input. Those
    that arise before a frame has drawn the box share it, one below the other, also
    with another alert which replaces them (`20-editor-interaction.md` §4.13).
  - Each alert takes at most four lines; the box never exceeds the viewport. Alerts of
    saves and conflicts which are not drawn completely count as not shown yet.
- **Link-Target Box**:
  - Shown only when a link context is available:
    - Edit mode: cursor is on a link.
    - Select mode: selected block contains at least one link.
  - Hidden immediately when no link context exists.
- **View Search Field**:
  - Shown only while an active view-search session is open.
  - Available in `SinglePage`, `BlockExcerpt`, and `JournalStream`.
  - Owns text-input focus while visible.
  - Uses the shared `visual.overlays` frame style and border color.
  - Shows the current query and an input cursor.
  - Shows a compact active/total match counter in the title whenever the query
    is non-empty.
  - Hides the match counter when the query is empty.

### Conflict Rule
- If the View Search Field is visible:
  - it has highest overlay priority in the top-right corner
  - the Alert Box is suppressed for that frame when configured for `top_right`
  - the Link-Target Box is suppressed for that frame when configured for `top_right`
- If the View Search Field is not visible and both info boxes are
  configured to the same corner and both would be visible:
  - **Alert Box has priority**
  - **Link-Target Box is suppressed** for that frame.

### Input/Interaction
- Overlays are display-only (non-modal) and do not intercept navigation/edit input.
- Alert dismissal command is global (`Ctrl+K a`, see command model).
- Exception: the View Search Field is interactive and temporarily owns
  text-input focus while open.

### Search Highlight Rendering
- When a view-search session has a non-empty query, all matches in the current
  rendered view-search scope MUST be visually highlighted in the rendered text.
- In `SinglePage`, this includes matches inside rendered backlink blocks.
- In `JournalStream`, this includes real journal-page content matches that are
  currently rendered in the loaded stream range; global matches outside the
  current rendered range become visible after navigation extends the range to
  their date.
- One match is additionally rendered as the active match using a distinct
  highlight treatment from passive matches.
- Search highlights MUST NOT alter text layout, wrapping, or stored content.
- If the query is empty or view search is closed, no search highlights are
  rendered.

---

## 3. Viewport Virtualization

### 3.1 Visible Window
At any time the renderer considers:
- The **focused block**
- All blocks on the current page (the **render neighborhood**)

Neighborhood collection strategy:
- **Single Page Mode**: Collect all blocks from the current page in
  depth-first order
- **Journal Stream Mode**: Collect blocks from the loaded date range (configurable, default 7 days)

Rationale:
- Preserves stable global row ordering for scrolling, cursor projection, and
  mouse mapping on normal pages
- Avoids focus-coupled row pop-in/pop-out while navigating within a page
- Leaves visible-row clipping to the viewport widget, which already renders
  only the rows that fit on screen
- Rendering for any visible row MUST be derived from that row's metadata/config
  and MUST NOT require hidden neighboring rows to reconstruct visual state.

### 3.2 Virtual Rows
The render model is a list of **rows** where each row is:
- A visual line belonging to a block

Row identity:
- `(block_id, visual_line_index)`

### 3.3 Scroll Guard (top & bottom scrolloff)
- The viewport maintains a scroll origin `scroll_top` (index of the first visual row shown).
- Define configurable **scrolloff bands**:
  - `SCROLLOFF_TOP = 4` visual rows (default)
  - `SCROLLOFF_BOTTOM = 4` visual rows (default)
- Scroll behavior:
  - **Bottom guard:** When the cursor's visual row `cursor_vrow` exceeds
    `scroll_top + (viewport_height - 1 - SCROLLOFF_BOTTOM)`,
    set `scroll_top = cursor_vrow - (viewport_height - 1 - SCROLLOFF_BOTTOM)`.
  - **Top guard:** When the cursor moves upward and enters the top scrolloff band
    (`cursor_vrow < scroll_top + SCROLLOFF_TOP`), set
    `scroll_top = cursor_vrow.saturating_sub(SCROLLOFF_TOP)`.
  - Clamp `scroll_top` to `0..=max(0, total_rows.saturating_sub(viewport_height))`.
- **Journal stream exception:** If the cursor is on the first focusable content row
  after a date header, allow `scroll_top = 0` so the full header (including ASCII art)
  can be revealed even when `scrolloff_top` would otherwise keep it clipped.
- Rationale: symmetric behavior—scroll only when the cursor approaches either edge,
  preventing premature upward scrolling while keeping bottom guard behavior unchanged.
- `scroll_top` is part of per-view in-memory state and is restored when returning to a
  view target (see `spec/20-editor-interaction.md`). A view target entered without a
  stored state starts at `scroll_top = 0`; the previous view's offset never carries
  over (for example when leaving the Journal Stream for a page without stored state).

---

## 4. Soft Wrap & Visual-Line Mapping

### 4.1 Definitions
- **Soft wrap** breaks a block's display into multiple visual lines based on available width.
- Visual lines depend on:
  - `viewport_width`
  - block indentation (tree depth)
  - prefix rendering (e.g., bullets, TODO markers) if used

### 4.2 Wrap Width Contract
The effective wrap width for a block is:
- `wrap_width = viewport_width - left_gutter - indent_px - prefix_width`
- All components are measured in terminal cells

Runtime responsibilities:
- `viewport_width` MUST come from the **actual terminal area** reported by the UI backend (e.g., ratatui `frame.area().width`).
- On every terminal resize (or layout change), recompute `viewport_width`, derive the new `wrap_width`, and propagate it to the headless core via `set_wrap_width(width_cells)`.
- Any change to `wrap_width` MUST emit `Invalidation::Layout` before the next render.
- Wrap-cache entries MAY remain keyed by width and be reused lazily across resize-driven width changes, as long as the renderer never reuses an entry whose effective layout inputs no longer match.
- Clamp `wrap_width` to a minimum of 1 cell to avoid division-by-zero behavior.

Initial constraints:
- `left_gutter` MAY be 0
- `prefix_width` MAY be constant (e.g., 2 for "- ")
- Indentation step SHALL be constant (e.g., 2 spaces per depth)

### 4.2a Word-Aware Line Breaking

**Goal:** Improve readability by breaking lines at word boundaries instead of mid-word, while maintaining performance and supporting international text.

#### 4.2a.1 Breaking Strategy

The line breaking algorithm uses a **hybrid approach**:

1. **Primary:** Break at word boundaries (whitespace)
2. **Fallback:** If a single word exceeds `wrap_width`, break at grapheme boundaries
3. **Special handling:** CJK text, non-breaking spaces, punctuation

> **Rationale:** The hybrid approach (word-boundary primary, grapheme fallback for oversized tokens) was chosen. Pure grapheme wrapping everywhere was rejected (poor readability for normal text). Full UAX #14 hyphenation was rejected (complexity not justified for current needs). Simplified CJK line breaking (break between any two CJK characters) was chosen over full kinsoku/UAX #14 for the same reason.

#### 4.2a.2 Word Boundary Detection

**Latin/Western text:**
- Word boundaries are detected using Unicode word segmentation (`unicode-segmentation` crate)
- Break opportunities exist at whitespace characters
- Non-breaking spaces (`\u{00A0}`, `\u{202F}`, `\u{2060}`) prevent breaks

**CJK text (Chinese, Japanese, Korean):**
- CJK ideographic characters can break between any two characters
- Follows simplified Unicode Line Breaking Algorithm (UAX #14) principles
- CJK character ranges:
  - `\u{4E00}..=\u{9FFF}` — CJK Unified Ideographs
  - `\u{3040}..=\u{309F}` — Hiragana
  - `\u{30A0}..=\u{30FF}` — Katakana
  - `\u{AC00}..=\u{D7AF}` — Hangul Syllables

**Mixed text:**
- CJK characters adjacent to Latin text: break allowed at boundary
- Example: `"hello世界world"` can break as `"hello世"` + `"界world"` or `"hello"` + `"世界world"`

#### 4.2a.3 Trailing Whitespace Handling

**Rule:** Trailing whitespace at line breaks is removed from display.

**Rationale:**
- Standard behavior in text editors (VS Code, Sublime, Vim, Emacs)
- Prevents confusing visual artifacts (lone spaces at line start)
- Improves readability

**Implementation:**
- When breaking after a word followed by whitespace, skip the whitespace for the next line
- Next line starts at the first non-whitespace character
- Stored text remains unchanged (whitespace preserved in document)

**Example:**
```
Text: "hello   world test"  (3 spaces between words)
Wrap width: 10

Line 1: "hello"           ← Trailing spaces removed
Line 2: "world test"      ← Starts at 'w', not at spaces
```

#### 4.2a.4 Non-Breaking Spaces

**Characters that prevent line breaks:**
- `\u{00A0}` — Non-breaking space (NBSP)
- `\u{202F}` — Narrow no-break space (NNBSP)
- `\u{2060}` — Word joiner (WJ)

**Behavior:**
- Treated as part of the word (no break opportunity)
- Example: `"100\u{00A0}km"` will not break between "100" and "km"

#### 4.2a.5 Long Word Handling

**Problem:** Words longer than `wrap_width` cannot fit on a single line.

**Solution:** Grapheme-based fallback
- If a word exceeds `wrap_width`, break at grapheme boundaries
- Fill as many graphemes as possible per line
- Continue on next line until word is complete

**Example:**
```
Text: "This is verylongwordthatdoesnotfit here"
Wrap width: 20

Line 1: "This is"
Line 2: "verylongwordthatdoe"  ← Word too long, grapheme-based break
Line 3: "snotfit here"
```

#### 4.2a.6 CJK Line Breaking Rules

**Simplified approach:**
- Break allowed between any two CJK characters
- Break allowed between CJK and non-CJK characters
- No special punctuation rules (Kinsoku Shori)

**Phase 2 (future):** Full Unicode Line Breaking Algorithm
- Implement UAX #14 using `unicode-linebreak` crate
- Support Kinsoku Shori (禁則処理) for Japanese
- Respect punctuation rules for Chinese/Korean

**CJK Detection:**
```rust
fn is_cjk_char(c: char) -> bool {
    matches!(c,
        '\u{4E00}'..='\u{9FFF}' |  // CJK Unified Ideographs
        '\u{3040}'..='\u{309F}' |  // Hiragana
        '\u{30A0}'..='\u{30FF}' |  // Katakana
        '\u{AC00}'..='\u{D7AF}'    // Hangul Syllables
    )
}
```

#### 4.2a.7 Performance Constraints

**Requirements:**
- Wrapping complexity remains O(n) in text length
- No significant performance regression vs. grapheme-based wrapping
- Target: < 4ms for typical block (per spec 9.1)

**Implementation notes:**
- Use `unicode-segmentation::UnicodeSegmentation::split_word_bounds()` for word detection
- Single-pass algorithm: scan text once, accumulate words until width exceeded
- Cache results per `(block_id, wrap_width, revision, render_mode)` as before

#### 4.2a.8 Algorithm Pseudocode

```
function wrap_text_word_aware(text: &str, wrap_width: usize) -> Vec<WrappedRow>:
    effective_width = max(wrap_width, 1)
    rows = []
    current_start = 0
    current_width = 0

    for segment in split_word_bounds(text):
        if segment == "\n":
            // Hard line break
            rows.push(WrappedRow(current_start, current_byte_pos))
            current_start = current_byte_pos + 1
            current_width = 0
            continue

        segment_width = unicode_width(segment)

        if is_whitespace(segment):
            if current_width + segment_width <= effective_width:
                // Whitespace fits, include it
                current_width += segment_width
            else:
                // Whitespace would overflow, break before it
                rows.push(WrappedRow(current_start, current_byte_pos))
                current_start = skip_whitespace(current_byte_pos)
                current_width = 0
        else:
            // Non-whitespace segment (word or CJK characters)
            if current_width > 0 && current_width + segment_width > effective_width:
                // Segment doesn't fit, break before it
                rows.push(WrappedRow(current_start, current_byte_pos))
                current_start = current_byte_pos
                current_width = 0

            if segment_width > effective_width:
                // Segment too long, use grapheme-based fallback
                grapheme_wrap_segment(segment, effective_width, rows, current_start)
                current_start = current_byte_pos + segment.len()
                current_width = 0
            else:
                // Segment fits
                current_width += segment_width

    // Final row
    rows.push(WrappedRow(current_start, text.len()))
    return rows
```

#### 4.2a.9 Acceptance Tests

**WB1 — Word Boundary Breaking**
Given:
- Text: `"hello world test"`
- Wrap width: 10
When:
- Wrap text
Then:
- Line 1: `"hello"`
- Line 2: `"world test"`
- No mid-word breaks

**WB2 — Trailing Whitespace Removal**
Given:
- Text: `"hello   world"` (3 spaces)
- Wrap width: 6
When:
- Wrap text
Then:
- Line 1: `"hello"` (no trailing spaces)
- Line 2: `"world"` (starts at 'w')

**WB3 — Non-Breaking Space**
Given:
- Text: `"100\u{00A0}km per hour"`
- Wrap width: 6
When:
- Wrap text
Then:
- Line 1: `"100 km"` (NBSP prevents break, displayed as normal space)
- Line 2: `"per"`
- Line 3: `"hour"`

**WB4 — Long Word Fallback**
Given:
- Text: `"short verylongwordexceedingwidth end"`
- Wrap width: 10
When:
- Wrap text
Then:
- Line 1: `"short"`
- Line 2: `"verylongwo"` (grapheme-based break)
- Line 3: `"rdexceedin"` (grapheme-based break)
- Line 4: `"gwidth end"`

**WB5 — CJK Character Breaking**
Given:
- Text: `"这是一个测试文本"` (Chinese: "This is a test text")
- Wrap width: 8 (4 CJK chars, each width 2)
When:
- Wrap text
Then:
- Line 1: `"这是一个"` (4 chars)
- Line 2: `"测试文本"` (4 chars)
- Break between any CJK characters allowed

**WB6 — Mixed CJK and Latin**
Given:
- Text: `"hello世界world"`
- Wrap width: 10
When:
- Wrap text
Then:
- Valid breaks: after "hello", between "世" and "界", before "world"
- Example: Line 1: `"hello世"`, Line 2: `"界world"`

**WB7 — Performance Budget**
Given:
- Text: 5000 characters (typical long block)
When:
- Wrap text with word-aware algorithm
Then:
- Wrapping completes in < 4ms
- No regression vs. grapheme-based wrapping

**WB8 — Hard Line Breaks Preserved**
Given:
- Text: `"line1\nline2\nline3"`
- Wrap width: 80
When:
- Wrap text
Then:
- Line 1: `"line1"`
- Line 2: `"line2"`
- Line 3: `"line3"`
- Newlines create hard breaks regardless of width

### 4.3 Mapping Requirements
The system MUST support these operations efficiently:

1. `byte_offset_to_visual_pos(block_id, byte_offset, width) -> (visual_line, visual_x)`
2. `visual_pos_to_byte_offset(block_id, visual_line, visual_x, width) -> byte_offset`
3. `visual_line_count(block_id, width) -> usize`

These mappings MUST be grapheme-aware and width-aware.

**One width per grapheme.** Wrapping, painting, cursor placement and mouse
mapping measure text per grapheme cluster (UAX #29, extended) and give each
cluster the same width: the `unicode-width` string width of the cluster after
control characters are replaced by a space placeholder. Painting puts a whole
cluster into one cell and advances by that width, so a decomposed accent
(`e` + U+0301), an emoji with a variation selector (`❤️`), a skin-tone
modifier (`👍🏽`) or a ZWJ sequence (`👨‍👩‍👧`) occupies exactly the columns
that wrapping reserved for it. A cluster of width 0 is not painted and takes
no column. Terminals that draw such a sequence wider than `unicode-width`
reports are not compensated. Wrapping measures whole words with the
`unicode-width` string width, which equals the sum of their cluster widths
except where `unicode-width` applies a rule across clusters (for example an
Arabic lam-alef ligature); such rows may exceed the wrap width by one column
per ligature (known gap). The same width applies outside the viewport (status
bar, table editor): text is measured, padded and truncated per cluster, and
truncation with `…` never splits a cluster. Block text contains no `\r\n`
pair (spec 95 §9.1.1; paste normalises line endings); a lone `\r` is a
cluster of width 1.

### 4.4 Focus-Aware Render Modes
- **Active block:** raw render mode with markers visible; mapping is 1:1 raw↔display.
  - Active block = cursor.block_id in Edit mode, or selected_block_id in Select mode.
- **Non-active blocks:** render display text with markers hidden; mapping requires `DisplayMapping` (raw↔display) derived from parsed spans.
- Render mode is determined by active block, not solely by cursor presence.

### 4.5 Source Text for Wrapping
- Focused: wrap uses raw text width.
- Non-focused: wrap uses `display_text` from `DisplayMapping` (markers removed).
- Prefix/indent adjustments still apply on top of the chosen text width.

### 4.6 DisplayMapping Contract
- Produced together with parsed formatting for a block.
- Contains `display_text`, `display_spans`, and bidirectional offset maps (`raw_to_display`, `display_to_raw`).
- Required for:
  - cursor mapping in non-focused blocks,
  - wrapping based on visible text,
  - translating MoveUp/Down targets that originate from another block.

### 4.7 Heading Spacing Rows
- Heading spacing (blank lines before/after) is applied as additional visual rows during rendering.
- Spacing rows are layout-only: no bullet, no spans, no cursor targeting; navigation skips them.
- Spacing applies in both focused and non-focused modes for stable layout.
- A block is treated as a heading block when its first logical line is a heading.
- Heading spacing/separators are applied at block level for heading blocks.
- Heading text style is applied only to the first logical line content; additional
  logical lines in the block use normal text styling.

> **Rationale:** Heading detection applies only to the first logical line; spacing/separators remain block-scoped. Applying heading style to all logical lines in a block was rejected (poor readability for mixed-content blocks). A full per-visual-line heading layout refactor was rejected (complexity disproportionate to current needs).

### 4.7a Horizontal Rule Rows
- If block text is exactly `---`, the block is a horizontal-rule block.
- In non-focused display mode, render it as one separator row (no raw `---`
  text), using `visual.horizontal_rule.color`.
- In focused/raw mode, render the stored text (`---`) unchanged.
- Horizontal-rule rows are content-owned rows (selectable via owning block) and
  must remain width-stable (`wrap_width`) across redraws.

**Spacing Suppression:**
- **First block of normal page:** If the first block is a heading, suppress spacing above (spacing = 0)
- **First block after journal date header:** If the first block under a date header is a heading, suppress spacing above (spacing = 0)
- Applies to all heading levels (H1-H4)
- Spacing below is not affected
- Only affects the "above" spacing configured in `HeadingSpacing`

**Single-page property chrome:**
- In Single Page mode, leading page-property blocks do **not** count as prior page content for heading spacing suppression.
- If the first non-property content block on the page is a heading, suppress both `spacing above` and `separator_above`.
- The property/content separator row is UI chrome and does not change this rule.
- Later headings after any non-property content block use their normal configured spacing and separators.

### 4.7.1 Property Separator Row (Single Page)
- When a page has at least one property block and at least one content block, render a single **separator row** between the property area and content area.
- The separator is **UI-only** (not persisted, not part of the document model).
- The separator is **non-selectable** and must be skipped by cursor navigation.
- The separator does not affect block wrapping or layout within blocks.

### 4.7.2 Property Chrome Direction (Proposal Basis)
- The current property area remains functionally block-based and lossless.
- A future visual polish pass SHOULD render page properties as a compact metadata panel rather than as ordinary content rows.
- The preferred direction is:
  - dimmed or tinted property-key labels with stronger visual separation from values
  - a shorter, quieter section divider between properties and content
  - optional chip-like emphasis for comma-separated `tags` values in non-focused display mode only
  - unchanged raw text while the focused property block is actively edited
- This section is a visual direction only; it does not yet authorize behavior or persistence changes beyond the current property renderer.

### 4.8 Collapsed Blocks
- A block is **collapsed** when it has the block property `collapsed:: true`.
- Rendering a collapsed block:
  - Render the block itself normally.
  - **Do not render any descendant rows** (children and deeper) in the visual row list.
  - Hidden descendants are non-selectable and do not participate in cursor navigation.
- Bullet rendering:
  - Use `visual.standard_bullet` for non-collapsed blocks.
  - Use `visual.collapsed_bullet` for collapsed blocks.
  - Bullet width contributes to `prefix_width` for wrap and coordinate mapping.
  - Items of a numbered list show a number instead; its prefix, wrap width and
    coordinate mapping follow `spec/194-numbered-lists.md` §4.
- Behavior is identical in Single Page and Journal Stream modes.

### 4.9 Inline Image Reserved Rows
- The virtual Tasks Overview is an exception: it shows image alt text only,
  without reserved image rows or image-protocol output. Opening a task source
  uses the normal page or journal rendering rules below.
- Non-focused rendering may emit **image placeholder rows** for markdown image
  embeds (`![alt](path)`) when runtime image backend support is active.
- While an active inline-image backend is within its scroll-settle interval,
  protocol image output is suppressed so text scrolling remains responsive;
  visible images are restored after scrolling settles. The settle policy is
  owned by the selected render machine, rather than a shared cross-terminal
  debounce. A suppressed frame defers updating remembered render-command
  state, so the settled frame can restore the images.
- Protocol-cache identity is the resolved image path plus its natural cell
  size. Cache entries are pruned when the visible image identity set changes,
  not for position, crop, or scroll-only changes. Unsupported terminals keep
  stable placeholder layout without protocol output; disabled image rendering
  remains inactive.
- Runtime backend integration SHOULD use `ratatui-image` protocol abstraction
  (instead of direct terminal-specific subprocess calls), while keeping
  renderer-owned row layout deterministic.
- Placeholder rows are part of the normal visual row list:
  - they consume viewport height,
  - they participate in scroll offset calculations,
  - they move with the same row-based scrolling behavior as text rows.
- One Markdown image embed produces at most one contiguous placeholder region,
  even when its visible alt text wraps across multiple visual rows. That
  region follows the final visual row containing the alt text.
- Placeholder geometry renders at the image's **natural cell-equivalent
  size** whenever it fits in the available room; partial scrolling is
  expressed as cropping (never refitting):
  - Natural cell-equivalent size =
    `(ceil(image_w_px / cell_w_px), ceil(image_h_px / cell_h_px))`
    using `Picker::font_size()`.
  - Available width = remaining content width on the row (`wrap_width`
    minus indent and bullet).
  - Available height =
    `floor(visible_viewport_height × visual.inline_images.max_viewport_height_fraction)`,
    minimum 1 row. The viewport height is the **full visible area** —
    not the rows remaining below the image's current y-position.
  - If natural ≤ (available_w, available_h): reserve at natural size.
    Otherwise scale proportionally to the available box.
  - Reserved size is constant for as long as the image's pixel
    dimensions and the viewport size are unchanged. Scrolling does
    **not** change reserved size.
  - When some reserved rows are scrolled off a viewport edge, the draw
    rect is the visible subset, but the protocol image stays at
    reserved size; the off-screen rows are cropped (`Resize::Crop` with
    `clip_top` set when the top of the image has scrolled past the
    viewport top).
- Reserved row count matches the placeholder height so following text
  starts directly under the image.
- Following text rows are rendered **after** the reserved image rows (text is
  displaced, not overlaid).
- Focused mode does not emit placeholder rows for the active block (raw syntax
  remains visible in edit mode).
- If runtime image rendering is unavailable/fails for a row, renderer falls back
  to text-only behavior (alt text, no placeholder rows) without corrupting frame
  output.
- Image draw commands are derived from visible placeholder row geometry, not
  from absolute overlay coordinates tied only to text byte offsets.

### 4.10 Task Status Rendering
- A block is treated as a task-status block when raw text starts with one of:
  - `TODO `
  - `DOING `
  - `DONE `
- Task keywords remain visible in both focused and non-focused render modes.
- Status styling is split into:
  - keyword style (bold/italic/dim/color per status)
  - task-text color per status (text after the first separating space)
- Task status styling affects only paint/style spans; it must not alter row
  structure, wrap widths, or cursor coordinate mapping.
- For wrap and mapping, status keyword and separating space count as normal
  visible text cells.
- Task keyword is part of row text content (not a bullet/prefix layer).

---

## 5. Caching Strategy

### 5.1 Cache Key
Visual-line mapping and wrapped rows MUST be cached per:
- `(block_id, wrap_width, block_revision, render_mode, text_variant)`

Where:
- `render_mode` ∈ { `FocusedRaw`, `NonFocusedDisplay` }
- `text_variant` ∈ { `Source`, `TaskCockpit`, `TaskCockpitCompact` }:
  `Source` renders the block text as stored; `TaskCockpit` is the cockpit
  Task column presentation of `spec/180-task-cockpit.md` §3.4;
  `TaskCockpitCompact` is the narrow-viewport compact presentation of the same
  section, which keeps the status keyword. The same discriminator applies to the
  format and syntax-highlight caches. A variant never serves another
  variant's lookups; block invalidation removes all variants.

Where:
- `block_revision` increments on any mutation to the block's text

### 5.2 Cache Contents
For each cache entry, store:
- `wrapped_rows: Vec<WrappedRow>`
- For `NonFocusedDisplay` entries, a `DisplayMapping` (raw↔display) and display-oriented spans

Where each `WrappedRow` contains:
- `start_byte: usize` inclusive
- `end_byte: usize` exclusive
- `display_width: usize` (cell width)
- Optional: `grapheme_x_index -> byte_offset` mapping for fast cursor placement

### 5.3 Invalidation Rules
Cache entry MUST be invalidated when:
- block text changes (revision changes)
- wrap_width changes for that specific cached width/input combination
- prefix/indent parameters change
- render_mode changes due to active block change (Edit ↔ Select or different selection):
  - previous active block: drop `FocusedRaw`, ensure `NonFocusedDisplay` available on next render
  - newly active block: drop `NonFocusedDisplay`, ensure `FocusedRaw` recomputed on next render

Width-specific entries for prior wrap widths MAY remain cached separately after a resize and be reused if the same effective width reappears later. Implementations SHOULD bound cache growth with explicit entry limits or eviction.

### 5.4 Partial Reflow
On text mutation within a block:
- Reflow MAY be limited to that block only
- The neighborhood render model MUST be updated if the block's visual line count changes

---

## 6. Cursor Placement & Preferred Column

### 6.1 Preferred Column (preferred_visual_x)
- Vertical moves set the cursor's visual target x
- Horizontal moves update preferred_visual_x to current visual x

### 6.2 Placement Rule
When moving vertically:
- If the target visual line has fewer columns, cursor snaps to nearest valid column
- Mapping uses display cell widths (unicode-width), not bytes

### 6.3 Cross-Block Movement
When moving from block A to block B:
- Use the same preferred_visual_x in block B
- Cursor snaps to nearest valid position in block B's first/last visual line as per interaction spec

---

## 7. Redraw Strategy (No Full Re-render)

### 7.1 Frame Composition
Each UI update performs:
1. Determine viewport geometry
2. Update render neighborhood if focus changed beyond thresholds
3. Ensure wrap caches are available for visible blocks (lazy compute)
   - on focus change, enqueue rewrap for old/new focus blocks using respective render_mode
4. Clear viewport area (using ratatui's `Clear` widget) to prevent rendering artifacts from previous frames
5. Render only the rows that fit on screen

**Rationale for viewport clearing:**
- Ratatui reuses buffers between frames
- Widgets only render their own content lines
- When switching view modes (e.g., Journal Stream → Single Page), the new mode may have fewer lines
- Without clearing, remnants from the previous frame remain visible at the bottom of the viewport
- Explicit clearing ensures a clean slate for each frame, similar to how overlays are handled

### 7.2 Incremental Updates
The following events SHALL trigger limited recomputation:
- **Keystroke inserting/deleting text**: reflow only current block
- **Split/Merge**: reflow affected blocks and update neighborhood indices
- **Indent/Outdent**: reflow affected subtree (indent impacts wrap_width)
- **Resize**: reflow all visible blocks for the current effective width, but still only within neighborhood. Prior-width cache entries MAY remain available for later reuse within the cache's bounded eviction policy.

### 7.3 ratatui Constraints
Given ratatui's typical full-frame draw model:
- The application MAY redraw the full frame, BUT it MUST NOT recompute wrap/layout for the entire document.
- Expensive work is in wrapping/mapping; that must stay bounded.

---

## 8. Rendering Output Format

### 8.1 Block Prefix
Each block is rendered as:
- optional indentation spaces
- optional prefix (e.g., "- ")
- wrapped text rows

Rendering baseline:
- No inline formatting required to affect layout
- Inline markup may be displayed verbatim (e.g., "**bold**")

Task status keyword (`TODO` / `DOING` / `DONE`) is rendered within the wrapped
text body, not as a structural prefix alongside bullets/indent.

### 8.2 Cursor Rendering
- Cursor is shown at the mapped terminal cell position
- If terminal backend requires, render a highlighted cell

---

## 9. Performance Budgets & Instrumentation

### 9.1 Budgets
- Wrap+map recomputation per keystroke (typical): target < 4ms
- Total update (event processing + compute + draw): target < 16ms
- Worst case per keystroke: hard limit < 50ms
- The UI loop MAY process a small bounded batch of already queued input events
  before drawing the next frame, as long as input ordering is preserved and the
  visible result matches sequential processing of the same event stream

### 9.2 Metrics
The application SHOULD record:
- number of blocks reflowed per update
- time spent in wrapping
- time spent in mapping
- time spent in draw call

A debug overlay MAY be implemented (future) to show these stats.

---

## 10. Acceptance Tests

### R0 – Focus mode mapping switch
Given:
- Block A focused (raw mode), Block B non-focused (display mode)
When:
- MoveDown crosses into Block B
Then:
- Block B uses display-based wrap/mapping; cursor lands at display x derived from Block A preferred_visual_x via DisplayMapping.

### R1 – Stable Mapping Roundtrip
Given:
- A block with unicode + wrapping
When:
- Convert byte_offset -> visual_pos -> byte_offset
Then:
- Resulting byte_offset is the same or nearest valid grapheme boundary

### R2 – Resize Rewrap
Given:
- A viewport width W1 and a block wrapping into N lines
When:
- Resize to width W2
Then:
- Cache invalidated for (block_id, W1)
- New wrapped rows produced for (block_id, W2)
- Cursor remains at same logical position (byte_offset) after resize

### R3 – No Full Document Reflow on Keystroke
Given:
- Document with 10k blocks
When:
- Insert a character in focused block
Then:
- Only focused block wrap cache recomputed
- Total update within budget

### R4 – Indent Changes Wrap Width
Given:
- A long line near wrap boundary
When:
- Tab (indent) increases prefix/indent width
Then:
- Wrap width decreases, block rewrap occurs
- Visual lines update correctly and cursor stays stable

### R5 – Journal Stream Block Collection
Given:
- Journal Stream mode with 2025-12-18 and 2025-12-19 loaded
- Each day has 3 blocks
When:
- Render neighborhood collected
Then:
- Blocks appear in order: DateHeader(12-19), blocks 1-3, DateHeader(12-18), blocks 1-3
- Total of 2 headers + 6 content blocks

### R6 – Date Headers Are Skipped in Navigation
Given:
- Journal Stream with date header between two days
- Cursor in last block of day 1
When:
- MoveDown executed
Then:
- Cursor lands in first block of day 2
- Date header is not a valid cursor target

### R7 – Lazy Load Trigger
Given:
- Journal Stream with 7 days loaded
- Cursor moves to within 3 blocks of oldest loaded day
When:
- MoveUp executed
Then:
- ExtendStreamUpward triggered
- Additional 7 days loaded (if they exist)
- UI remains responsive (< 50ms for load trigger)

### R8 – Wrap Cache Shared Across View Modes
Given:
- A block viewed in Single Page mode (cached at width W)
When:
- Switch to Journal Stream mode (same width)
Then:
- Same cache entry is reused
- No rewrap occurs for unchanged blocks

### R9 – Journal Stream Initial Load Performance
Given:
- 30 days of journal content (average 10 blocks/day)
When:
- OpenJournalStream executed
Then:
- Initial 7 days loaded in < 100ms
- First frame rendered within performance budget

### R10 – Date Header Visual Row Identity
Given:
- Date header for 2025-12-19 in stream
When:
- Row identity queried
Then:
- Returns (DateHeader, 2025-12-19)
- Not (block_id, visual_line_index)

### R11 – Bottom scrolloff of 4 rows
Given:
- Viewport height `H = 20` rows
- Default bottom scrolloff `SCROLLOFF_BOTTOM = 4`
When:
- Cursor moves downward from the first visual row
Then:
- `scroll_top` stays `0` while `cursor_vrow <= 15` (i.e., cursor still at least 4 rows above bottom)
- On `cursor_vrow = 16`, `scroll_top` updates so the cursor appears at row `H - 1 - SCROLLOFF_BOTTOM = 15`
- Moving the cursor back up clamps visibility without dropping `scroll_top` below `0`

### R12 – Inline Image Rows Displace Text and Scroll Naturally
Given:
- A non-focused block containing `![A](local.png)` followed by normal text
- Inline image backend support enabled
When:
- Visual rows are built and viewport is scrolled
Then:
- Image placeholder rows are present in the visual row list
- Following text appears after these rows (no overlay-on-text behavior)
- Scrolling moves image rows and following text together with stable row order

### R13 – Wheel Anchor Identity Is Stable for Decor Rows
Given:
- Journal Stream visual rows containing multiple non-text decor rows for the
  same block (e.g., heading spacing + heading separator), where raw
  `line_index` may be identical
When:
- Wheel scroll captures an anchor on one specific decor row and stream rebuild
  prepends/appends rows due to lazy loading or unloading
Then:
- Anchor restoration resolves to that exact decor row identity (same row kind +
  same intra-block discriminator), not to a neighboring decor row
- Applying wheel delta does not cause oscillation/jitter between adjacent rows

### R14 – Task Status Styling Does Not Affect Mapping Geometry
Given:
- Two blocks with identical text length, one with task status (`TODO Plan`) and
  one plain (`Plan`), rendered at the same wrap width
When:
- Cursor mapping and click-to-position are computed
Then:
- Status styling changes only color/modifier spans
- Wrapping and coordinate mapping remain deterministic and width-accurate
- `TODO` keyword and separating space are treated as normal visible text cells

---

## 11. View Modes

The viewport can operate in different modes depending on the content being displayed.

### 11.1 ViewMode Enumeration

```
ViewMode {
  SinglePage(PageKey)
  JournalStream {
    anchor_date: NaiveDate      // Current focus date
    loaded_range: DateRange     // Days currently loaded
  }
  TasksOverview {
    page_title: String          // Configured virtual page title
  }
}
```

### 11.2 Single Page Mode (Default)

In Single Page mode:
- The viewport displays blocks from exactly one page
- Block collection uses `page.root_blocks` as the source
- Navigation stays within page boundaries
- This is the default mode for non-journal pages

### 11.3 Journal Stream Mode

In Journal Stream mode:
- The viewport displays blocks from multiple journal pages concatenated chronologically
- Journal pages are sorted by date (newest at top, oldest at bottom)
- Each day's blocks are separated by a virtual date header
- Navigation crosses day boundaries seamlessly
- New days are loaded dynamically as the cursor approaches boundaries

### 11.4 Tasks Overview / Task Cockpit Mode

The existing `TasksOverview` target renders the Task Cockpit of
`spec/180-task-cockpit.md`: open tasks default to Overdue, Today, Upcoming
and No date groups; alternate grouping is by source page. If enabled, DONE
tasks appear in a separate Completed group in both modes. All group headers
and spacing are non-selectable. Task rows have cockpit-only visual
indentation under the headers and never inherit the source block's
indentation. They use the table row layout of `spec/180-task-cockpit.md`
§3.4 (Priority, Status, Task, Due, Time, Source columns with one column header);
narrow panes drop the Source column and then fall back to the compact
layout with a secondary detail line. Wrapped text and details retain their
own alignment and remain visible in narrow panes.
The optional Time field and derived source-page duration/warning line follow
`spec/184-task-time-tracking.md` §§3–4; those source-page lines are presentation
only and cannot become cursor targets, stored text or independent blocks.

The view is Select-only and virtual/read-only. Source-backed cockpit commands
perform mutations on the real block through their own transactions, not by
editing a virtual task row.

## 12. Journal Stream Block Collection

### 12.1 Block Source

When in Journal Stream mode, block collection follows this algorithm:

```
fn collect_journal_stream_blocks(anchor_date, loaded_range) -> Vec<StreamBlock>:
    blocks = []
    for date in loaded_range (newest to oldest):
        page_name = format_date(date)  // YYYY-MM-DD
        if page = document.get_page(page_name):
            blocks.append(DateHeader { date })
            for root_id in page.root_blocks:
                blocks.append(ContentBlock { block_id: root_id, source_page: page_name })
                collect_dfs(root_id, blocks)  // Children
    return blocks
```

### 12.2 StreamBlock Types

The stream contains two types of renderable items:

1. **DateHeader** — Virtual row marking day boundaries
   - Not a real block; cannot be edited
   - Rendered as: `── YYYY-MM-DD ──` (centered, styled)
   - Does not participate in cursor navigation (skipped)

2. **ContentBlock** — Regular block from a journal page
   - Normal block rendering with wrap/indent
   - Tracks source page for editing operations
   - Cursor can navigate into and edit these blocks

### 12.3 Default Loaded Range

Initial load:
- `days_before = 7` (previous week)
- `days_after = 0` (no future days initially)

These are tuning parameters and MUST be configurable.

### 12.4 Block-to-Page Mapping

In Journal Stream mode, the system MUST maintain a mapping:
- `block_id -> source_page_key`

This mapping is used for:
- Determining which page to persist on edit
- Correct invalidation on structural changes
- Undo/redo targeting the correct page

### 12.5 Tasks Overview / Task Cockpit Collection

Collect recognised TODO/DOING task blocks from normal, journal and mounted
sources in stable source order, excluding template subtrees. Include DONE
only when Show completed is enabled. Interpret task properties, assign groups
and sort according to `spec/180-task-cockpit.md` §§1–3. Rebuild due groups
on local-day change without modifying document or creating journal pages.

Rows comprise non-selectable date/Completed headers, non-selectable source-page
headers in alternate grouping, and selectable task rows. Every task row
retains `source_page_key` and `source_block_id`; no virtual block is persisted.
Selection restoration follows `spec/60-content-formatting.md` §4.6.
Respect the responsiveness contract in `spec/10-core-architecture.md`.

## 13. Lazy Loading in Journal Stream

### 13.1 Load Triggers

Dynamic loading occurs when:
- Cursor moves within N blocks of the loaded boundary
- Viewport scroll position moves within N visual rows of the loaded boundary
- User explicitly requests older/newer days

Threshold: `N = 3` from boundary (configurable)

Mouse wheel behavior:
- Mouse wheel scrolling does not move the cursor.
- Therefore, lazy-loading checks for mouse wheel input MUST use viewport
  position (`scroll_offset` + viewport height), not cursor position.
- Top/newest boundary proximity triggers upward extension.
- Bottom/oldest boundary proximity triggers downward extension.
- When both boundaries are near (short streams), wheel-triggered extension MUST
  stay direction-locked to the wheel hint. It MUST NOT fall back to the
  opposite extension direction.
- When extension/unloading changes row counts above the viewport, wheel scroll
  MUST preserve visual continuity via stable row anchoring before applying
  wheel delta.
- Wheel row anchoring MUST use a unique visual-row identity for the captured
  row. Ambiguous keys (e.g., multiple rows sharing only `(block_id,
  line_index)`) are not allowed.
- For stream content rows where `line_index` is not unique (including
  decoration/layout rows such as spacing, heading separators, image
  placeholders, or error placeholders), the anchor identity MUST include:
  - row kind (`VisualRowKind`)
  - a stable intra-block row discriminator for that frame (e.g., ordinal within
    the same `(block_id, kind, stream_context)` group)
- Anchor restoration after a stream rebuild MUST resolve back to the same
  visual row identity (not merely any row of the same block), otherwise wheel
  scroll continuity is considered broken.

### 13.2 Upward Loading (Newer Days)

When cursor/viewport approaches the top of the newest loaded day:
1. Identify the newest loaded date
2. If newer days exist (up to today), load up to `days_batch = 7` days
3. Prepend blocks to the stream
4. Update `loaded_range.end`
5. Invalidate viewport

### 13.3 Downward Loading (Older Days)

When cursor/viewport approaches the bottom of the oldest loaded day:
1. Identify the oldest loaded date
2. Load the next `days_batch = 7` older days with files
3. Append blocks to the stream
4. Update `loaded_range.start`
5. Invalidate viewport

### 13.4 Empty Days

Days without journal pages are skipped:
- No DateHeader rendered for non-existent days
- Loading continues until `days_batch` existing pages are found OR a hard limit is reached
- Lazy-loading must not create missing day files/pages while extending the range
- Exception: Today's page may be created by Journal Stream initialization (outside lazy-loading)

Hard limit: `max_days_scan = 365` days in any direction

### 13.5 Performance Constraints

Lazy loading MUST respect performance budgets:
- Initial load: target < 100ms for 30 days of content
- Incremental load: target < 50ms for 7 additional days
- No blocking of UI during load (load in background, then update)

### 13.6 Unloading Strategy

To prevent unbounded memory growth and performance degradation, days are automatically unloaded when the loaded range exceeds `max_loaded_days` (default: 30).

**Configuration:**
- `editor.max_loaded_days`: Maximum number of days to keep loaded (default: 30, range: 7-365)

**Unloading Trigger:**
- After `ExtendStreamUpward` or `ExtendStreamDownward` commands
- Only if `loaded_range.days_count() > max_loaded_days`

**Removal Strategy:**
- Remove days from the **opposite end of the extension direction**
- After extending toward older days (downward extension): remove newest days
- After extending toward newer days (upward extension): remove oldest days
- Remove enough days to bring count back to `max_loaded_days`

**Implementation:**
1. Determine extension direction (toward oldest or newest boundary)
2. Remove days from the opposite side of that direction
3. Keep at least one loaded day
4. Update `loaded_range` to reflect new boundaries
5. Invalidate viewport and re-render

**Special Cases:**
- `JumpToTodayAndEdit`: Replaces entire range with fresh 7-day range (today + up to 6 most recent files)
- Range never exceeds 7 days after this command
- This prevents unbounded growth when jumping from far past to today

---

## 14. Virtual Date Headers

### 14.1 Rendering

Date headers are rendered as visual separators:

```
┌─────────────────────────────────────────────┐
│           ── 2025-12-19 ──                  │
├─────────────────────────────────────────────┤
│ - First block of the day                    │
│ - Second block                              │
│           ── 2025-12-18 ──                  │
│ - First block of previous day              │
└─────────────────────────────────────────────┘
```

### 14.2 Header Properties

- Height: 1 visual line (not wrapped)
- Style: dimmed/muted color, centered text
- Not selectable: cursor skips over headers
- Not editable: no block operations apply

### 14.3 Navigation Around Headers

When moving vertically:
- MoveUp from first block of a day → last block of previous day (skip header)
- MoveDown from last block of a day → first block of next day (skip header)

Headers are not included in the block collection (they are virtual rows only).

### 14.4 Visual Row Identity

For date headers, the row identity is:
- `(DateHeader, date)` instead of `(block_id, visual_line_index)`

This allows caching and stable identification.

---

## 15. Cursor Behavior in Journal Stream

### 15.1 Cross-Day Navigation

Vertical navigation in Journal Stream:
- Cursor moves between days seamlessly
- `preferred_visual_x` is preserved across day boundaries
- Date headers are transparently skipped

### 15.2 Block Occurrence Identification

The cursor MUST track:
- `block_id` — The actual block being edited
- `source_page` — Derived from block-to-page mapping (not stored in cursor)
- `single_page_context` (SinglePage only) — distinguishes where a block instance is rendered:
  - `MainContent`
  - `Backlinks`
- `stream_context` (Journal Stream only) — distinguishes where a block instance is rendered:
  - `MainContent`
  - `Backlinks { host_page_key }` (backlinks section belonging to a specific day/page)

Rationale:
- In SinglePage, a self-link source may appear once in authored main content and
  once again in the page's rendered Backlinks section.
- In Journal Stream, the same `block_id` can appear multiple times (once in its source day,
  and once or more as a rendered backlink in other days).
- Cursor placement, selection highlighting, scrolling, and mouse row mapping MUST
  therefore resolve by `(block_id, single_page_context)` in SinglePage and
  `(block_id, stream_context)` in Journal Stream, not by `block_id` alone.

### 15.3 Editing Context

When editing in Journal Stream:
- InsertText, DeleteBackward, etc. operate on `cursor.block_id`
- The affected page is determined via block-to-page mapping
- Invalidation includes `Invalidate::Block(block_id)` as normal
- Persistence targets the correct page file
- If the active render instance is a backlinks row, editing still mutates the same source block.
  Only visual targeting/scrolling is scoped by `stream_context`.

### 15.4 Structural Operations

SplitBlock in Journal Stream:
- New block is created in the same page as the current block
- Block ordering follows normal page semantics
- Undo/redo restores correct page state

### 15.5 Query Block Result Rendering

Query blocks are defined in `spec/60-content-formatting.md` §3.6 and render as
computed, block-local result views while non-focused.

**Focused/Edit mode:**
- The active query block renders its raw stored text exactly, including
  `{{query` and `}}`.
- No computed query result is shown while the block is focused for editing.

**Non-focused / Select mode:**
- A recognized query block renders its computed result instead of the raw query
  text.
- v1 supports exactly one query result presentation: `VIEW TABLE`.

**`VIEW TABLE` presentation:**
- The result renders as a visual table owned by the source query block.
- Table columns come from the `SELECT` projections in query order.
- Column headers use the explicit projection aliases when present.
- If no alias is present, the renderer derives a readable header from the field
  path.
- Result rows are ordered by the executor's deterministic query result order;
  equal inputs must produce stable row ordering.
- Scalar property values render as plain cell text.
- Multi-value property values render as a comma-separated cell string in v1.
- `page.link` cells render with ordinary page-link styling/interaction semantics
  rather than as inert plain text.

**Layout and styling:**
- Query result tables reuse the ordinary table layout pipeline and width rules
  where practical, so table sizing/overflow stays visually consistent with
  Markdown tables.
- Query result rendering remains block-local; it must not trigger whole-document
  layout scans beyond the normal invalidation scope for affected blocks.

**Empty results:**
- When a valid query returns zero rows, the block renders a table with headers
  plus a compact localized empty-state row or message indicating that no rows
  matched.

**Error states:**
- If the query container is recognized but parsing or semantic analysis fails,
  non-focused rendering shows a compact localized query error presentation owned
  by the same block.
- Query errors must not panic the renderer and must not fall back to treating
  the block as ordinary prose once it has been recognized as a query block.
- Runtime query-execution failures, if any occur, render as a localized query
  failure state instead of crashing the viewport.

**Selection and targeting:**
- Rendered query result rows remain owned by the single source query block for
  block selection purposes.
- Query result rows do not become independently selectable document blocks in
  v1.

---

## 16. Open Questions (Explicitly Deferred)
- Inline formatting affecting display width (links)
- Horizontal scrolling vs wrap-only behavior
- Multiple panes / backlinks panel affecting viewport width
- Collapsible days in Journal Stream
- Search within Journal Stream
- Jump to specific date in stream

---

## End of Spec
### 4.8 Selection Highlight (visual only)
- Selected block and its descendants render with a subtle background tint (configurable; default: shaded version of terminal background).
- Highlight applies to all visual rows of those blocks (including wrapped lines).
- No layout impact: wrapping, widths, and spacing must be unchanged by highlighting.
- Date headers, spacing rows, and property separators are not selectable and must not be highlighted.

## 17. Mouse Coordinate Mapping

### 17.1 Overview

Mouse interaction requires bidirectional mapping between screen coordinates and document positions.

**Forward Mapping (Rendering):**
- Document Position `(block_id, char_offset)` → Screen Position `(column, row)`
- Already implemented via `ViewportWidget`, `PageViewportWidget`, `StreamViewportWidget`

**Reverse Mapping (Mouse Input):**
- Screen Position `(column, row)` → Document Position `(block_id, char_offset)`
- **New requirement for mouse support**

### 17.2 Coordinate Systems

**Screen Coordinates:**
- Origin: Top-left of terminal window `(0, 0)`
- Units: Terminal columns and rows
- Provided by crossterm `MouseEvent { column, row }`

**Viewport Coordinates:**
- Origin: Top-left of content area (excluding status bar, headers)
- Adjusted for `scroll_offset`
- Units: Visual row index and column

**Document Coordinates:**
- Block ID + character offset (byte offset in UTF-8 string)
- Grapheme-cluster aligned

### 17.3 Reverse Mapping Algorithm

**Input:** Screen coordinates `(screen_col, screen_row)` from mouse event

**Output:** Document position `(block_id, char_offset)` or `None` (if outside content)

**Steps:**

1. **Viewport Boundary Check**
   - Check if `(screen_col, screen_row)` is within content area
   - Exclude status bar, page headers, date headers (optional: jump to first block)
   - Return `None` if outside content area

2. **Screen → Visual Row Index**
   - Adjust for viewport area offset: `viewport_row = screen_row - viewport_area.y`
   - Adjust for scroll: `visual_row_index = viewport_row + scroll_offset`
   - Bounds check: `visual_row_index < visual_rows.len()`

3. **Visual Row → Block ID**
   - Lookup `visual_rows[visual_row_index]`
   - Extract `block_id` from `VisualRow`, `PageVisualRow`, or `StreamVisualRow`
   - Handle special rows (headers, spacing, error placeholders) → return `None` or jump to first block

4. **Visual Column → Character Offset**
   - Adjust for viewport area offset: `viewport_col = screen_col - viewport_area.x`
   - Subtract indent width: `col_after_indent = viewport_col - (depth * indent_width)`
   - Subtract bullet prefix width: `col_after_bullet = col_after_indent - bullet_width`
   - Subtract code block decorations (borders, line numbers, language labels)
   - Map to character offset in `visual_row.text` (accounting for wrapping)
   - **Round to nearest character to the left** (grapheme boundary)
   - Clamp to `[0, block.text.len()]`

5. **Visual Line → Absolute Offset**
   - If block has multiple visual lines (wrapping), determine which visual line was clicked
   - Accumulate character offsets from previous visual lines
   - Add offset within current visual line
   - If block references were resolved for display, convert the offset in the
     resolved text to the offset in the stored text; an offset within the
     displayed text of a reference becomes the start of the reference
     (`spec/20-editor-interaction.md` §10.3)

**Edge Cases:**
- **Click on indent/bullet:** Treat as offset 0 of that visual line
- **Click right of text:** Treat as end of visual line
- **Click on wrapped line:** Accumulate offsets from previous visual lines
- **Click on code block border:** Treat as offset 0 of that line. The top and
  bottom border rows hold no line; they stand for the start of the adjacent
  code row
- **Click on empty block:** Return offset 0

### 17.4 Widget Refactoring for Coordinate Mapping

**Problem:** Current widgets (`ViewportWidget`, `PageViewportWidget`, `StreamViewportWidget`) have duplicated rendering logic, making coordinate mapping implementation repetitive.

**Solution:** Extract common rendering logic into shared helper functions.

**Shared Helpers (in `src/ui/renderer/helpers.rs`):**

1. **`scroll_to_cursor()`**
   - Generic scroll calculation
   - Input: `(cursor_row, scroll_offset, available_height, config)`
   - Output: `new_scroll_offset`

2. **`get_border_chars()` + `get_border_style()`**
   - Border character mapping
   - Border style calculation

3. **`render_content_row()`**
   - Indent + bullet + text rendering
   - Code block decoration rendering
   - Returns: `(content_start_x, content_width)` for coordinate mapping

4. **`render_cursor()`**
   - Cursor cell highlighting
   - Input: `(cursor_pos, rows, area, buf, config)`

5. **`calculate_content_offset()`** (NEW for mouse support)
   - Reverse mapping: visual column → character offset
   - Input: `(visual_col, depth, line_index, code_block_role, config)`
   - Output: `char_offset`

**Benefits:**
- Reduce duplication (~200 lines)
- Single implementation of coordinate mapping logic
- Easier testing (unit tests for helpers)
- Consistent behavior across all widgets

### 17.5 Implementation Notes

**Coordinate Mapping Storage:**
- Visual rows already contain `block_id`, `depth`, `line_index`, `code_block_role`
- No additional storage needed for reverse mapping
- Calculation is stateless (based on config + visual row metadata)

**Performance:**
- Reverse mapping is O(1) per click (no iteration over all blocks)
- Visual row lookup is O(1) (array index)
- Character offset calculation is O(n) where n = visual line length (typically < 100 chars)

**Testing Strategy:**
- Unit tests for `calculate_content_offset()` with various scenarios
- Integration tests for full screen → document mapping
- Acceptance tests for click behaviors (see spec/20-editor-interaction.md §10.5)
