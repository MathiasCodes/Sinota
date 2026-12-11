# Metadata Views / Property Browser MVP

## Depends on
  - `spec/10-core-architecture.md`
  - `spec/20-editor-interaction.md`
  - `spec/50-command-model.md`
  - `spec/68-quickopen-content-search.md`
  - `spec/95-persistence.md`

---

## 1. Goal

Expose existing page metadata as a first-class navigation and discovery surface.

Sinota already supports:
- page-property editing and persistence
- property autocomplete
- tag targets
- query blocks over `page.properties.<key>`

This initiative adds a direct browse layer so metadata can be explored without
writing query blocks manually.

---

## 2. Scope

### 2.1 In Scope (MVP)

- Virtual property targets for:
  - a property key
  - a property key plus concrete value
- Workspace-wide indexing of known property keys and values
- Read-only property browse views
- Quick Open discovery/opening for property targets
- Deterministic navigation from property views back to source pages

### 2.2 Out of Scope (MVP)

- Inline editing inside property views
- Multi-filter expressions such as `status=open AND priority=high`
- Saved custom metadata views
- Arbitrary table builder UX beyond existing query blocks
- Replacing or generalizing the query-block language in this initiative

---

## 3. Virtual Property Targets

### 3.1 Syntax

Property targets use explicit virtual-target syntax:

- `property:<key>`
- `property:<key>/<value>`

Examples:

- `property:status`
- `property:status/open`
- `property:priority/high`

### 3.2 Semantics

- `property:<key>` opens a key-level browse view.
- `property:<key>/<value>` opens a value-level browse view.
- Property targets are virtual views only and MUST NOT create or persist page
  files.
- Property targets participate in navigation history like existing virtual
  targets.

### 3.3 Normalization

- Matching is case-insensitive.
- The canonical lookup key for property names is lowercase.
- The canonical lookup form for property values is key-specific:
  - `tags` values use case-insensitive trimmed matching per existing tag-like
    semantics
  - all other keys use trimmed case-insensitive matching for target resolution
- Display text preserves the most appropriate human-facing form available from
  indexed source data.

---

## 4. Property Data Model

### 4.1 Property Key Index

Sinota maintains an in-memory workspace index of known page-property keys.

The index MUST:
- collect keys from normal pages
- exclude journal pages from key/value contributions in the MVP so metadata
  browse surfaces stay aligned with existing property-autocomplete and alias
  source behavior
- deduplicate keys case-insensitively
- expose deterministic sorted iteration for UI surfaces

### 4.2 Property Value Index

For each known key, Sinota maintains an in-memory index of known values.

The index MUST:
- preserve separation between canonical lookup form and display form
- deduplicate values according to the key's matching semantics
- exclude journal-page values in the MVP together with their keys
- support efficient retrieval of:
  - all known values for a key
  - all pages matching a key/value target

### 4.3 MVP Value Semantics

- `tags` is treated as a multi-value property.
- All other keys are treated with current page-property scalar semantics for
  filtering/browsing consistency with the query engine.
- If multiple property blocks with the same non-`tags` key exist on a page, the
  MVP uses the same effective-value rule already used by query evaluation.

---

## 5. Property Browse Views

### 5.1 Key-Level View

Opening `property:<key>` shows a read-only overview of known values for that
key.

The view MUST:
- be virtual and read-only
- present deterministic grouping by property value
- show a stable count or list context for each value group
- allow opening a narrower value-level target from the selected value row
- resolve the same canonical key/value identity for ordinary `Enter`, active
  actionable opening, and reference-pane actionable opening
- open the value-level target in the chosen destination pane in forced Select mode
  with no selected block or source reveal, without materializing a Markdown page

The exact row presentation may evolve, but the MVP should optimize for quick
navigation rather than dense editing.

### 5.2 Value-Level View

Opening `property:<key>/<value>` shows a read-only list of matching pages.

The view MUST:
- list matching source pages in deterministic order
- remain block-safe and page-centric
- allow `Enter` on a row to open the source page
- support navigation-history roundtrip
- resolve the same concrete existing page for ordinary `Enter`, active actionable
  opening, and reference-pane actionable opening
- open an actively chosen source page in Select mode with no selected block under
  the normal carry-over rule; open it in the reference pane in Select mode with no
  selected block or source reveal

### 5.3 Interaction Constraints

- Property views are Select-mode only in the MVP.
- Direct text editing commands are no-op in these views.
- View state may restore selected rows, but never non-row decorative elements.
- Row activation updates only the destination pane's navigation history and
  preserves global undo/redo.
- Missing, empty, or stale row identity exposes no actionable target and performs a
  silent successful no-op through the actionable commands.

---

## 6. Quick Open Integration

Quick Open may surface property targets as a dedicated result type.

The MVP MUST define:
- how users discover property targets from typed queries
- whether property targets appear in a dedicated `PROPERTIES` section
- deterministic ranking relative to page, tag, and block results

For the MVP, property targets are discovered only through explicit
`property:`-prefixed queries so ordinary page/tag search remains unchanged.

Quick Open behavior for property queries is:
- `property:` or `property:<partial-key>` lists matching property-key targets
  in a dedicated `PROPERTIES` section
- `property:<exact-key>/` or `property:<exact-key>/<partial-value>` lists
  matching property-value targets for that key in the same `PROPERTIES`
  section
- property-key and property-value matching uses the same canonical
  case-insensitive normalization defined for property target resolution

Ranking/order for the MVP is:
- `PAGES`
- `PROPERTIES`
- `TAGS`
- create-new row
- `BLOCKS`

Within the `PROPERTIES` section:
- key targets sort before value targets
- exact matches sort before prefix matches
- prefix matches sort before substring matches
- ties break alphabetically by canonical target title

Opening a property Quick Open result MUST dispatch the corresponding virtual
target (`property:<key>` or `property:<key>/<value>`) and MUST NOT create a
Markdown page file.

Quick Open integration MUST NOT:
- create Markdown files for virtual property targets
- blur property-target results with normal page results

---

## 7. Persistence And Architecture Constraints

- Property targets and property browse views are derived runtime state only.
- No dedicated Markdown page or sidecar file is created for property views.
- Headless indexing and resolution behavior MUST be implemented first.
- TUI rendering and Quick Open wiring come only after core behavior is covered
  by focused tests.

---

## 8. Acceptance Criteria

- MVB-S1: Users can resolve and open `property:<key>` as a virtual target.
- MVB-S2: Users can resolve and open `property:<key>/<value>` as a virtual
  target.
- MVB-S3: Key and value lookup is case-insensitive and deterministic.
- MVB-S4: Property views are read-only and open source pages via navigation.
- MVB-S5: Quick Open can surface property targets without creating page files.
- MVB-S6: Existing page-property persistence and editing semantics remain
  unchanged.
