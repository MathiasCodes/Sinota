# System Overview

## Summary
This project is a **personal knowledge base** with an outliner model, implemented as a **Terminal UI (TUI) only** application.
Core concepts are **block-based editing**, a **journal-first workflow**, and **links/backlinks** for navigation and discovery.

This document is the **high-level "Specify" entry point** for spec-kit. Detailed specifications are maintained in `/spec/*.md` and referenced below.

---

## Goals
- Provide a fast, keyboard-first TUI knowledge base with an editor that feels like a “normal editor”
- Block-based structure with seamless navigation across blocks
- Journal as a first-class feature (daily pages)
- Backlinks for pages and block references
- Strong focus on **editing performance** and responsiveness

## Non-Goals
- GUI application
- Collaboration / sync
- Plugin system
- Graph visualization
- Advanced query language (Datalog)
- Rich Markdown compatibility beyond the supported subset and full WYSIWYG semantics
- Block-level soft-delete/trash safety net for accidental subtree deletion recovery
  (recovery is defined via deterministic undo/redo + durability flows in core specs)

---

## Target Platform & Constraints
- Language: **Rust**
- TUI stack: **ratatui + crossterm**
- Must work reliably in typical terminals
- Performance budgets:
  - Keystroke → visible update target **< 16 ms**, hard limit **< 50 ms**
  - A feature spec may explicitly allow a one-time cold view build to exceed
    this budget; subsequent navigation and repainting remain within it.

## Performance Guardrails
- Optimization work in `src/core/**` MUST preserve existing behavior and spec semantics.
- `Document` storage remains centralized HashMap-based (`blocks`, `pages`) unless a later
  spec explicitly replaces it.
- Mutating commands remain self-contained transaction units with their own command identity
  in undo/redo.
- Rename operations must keep global syntax-aware page-link target rewrite behavior.
- Virtual page candidates stay lookup-only and must not create lifecycle side effects.

### Acceptance Targets
- No intentional UX or behavior changes from performance refactoring.
- Hot editing/navigation operations stay within the existing keystroke performance budget
  (target <16 ms, hard limit <50 ms).
- Validation requires command-level regression coverage plus measured before/after checks for
  changed hotspots.

---

## Core User Experience
### Editing & Navigation (Arrow-First)
- Arrow keys navigate within and across blocks (seamless block switching)
- Up/Down move across **visual lines** (soft-wrapped lines)
- Blocks can contain multiple lines via explicit hard breaks
- Minimal visible separation between “view” and “edit” (unified interaction)

### Block Semantics
- Each block is the atomic unit of content
- Enter splits blocks (outliner-style)
- Backspace at block start merges with the previous block
- Indent/outdent supports outliner structure

### Journal Workflow
- Daily pages use canonical key `YYYY_MM_DD` (link input accepts both `YYYY-MM-DD` and `YYYY_MM_DD`)
- Open today, open previous/next day quickly
- Journal pages behave like normal pages for linking/backlinks

### Linking & Backlinks
- Page links: `[[Page Name]]`
- Block references: `((block-id))`
- Backlinks list all blocks referencing a page or block
- Tasks Overview: virtual page aggregating open tasks (`TODO`/`DOING`) across
  all pages, grouped by due date by default or by source page on request;
  completed tasks can be shown in a separate group

---

## Functional Scope
### Must Have
- Block-based editor with split/merge and indentation
- Journal pages (create/open/navigate)
- Links/backlinks indexing (incremental)
- Virtual Tasks Overview page (read-only aggregation + source navigation)
- Minimal formatting (visual only, no layout impact)
- Persistence (Sinota's native Markdown format, `.md` files)

## Detailed Specifications (Source of Truth)
These files define the behavior and implementation constraints.

- **Editor interaction & navigation:** `spec/20-editor-interaction.md`
- **Text buffer & undo model:** `spec/30-text-buffer.md`
- **Rendering pipeline & visual-line mapping:** `spec/40-rendering-pipeline.md`
- **Command model & keymaps:** `spec/50-command-model.md`
- **Content formatting and markup:** `spec/60-content-formatting.md`
- **Link indexing, links & backlinks:** `spec/61-indexing-links-backlinks.md`
- **Journal model:** `spec/80-journal-model.md`
- **Application lifecycle & startup:** `spec/90-application-lifecycle.md`

---

## Architecture Direction (high level)
The system is split into a **headless editor core** and a **TUI frontend**:

- **Editor Core (headless)**
  - Document + blocks + ordering/tree operations
  - Rope-based per-block text buffers
  - Command execution producing deterministic state transitions
  - Undo/redo transaction stack
  - Link/backlink indexing service

- **Renderer / TUI**
  - Viewport virtualization (neighborhood rendering)
  - Soft-wrap + visual-line caches per block
  - Cursor placement based on byte↔visual mapping
  - ratatui-based layout and drawing

This separation is intentional to enable:
- command-level testing without terminal rendering
- predictable performance and incremental recomputation

---

## Acceptance Strategy
- Command-level tests replay sequences and assert:
  - correct block splitting/merging
  - cursor mapping across visual lines and blocks
  - undo/redo correctness for structural operations
  - incremental reindexing correctness
- Performance instrumentation tracks:
  - blocks reflowed per update
  - wrapping/mapping time per keystroke

---

## Open Questions
- Tag model (`#tag`)
- Search ranking and full-text indexing strategy

---

## Architecture Baseline

### Constraints & Targets
- Language: Rust
- TUI: ratatui + crossterm
- Editor feel:
  - Keystroke → visible update target < 16ms (hard limit < 50ms)
- Scalability: 10k+ blocks, large journals
- Deterministic core behavior for replayable tests

---

### High-Level Architecture
The application is split into:
1. **Headless Editor Core** (pure state + commands)
2. **TUI Frontend** (rendering, input, layout)

This separation enables:
- testability (command replay without terminal)
- stable performance (bounded recomputation)

---

### Modules

#### 1) `core::document`
Responsibilities:
- Owns the document model (blocks, ordering, parent/child)
- Page abstraction (including journal pages)
- Provides APIs for:
  - insert/remove/reorder blocks
  - indent/outdent blocks (tree operations)
  - find block by id

Primary specs:
- `spec/20-editor-interaction.md` (structural behaviors)
- `spec/80-journal-model.md` (journal as normal page)

Key data types:
- `BlockId`
- `BlockType` — enum: `Normal` or `Property`
- `Block { id, parent, children, text_buffer, revision, block_type }`
- `PageKey` / `PageName`
- `Document`

Notes:
- Block revision increments on any text change (used by render & index caches).
- Property blocks (frontmatter) are special blocks with `block_type = Property`
- Property blocks are always root-level only and must never own child blocks in valid document state
- Property block text contains the complete property line (e.g., `"tags:: project, work"`)
- Property blocks are always at the beginning of a page's `root_blocks`
- Property blocks have no children and are rendered with special styling
- Users can freely edit both property keys and values

---

#### 2) `core::text`
Responsibilities:
- Per-block text buffer abstraction
- Grapheme-aware cursor stepping utilities
- Split/merge primitives over buffers

Selected approach:
- Rope-based buffer per block

Primary spec:
- `spec/30-text-buffer.md`
#### 3) `core::commands`
Responsibilities:
- Define `Command` enum and execution pipeline
- Execute commands deterministically against `Document`
- Produce:
  - new state
  - `CommandResult` including invalidation hints
  - undo/redo transactions
- Forward editing commands include DeleteBackward (merge←) and DeleteForward (merge→) for block-boundary semantics
- Word-wise navigation/deletion commands (Ctrl+Left/Right, Ctrl+Backspace/Delete) rely on Unicode word boundaries; reuse grapheme + wrap mapping.

Primary specs:
- `spec/50-command-model.md`
- `spec/20-editor-interaction.md`

Key elements:
- `Command`
- `CommandExecutor`
- `Transaction` + undo/redo stacks
- `InvalidationSet`

Determinism requirements:
- No hidden time-based state changes during command execution
- Same initial state + command stream => identical result

---

#### 4) `core::cursor`
Responsibilities:
- Maintain cursor state:
  - (block_id, byte_offset)
  - preferred_visual_x
- Provide movement helpers that rely on:
  - text/grapheme stepping (core::text)
  - visual mapping (provided by renderer cache)

Primary specs:
- `spec/20-editor-interaction.md`
- `spec/40-rendering-pipeline.md`

Implementation note:
- Cursor movement within a block needs a visual mapping to respect soft-wrap visual lines.
- Therefore, vertical movement uses renderer-provided mapping services (see below).

---

#### 5) `core::index`
Responsibilities:
- Incremental parsing of outgoing links per block
- Reverse index for backlinks (page & block)
- Page registry (canonicalization + display name)
- Query API for backlinks and autocomplete hooks

Primary spec:
- `spec/61-indexing-links-backlinks.md`
- Link syntax source: `spec/60-content-formatting.md`

Key data:
- `BlockLinks { revision, pages, blocks }`
- `page_backlinks: HashMap<PageKey, Vec<BlockId>>`
- `block_backlinks: HashMap<BlockId, Vec<BlockId>>`

Update triggers:
- Any command that changes block text
- Split/Merge require special handling as defined in the spec
- A full `LinkIndex` rebuild registers all pages and rebuilds namespace-child
  relationships once after bulk page registration. Incremental page register,
  unregister, and remap operations update namespace-child relationships for
  that operation; they do not require a full index rebuild.

---

#### 6) `render::wrap`
Responsibilities:
- Compute visual-line wrapping for a block given wrap_width and revision
- Provide mappings:
  - byte_offset -> (visual_line, x)
  - (visual_line, x) -> byte_offset

Primary spec:
- `spec/40-rendering-pipeline.md`

Cache key:
- (block_id, wrap_width, revision)

Cache contents:
- Wrapped rows with byte spans and optional fast x->offset mapping

Performance:
- Reflow only affected blocks per keystroke
- Never scan entire document for wrapping on edit

---

#### 7) `render::viewport`
Responsibilities:
- Determine neighborhood blocks around focus
- Convert block list + wrap caches into renderable row stream
- Support stable focus

Primary spec:
- `spec/40-rendering-pipeline.md`

Tuning parameters:
- N_ABOVE, N_BELOW blocks (configurable)

---

#### 8) `ui::tui`
Responsibilities:
- Terminal event loop (crossterm)
- Key event normalization
- Keymap mapping (Arrow-First default)
- Call command executor
- Draw via ratatui
- May consume a small bounded batch of already queued terminal events before
  the next draw when rendering falls behind, provided event order and command
  semantics are preserved

Primary specs:
- `spec/50-command-model.md`
- `spec/40-rendering-pipeline.md`

Important constraint:
- ratatui redraws frames; expensive work MUST be cached (wrap/parse/index).

---

### Data Flow

#### Input → Command → State → Render
1. Read `KeyEvent`
2. Map via `Keymap` to `Command`
3. Execute `Command` in core:
   - mutates state via one transaction (if applicable)
   - updates index (if text changed)
   - returns invalidation hints
4. Render layer uses invalidations to recompute only necessary caches
5. ratatui draws the current viewport

---

### Caching & Invalidation Strategy

#### Block Revision
Each block maintains a monotonically increasing `revision`.
- Increment on any text mutation
- Used for:
  - wrap cache invalidation
  - markup parse cache invalidation
  - forward link cache invalidation

#### Invalidation Hints
Commands return `InvalidationSet`:
- `Invalidate::Block(block_id)` for text edits
- `Invalidate::Viewport` for structural changes (split/merge/reorder)
- `Invalidate::Layout` for resize / pane changes

Renderer must obey:
- Recompute wrap only for invalidated blocks or on width change
- Update viewport list only when needed
