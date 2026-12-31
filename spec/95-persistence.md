# Markdown Persistence

## Depends on
- `20-editor-interaction.md` (block structure)
- `60-content-formatting.md` (block references)
- `80-journal-model.md` (page naming)
- `85-git-integration.md` (workspace-open Git consistency boundary)
- `90-application-lifecycle.md` (startup ordering and crash recovery)

## Workspace-Local UI State

Sinota may persist workspace-local UI state in the workspace-internal `.sinota/`
directory.

This state is separate from:
- Markdown page persistence
- global config
- global workspace-switching state

Workspace-local UI state files may use TOML and do not change the
Markdown-only page persistence decision.

**Baseline file layout:**
- Workspace-local UI state is stored in `.sinota/ui_state.toml`.
- Features such as Quick Open recent targets and pinned pages share this file
  unless a later spec explicitly introduces another workspace-local UI-state
  file.

**Robustness rules:**
- Missing `.sinota/` directory or missing `.sinota/ui_state.toml` is a normal
  empty-state case and must not surface as an error.
- Opening the workspace creates `.sinota/`. If it is gone later, for example with a
  disconnected drive (`96-file-reload.md` §4.2), saving the UI state does not create it
  again and shows no message. The state stays in memory.
- If `.sinota/ui_state.toml` exists but cannot be parsed fully, Sinota must
  fall back to the last valid subset it can recover per top-level section when
  practical; otherwise it falls back to an empty default for the unreadable
  section.
- An unreadable or partially unreadable workspace-local UI-state section must
  not prevent workspace startup, workspace switching, or document loading.
- Recovery in this area is UI-state-only: it must not mutate Markdown page
  files or global workspace-switching state.
- After the user later performs a successful write for the affected feature,
  Sinota may rewrite the recovered UI-state file with the current valid data.

## 1. Goals & Non-Goals

### Goals
- Human-readable, editable storage format (Markdown)
- External editor compatibility (VS Code, Obsidian, etc.)
- On-demand block IDs (only when referenced)
- Block property syntax that reads as plain `key:: value` text
- Robust round-trip editing (Sinota ↔ external editor)
- Deterministic page alias lookup from `alias::` properties

> **Rationale:** Markdown-only persistence supports external editing and version-control ergonomics. Permanent IDs for all blocks are avoided to reduce file noise and churn, and to retain a better editing experience with external editors.

### Non-Goals
- Rich Markdown features beyond the supported subset (except inline image syntax)
- Conflict resolution for concurrent edits
- Version-control operation mechanics, which are defined by
  `85-git-integration.md`
- Tag indexing and search are outside this specification
- Block-level soft-delete/trash safety net for accidental delete recovery

### Performance/Non-Regression Constraints
- Save/reload path optimizations MUST preserve Markdown format compatibility and current
  round-trip semantics.
- Optimizations must not change lifecycle semantics:
  - Rename still rewrites page-link targets globally with syntax-aware rules
  - Virtual page candidates remain lookup-only
- Data model constraints remain unchanged:
  - `Document` stays HashMap-based
  - Command transaction semantics remain command-local (see the command layer contract)

---

## 2. Storage Format Overview

### 2.1 File Structure

Each page is stored as a single Markdown file:
- Filename: derived from page key (e.g., `project planning.md`)
- Location:
  - **Journal pages**: `<workspace>/journals/` (with optional year subdirectory based on configuration)
  - **Normal pages**: `<workspace>/pages/`
- Extension: `.md`

**Directory structure example:**
```
<workspace>/
├── journals/
│   ├── 2025/
│   │   ├── 2025_12_28.md
│   │   └── 2025_12_29.md
│   └── ...
├── .sinota/
│   └── ui_state.toml
└── pages/
    ├── Project Planning.md
    ├── Work%2FProjects%2FAlpha.md
    └── ...
```

**Configuration:**
Journal file layout and display naming are configurable via `AppConfig`:
```rust
pub struct PersistenceConfig {
    pub journal_directory: String,       // Default: "journals"
    pub journal_year_subdir: bool,        // Default: false
    pub journal_title_template: String,  // Default: "%Y-%m-%d"
    pub pages_directory: String,         // Default: "pages"
    pub assets_directory: String,         // Default: "assets"
    pub respect_gitignore: bool,          // Default: true
}
```

**Assets directory:**
- Used as target directory for images pasted from clipboard
- Created on-demand when first image is pasted
- Path is relative to the owning content root
- Local pages use the active workspace root; mounted pages use their mount
  root
- Images saved as PNG with unique timestamped filenames

**Journal file naming:**
- Filename is always `%Y_%m_%d.md`
- If `journal_year_subdir = true`: `journals/YYYY/YYYY_MM_DD.md`
- If `journal_year_subdir = false`: `journals/YYYY_MM_DD.md`

**Supported format in `journal_title_template`:**
- Uses chrono strftime format specifiers
- Example: `"%Y-%m-%d"` -> `2025-12-28`
- Example: `"%A, %Y-%m-%d"` -> `Sunday, 2025-12-28`
- Display only: does not affect journal key, lookup, or filename

**File location of a page:**
- A page is saved, reloaded, renamed, deleted and moved in the file it was loaded or
  imported from, also if configuration and file name rules would give another path.
  Examples: `README.md` in the workspace root, a journal in the folder layout which is
  not configured, `pages/100%.md`. Sinota does not move such files.
- The configured directories and the rules in §7.1 and §7.2 give the path of a new page.
- If the file is moved, or copied and then deleted, outside Sinota and the other file is
  at a place that is scanned and has the same page key, the page continues with that
  file and has the name loading it would give (§7.3). While the page's own file exists,
  the other one is a duplicate and is not loaded.
- Crash recovery keeps the location, the line-ending style and, for a mounted page, the
  mount, also if the file is not loaded at the next start because it is gone or excluded
  by `.gitignore` since.

**File discovery:**
- All `.md` files in `journals/` directory are scanned recursively on startup; only
  files named after a date (`YYYY_MM_DD.md`) are loaded
- All `.md` files in `pages/` directory are scanned (non-recursive) on startup
- Files in the workspace root are also scanned (non-recursive) for backward
  compatibility
- The same places and rules apply while Sinota runs: a file which would not be loaded on
  startup is not loaded when it appears either, and a page whose file is moved to such a
  place is removed (`96-file-reload.md` §4.2)
- Files and directories matching the workspace-root `.gitignore` are excluded
  when `respect_gitignore` is enabled (see §2.1.1)
- A subfolder which the user has no permission to read or to enter is left out, and
  everything else is loaded. The same applies to a single entry of a folder which cannot be
  examined, for example the mount point of another user. When the workspace is opened, one
  warning names all such folders which would be scanned, and says that their pages are not
  loaded until the permissions are corrected and the workspace is opened again. Folders of
  the operating system, in which no pages lie, are left out without a warning:
  `lost+found`, `System Volume Information` and `$RECYCLE.BIN`, with everything below them.
  This does not apply to the journals, pages or workspace directory itself or to the root
  of a mount: if one of these cannot be read or entered, opening fails with an error. Nor
  does it apply to other errors than a missing permission.
- Workspace-local Markdown directory mounts extend this discovery model with
  additional read-write content roots (see
  `spec/147-mountable-markdown-directories.md`).
- `.json` files are not loaded as pages; they are skipped with a warning and
  are not automatically migrated.

### 2.1.1 Gitignore-Aware File Discovery

Controlled by `[persistence] respect_gitignore` (default: `true`).

**Behaviour when enabled:**
- On startup Sinota reads `.gitignore` from the workspace root (if present)
  and builds a pattern matcher from it.
- During the initial file scan, any file or directory whose absolute path
  matches a gitignore pattern is silently skipped.
- The live file watcher applies the same filter: events for ignored paths are
  dropped before they reach the reload pipeline.
- When `.gitignore` is created, changed or removed while Sinota runs, for example by a
  Git pull, the new rules apply at once: files which are no longer excluded are loaded,
  and files excluded since are not loaded when they appear. A page which is already
  loaded stays loaded until the next start, with its unsaved text, and keeps following
  its file.

**Scope:**
- Only the workspace-root `.gitignore` is consulted, and for the files of a mount only the
  one in the root of that mount (`147-mountable-markdown-directories.md` §4).
- Parent-directory gitignore files and the global Git gitignore are not read.
- This keeps the filter predictable and workspace-local.

**Edge cases:**
- If `.gitignore` is absent the filter is a no-op; behaviour is identical to
  `respect_gitignore = false`.
- If `.gitignore` exists but cannot be parsed, a `GITIGNORE_PARSE_WARN` log
  event (`Warn`) is emitted for each problematic line; valid lines continue to
  apply.
- If the filter cannot be built at all (e.g. I/O error reading the file), a
  `GITIGNORE_BUILD_FAILED` log event (`Warn`) is emitted and the filter falls
  back to a no-op.
- Setting `respect_gitignore = false` disables filtering.

**Implementation note:**
The filter uses the `ignore` crate's `gitignore::Gitignore` type, which handles
all standard gitignore semantics including glob patterns, directory-only
patterns (`dir/`), and negations (`!path`). The file watcher keeps the former
rules next to the new ones, so that it still reports the files of loaded pages; the
decision to load a file is made by the rules valid at that time.

### 2.1.2 Runtime Import of Externally Created Files

When an external tool (e.g. an AI agent) creates a new `.md` file in the
workspace while Sinota is running, the file watcher emits a `Create` event
(converted to `Modified` internally). Sinota handles this without requiring a
restart:

- The event carries the file's absolute path so the import path can bypass the
  lossy page-key → filename mapping.
- If the page is not yet in the in-memory document (`PageNotFound`), Sinota
  calls `import_new_page`, which loads the file via the normal
  `PageFile::load_from_file` + `to_page_and_blocks` pipeline and inserts the
  page and its blocks into the document.
- After a successful import, the link index is rebuilt for the new page and
  render caches are invalidated exactly as for a normal external-file reload.
- Gitignore-filtered files are dropped before reaching this path (§2.1.1).
- Empty (default) pages are silently skipped.
- Mounted Markdown directories use the same runtime import model, but the file
  event is resolved against the owning mount root before import and must pass
  global page/alias uniqueness validation before the new page becomes visible.
- Asset files inside a mount are not imported as pages. They remain ordinary
  files under the mount's asset directory and are resolved through image
  references, not through page discovery.

### 2.2 Block Representation

Blocks are represented as Markdown bullet points with indentation for hierarchy:

```markdown
- Root block text
  - Child block text
    - Grandchild block text
  - Another child block
- Second root block
```

### 2.3 Indentation Rules

**Storage (on disk):**
- Always **4 spaces** per indentation level
- 4 spaces is the canonical format

**Parsing (loading):**
- Tolerant: accepts tabs, 2 spaces, or 4 spaces
- Detects indentation width automatically per file
- Mixed indentation within a file is normalized to 4 spaces on save

**Rendering (TUI):**
- Uses `VisualConfig.indent_width` (currently 2 spaces)
- Independent of storage format

---

## 3. Block Properties

### 3.1 Syntax

Block properties are stored as indented key-value pairs below the block text:

```markdown
- Block text here
  id:: 7932eb1d-027d-4df5-a4eb-54b2e98bbf31
  collapsed:: true
```

A **property line** is a continuation line outside an open fenced snippet
whose trimmed content is a key, `::`, and then either a space followed by the
value or the end of the line. The key is one or more characters that are
neither whitespace nor `:`. A line such as `std::vec::Vec is an array` is not
a property line, because `::` is not followed by a space.

### 3.2 Property Rules

- **Metadata properties** are parsed into block metadata and are **not** part
  of the visible block text:
  - `id::` when its value is a valid UUID
  - `collapsed::` with any value
- Metadata keys are matched exactly in lowercase. An `id::` line with an
  invalid value stays block text.
- **Native Markdown v1 decision (2026-10-31):** `id::` (valid UUID) and
  `collapsed::` are permanently reserved for block metadata outside open
  fenced snippets. They are not ordinary user-defined text properties;
  other property keys remain ordinary editable block text. Uppercase or
  mixed-case spellings do not match these reserved metadata keys.
  This records the existing parse semantics; it does not change invalid-ID
  handling or the last-metadata-line-wins rule below.
- If a block contains several metadata lines with the same key, the last one
  is metadata and the earlier ones stay block text. Because Sinota writes
  metadata after the text which the reader assigns to the block (§9.3), the
  metadata it wrote wins over a metadata-shaped line in that text.
- A metadata-shaped line that is typed or pasted into block text is saved as
  text and becomes metadata on the next load. For example, `collapsed:: false`
  then disappears, and `id:: <uuid>` gives the block that permanent ID. This
  is accepted behaviour.
- Every other property line, including unknown keys, remains a line of the
  block text: it is displayed, editable in Edit mode, and saved verbatim at its
  position.
- Multiple properties allowed per block
- The order of metadata properties is not significant
- `collapsed::` is treated as a boolean; only `true` marks a block as collapsed

> **Rationale:** Keeping non-metadata properties as text makes them editable
> without a property UI and preserves them losslessly, as raw properties are
> shown while a block is edited. Hidden metadata with a
> dedicated property dialog was rejected (more UI for no current need).

### 3.3 Supported Properties

- `id::` — Permanent block ID (UUID format; metadata)
- `collapsed::` — Collapse state (true/false; metadata)
- `template::` — Template container (block text; `spec/179-block-templates.md`)
- `due::` and `priority::` — Ordinary non-metadata block text, interpreted
  only for tasks under `spec/180-task-cockpit.md`; no file-format migration
- `time::` — Ordinary non-metadata block text, optionally interpreted as
  intervals on tasks and completed intervals on other content blocks under
  `spec/184-task-time-tracking.md`; repeated lines remain distinct text lines
- `list::` — Ordinary non-metadata block text; the value `numbered` displays
  the block's children, or in frontmatter the page's root blocks, with numbers
  (`spec/194-numbered-lists.md`); no file-format migration

### 3.4 Unknown Properties

Unknown properties are ordinary block text (§3.2). They are preserved during
round-trip, displayed without special rendering, and otherwise ignored by
Sinota.

---

## 4. Block Identity Model

### 4.1 Temporary vs. Permanent IDs

**Temporary ID:**
- Assigned to every block when loaded from file or created in memory
- Exists only in memory (not persisted)
- Used for undo/redo, cursor tracking, invalidation hints
- Generated as UUID v4

> **Rationale:** UUID v4 was chosen for block IDs. Sequential IDs were rejected (cross-session coordination and collision risk). Custom random formats were rejected (no ecosystem tooling support).

**Permanent ID:**
- Assigned when block is referenced elsewhere (`((block-id))`)
- Persisted as `id::` property in Markdown file
- Remains stable across sessions
- Once assigned, never removed (even if references are deleted)

### 4.2 ID Assignment Triggers

A block receives a permanent ID when:
1. User copies block reference via "Copy block reference" command (promotes temp ID to permanent)
2. User selects block via autocomplete when typing `((` (future feature)
3. Block is loaded from file with existing `id::` property
4. Block is referenced in another block and loaded from external edit (repair scenario)

### 4.3 ID Promotion

When a block with temporary ID needs a permanent ID:
- The temporary ID is **promoted** to permanent (same UUID)
- The `id::` property is added to the block
- File is marked dirty for save
- Undo history remains valid (ID unchanged)

---

## 5. Page Properties (Frontmatter)

### 5.1 Overview

Page properties (also called "frontmatter") are metadata associated with a page, stored at the beginning of the Markdown file before the first block. This feature allows users to add tags, aliases, and custom metadata to pages.

**Key characteristics:**
- Properties are stored as **free-form lines** before the first block
- Not enclosed in `---` delimiters (not YAML frontmatter)
- Only supported for normal pages (not journal pages)
- Journal pages preserve properties during round-trip but don't render them
- **Properties are special blocks** (have BlockId, stored in page's root_blocks)
- Property blocks have `block_type = BlockType::Property`
- **Property block text contains the complete property line** (free-form)
- Property blocks are always at the beginning of `root_blocks`
- Rendered with special styling before content blocks in the UI
- Users can freely edit both property keys and values

### 5.2 File Format

**Example file with properties:**
```markdown
tags:: project, work
alias:: Project Alpha, Alpha
status:: active

- First block of content
  - Child block
- Second block
```

**Rules:**
- **Native Markdown v1 decision (2026-11-01):** A native page
  starts with a content block, or with zero or more valid `key:: value` /
  `key::` frontmatter property lines and optional blank separators,
  followed by a content block. Unbulleted headings, comments or prose
  before the first content block are foreign Markdown, not additional
  native page-header syntax.
- **Tolerant parsing of existing/foreign files:** Everything before the
  first line starting with `- ` (bullet + space) is currently treated
  as frontmatter, except the normal-page heading heuristic below.
  Each line becomes a property block **as-is** (no validation).
  This recovery behaviour must not silently expand the native v1 contract.
- Empty lines are preserved as empty property blocks
- Frontmatter lines are **not** normalized, reordered, merged, or trimmed
- Trailing empty property lines are removed on save (see §5.4)
- Exception: obvious leading Markdown heading lines (`# `, `## `, `### `, `#### `) on normal pages are treated as content roots instead of frontmatter (see §5.9, §5.10)

### 5.3 Property Syntax

**Format (best-effort, for business logic only):** `key:: value`

**Parsing rules:**
- Key: Any non-whitespace characters before `::`
- Value: Everything after `:: ` (two colons + space)
- Parsing is **best-effort** and **non-destructive**:
  - If parsing fails, the line is ignored by business logic but preserved in storage
  - Parsing does **not** mutate `block.text`

**Multiple values (tags and aliases):**
- `tags::` and `alias::` may use comma-separated values
- Only commas `,` are treated as separators
- Whitespace around commas may be trimmed by consumers
- `/`, `\`, and spaces within values are preserved (part of tag/alias name)

**Multiple property lines:**
- Each line is a separate property block
- Business logic may combine duplicates for display, but storage is unchanged

### 5.4 Normalization on Save

Frontmatter is **not normalized** on save. The only exception is trailing empty property lines:

- **Trailing empty property lines are removed** (strip from the end of the property area)
- Internal empty lines are preserved
- No merging, sorting, trimming, or reformatting is performed
- If legacy invalid property blocks have child subtrees, save must repair them losslessly by moving those child subtrees to the root content area immediately after the property area before writing

> **Rationale:** Automatic normalization/merge/sort on save was rejected — it causes implicit data mutation that surprises users and conflicts with external editor compatibility. The only cleanup allowed is trimming trailing empty property lines.

### 5.5 Data Model

**Block type extension:**
```rust
pub enum BlockType {
    /// Normal content block
    Normal,

    /// Property block (frontmatter metadata)
    /// The block's text contains the complete property line (e.g., "tags:: project, work")
    /// The key and value are parsed from the text when needed (business logic only)
    Property,
}

pub struct Block {
    pub id: BlockId,
    pub text: String,           // For Property blocks: contains "key:: value"
    pub block_type: BlockType,  // NEW
    // ... other fields
}
```

**Property key/value parsing:**
- Property blocks store the complete line in `block.text` (e.g., `"tags:: project, work"`)
- Key and value are extracted by parsing the `key:: value` pattern when needed
- This allows users to freely edit both keys and values

> **Rationale:** Splitting the key into a separate struct field was rejected (prevents free key editing and adds offset complexity). Special property-key editing commands were rejected (higher complexity).
- Parsing function: `parse_property_line(text: &str) -> Option<(String, String)>`
- Parsing is best-effort and does not mutate the stored text

**Page struct:**
```rust
pub struct Page {
    pub key: PageKey,
    pub display_name: String,
    pub root_blocks: Vec<BlockId>,  // Contains both property blocks and content blocks
    // ... other fields
}
```

**Property block ordering:**
- Property blocks are always stored at the beginning of `root_blocks`
- Property blocks have no children (depth = 0)
- Content blocks follow property blocks
- Order within property blocks is user-defined and preserved

### 5.6 Empty Pages

**In-memory pages:**
- New pages always have at least one empty content block (existing behavior)
- Property blocks can exist without content blocks

**On-disk pages:**
- When saving, if page has no content blocks (only property blocks), write `- ` (empty block) after properties
- This ensures files always have at least one content block line

**Loading edge case:**
- If file has no lines starting with `- `, everything is treated as frontmatter
- Parser creates property blocks from frontmatter lines
- Parser creates one empty content block automatically
- This handles malformed files gracefully
- A file without any content is loaded as a page without blocks. It neither affects the
  other loaded and recovered pages nor is it written because it was loaded. The journal of
  today can get its empty block at the start, because it is opened then

### 5.7 Journal Pages

**Behavior:**
- Property blocks are parsed and created when loading journal pages
- Property blocks are **not rendered** in journal stream or single-page view
- Property blocks are **written back** when saving (round-trip preservation)
- This ensures no data loss when editing journal pages externally

**Implementation:**
- Property blocks exist in the document model (have BlockId)
- Renderer skips property blocks for journal pages
- Navigation commands skip property blocks for journal pages
- Cursor cannot be placed on property blocks in journal pages

**Rationale:**
- Journal pages are typically date-based and don't need metadata UI
- External editors may add properties to journal pages
- Sinota itself writes one: `ToggleNumberedList` on a root block of a journal day
  adds `list:: numbered`, which numbers the day's root blocks
  (`194-numbered-lists.md` §2, §5)
- Preserving properties maintains compatibility

### 5.8 Serialization (Saving)

**Property block → Markdown:**
1. Iterate through `root_blocks` in order
2. For each block with `block_type = BlockType::Property`:
   - Write `block.text` **as-is** as a single line
3. After all property blocks, write content blocks as usual

**Invalid property-child repair:**
- Before writing, detect any property blocks with children
- Remove each illegal child subtree from the property block
- Reinsert those child subtrees as normal root content blocks immediately after the last property block, preserving subtree order
- The reinserted blocks belong to the page like every other root block: a later change of them marks the page for saving
- Leave the property line itself unchanged
- Emit a warning so the user knows legacy invalid frontmatter children were repaired during save

**Trailing empty property lines:**
- Remove trailing empty property blocks before writing
- Preserve internal empty property blocks

### 5.9 Deserialization (Loading)

**Markdown → Property blocks:**
1. Read lines from file until first line starting with `- ` (bullet + space)
2. For each frontmatter line:
   - If the line is an obvious Markdown heading (`# `, `## `, `### `, `#### `) on a normal page, stop frontmatter collection and parse that line as the first content root block
   - Otherwise create a new block with `block_type = BlockType::Property`
   - Set `block.text` to the line **as-is** (including empty lines)
   - Add block to `root_blocks` at the beginning
3. After frontmatter, parse content blocks as usual

**Property block ordering after load:**
- Property blocks are added in the order they appear in the file
- Ordering is preserved on save

### 5.10 Tolerant Parsing

**Invalid or foreign frontmatter:**
- Lines not matching `key:: value` / `key::` are outside native v1
  frontmatter unless empty separator lines (see §5.2).
- The tolerant parser currently preserves other unbulleted lines as
  property blocks; this is backward-compatible *import behaviour*,
  not a native format guarantee.
- Do not rewrite a source file merely because it was opened.
  A later save may normalise or drop such foreign constructs; saves are
  not guarded against this. Consumers ignore invalid property lines as needed.

**Malformed files:**
- Files without any `- ` lines: All content treated as frontmatter
- Files with headings before first block on normal pages: the first obvious heading line starts content parsing instead of being preserved as a property block
- Mixed indentation in frontmatter: Indentation is preserved as part of the line (properties are not hierarchical)

**Error handling:**
- Parsing errors in frontmatter do not prevent file loading
- Invalid property lines are logged as warnings
- Page loads successfully with partial property blocks

### 5.11 Page Alias Lookup

Page aliases are derived from property blocks with key `alias` (case-insensitive) on **normal pages**.

**Source rules:**
- Alias values come from `alias::` lines in frontmatter
- Multiple aliases in one line are split by comma `,`
- Multiple `alias::` lines are combined (order preserved by line order, then value order)
- Journal pages are excluded from alias lookup

**Normalization rules (lookup-only, non-destructive):**
- Stored property text is never rewritten for lookup purposes
- For matching, alias values are canonicalized exactly like page names (`PageKey::from_name`)
- For split alias values, trim whitespace around each comma-separated entry
- Empty alias entries are ignored

**Matching and ranking (query resolution):**
Given input query `q` (canonicalized):
1. Exact page-name match == exact alias match (same priority)
2. Prefix page-name match == prefix alias match (same priority)
3. Substring page-name match == substring alias match (same priority)

If no match is found, fallback behavior remains unchanged (create/open page from raw query).

**Tie-break and conflicts:**
- If multiple pages match in the same priority tier, choose deterministically by alphabetical display name
- If ambiguity is caused by duplicate aliases (or alias/name collisions), navigation still proceeds to the chosen page
- A warning is shown in the status bar; no automatic prevention, mutation, or deduplication is performed

**Scope of alias lookup:**
- Applies to page opening/query flows (e.g. QuickOpen, OpenPageByName)
- Applies to page link navigation, including `[[Alias]]` and Markdown links targeting `[[Alias]]`
- Does not apply to block references or HTTP links

---

## 6. Hard Line Breaks

Blocks can contain multiple lines (hard line breaks `\n`).

**Representation in Markdown:**

```markdown
- First line of block
  Second line of same block
  Third line of same block
  - Child block starts here
```

**Parsing rules:**
- Lines NOT starting with `-` + space are continuation lines (appended to previous block)
- Continuation-line indentation is not used to construct block hierarchy;
  ordinary continuation-line whitespace is normalized tolerantly.
- For fenced-code content in a block, the parser removes only the recognized
  structural continuation prefix (the block indentation plus two spaces).
  Every remaining leading space or tab is code content, including odd counts;
  it must survive load, save, and reload unchanged. This does not change
  normalization of continuation lines outside fenced code.
- Continuation lines are appended to block text with `\n` separator
- Empty lines (blank lines) are preserved as `\n` in block text
- Outside an open fenced snippet, metadata property lines are block metadata
  and all other property lines are block text (§3.2, §8.1); inside it they are
  code content.

**Block detection takes precedence:**
- Outside an open fenced snippet, lines starting with `-` (followed by space)
  are treated as new blocks; within the snippet they remain code content.
- This ensures tolerant parsing: any indentation error is handled gracefully
- To include literal `-` in block text, use Markdown escaping: `\-`

**Serialization rules:**
- Continuation lines are written with **2 spaces** indentation
- This provides visual distinction from child blocks (which use 4 spaces)
- Empty lines within block text are written as blank continuation lines (2 spaces only)
- An open fenced snippet is closed in the written file (§9.4)

### 6.1 Quote Blocks And Attribution Persistence

Quote blocks and attribution lines are persisted as ordinary blocks using text
conventions only.

**Quote block on disk:**

```markdown
- > Wir leiden öfter in der Vorstellung als in der Wirklichkeit.
```

**Quote with attribution on disk:**

```markdown
- > Wir leiden öfter in der Vorstellung als in der Wirklichkeit.
    - -- [[Seneca]]
```

Rules:
- No dedicated persistence-only block type is introduced for quotes.
- A block is recognized as a quote block when its first logical line starts with `> `.
- A direct child block whose text starts with `-- ` may be rendered as the quote attribution by higher layers.
- Multi-line quote content is stored using the normal block continuation-line rules from §6.
- Blank logical lines inside a quote block are preserved as ordinary hard line breaks in the block text.
- Round-trip behavior is non-destructive: quote markers, attribution markers, page links, and blank lines are written back exactly according to the normal block serializer.

**Multi-line quote example on disk:**

```markdown
- > Erste Zeile des Zitats
  
  Zweite Zeile nach einer Leerzeile
    - -- [[Seneca]]
```

---

## 7. Page Naming

### 7.1 Filename ↔ Display Name ↔ Page Key

**Allowed Characters in Display Name:**
- Alphanumeric characters (any language/script)
- Spaces
- Hyphens `-`
- Forward slash `/` (represents hierarchy/namespace)

**Forbidden Characters in Display Name:**
- `\` `:` `*` `?` `"` `<` `>` `|`
- These characters are not allowed in display names and should be rejected during page creation/rename

**Platform-Reserved Display Names:**
- On every platform, a display name is rejected when its part before the
  first `.`, with trailing spaces removed, equals a Windows-reserved device
  name, compared case-insensitively: `CON`, `PRN`, `AUX`, `NUL`,
  `COM1`–`COM9`, `LPT1`–`LPT9`.
- Examples rejected: `CON`, `con`, `Nul.txt`, `LPT1 `, `aux.notes`.
- Examples allowed: `Console`, `COM10`, `Work/CON` (stored as
  `Work%2FCON.md`), `Dr.`, `Foo ` (Sinota always appends `.md`, so trailing
  dots or spaces in a display name never end a filename).

**Validation Points:**
- Forbidden characters and platform-reserved names are checked whenever a
  normal page that does not exist yet would be created (search create,
  following a link, opening a page by name) and when a page is renamed.
- A rejected name creates or renames nothing, writes nothing, and shows a
  message that names the reason.
- Existing pages loaded from disk keep their names and remain openable, even
  when their names would be rejected for new pages. Journal pages are not
  affected.

**Display Name to Filename:**
- Apply reversible percent-style filename escaping before adding `.md`:
  - `%` → `%25`
  - `/` → `%2F`
- All other allowed display-name characters are preserved, including literal
  underscores, spaces, case, and Unicode.
- Add `.md` extension.
- Examples:
  - `"Project Planning"` → `Project Planning.md`
  - `"Work/Projects/Alpha"` → `Work%2FProjects%2FAlpha.md`
  - `"A___B"` → `A___B.md`
  - `"A%2FB"` → `A%252FB.md`
  - `"2025-12-28"` → `2025-12-28.md`

**Filename to Display Name:**
- Remove `.md` extension.
- Decode valid percent-style filename escapes:
  - `%2F` and `%2f` → `/`
  - `%25` → `%`
- Literal underscores are preserved and are never decoded as slashes.
- Invalid or incomplete percent escape sequences are not valid Sinota page
  filenames.
- Examples:
  - `Project Planning.md` → `"Project Planning"`
  - `Work%2FProjects%2FAlpha.md` → `"Work/Projects/Alpha"`
  - `A___B.md` → `"A___B"`
  - `A%252FB.md` → `"A%2FB"`
  - `2025-12-28.md` → `"2025-12-28"`

**Display Name to Page Key:**
- Apply PageKey canonicalization (trim, collapse whitespace, lowercase)
- Examples:
  - `"Project Planning"` → key: `"project planning"`
  - `"Work/Projects/Alpha"` → key: `"work/projects/alpha"`
  - `"2025-12-28"` → key: `"2025-12-28"`

**Important:** Page Key cannot be converted back to Display Name (lossy transformation due to lowercase). Always derive Display Name from filename.

**Design Rationale:**

Pages store two separate fields:

- `key: PageKey` - Canonical lowercase key for case-insensitive lookups
- `display_name: String` - Original case-preserved name for display and filenames

This enables:

- Case-insensitive page references: `[[Test Page]]` and `[[test page]]` refer to the same page
- Case-preserved display: The page title shows as "Test Page" in the UI
- Filename preservation: The file is saved as `Test Page.md` (not `test page.md`)

When loading from disk:

- For normal pages, Display Name is derived from filename (case preserved)
- For normal pages, Page Key is derived from the filename-derived Display Name (lowercased for lookups)
- For journal pages, the date is parsed from the filename and used as the Page Key
- For journal pages, Display Name is derived from `journal_title_template` using that date

A journal page created in Sinota gets the same Display Name as a loaded one, whichever
command creates it. Opening an existing page does not change its Display Name.

### 7.2 Journal Pages

Journal pages follow the same rules:
- Display name: derived from `journal_title_template` (strftime), display only
- Filename: always `%Y_%m_%d.md`
- Page key: `YYYY_MM_DD`

**Journal file path construction:**
When creating a journal page for a specific date (a loaded one keeps its file, §2.1):
1. Get `journal_directory`, `journal_year_subdir`, and `journal_title_template` from configuration
2. Build filename: `YYYY_MM_DD.md`
3. If `journal_year_subdir = true`: `<workspace>/{journal_directory}/YYYY/YYYY_MM_DD.md`
4. If `journal_year_subdir = false`: `<workspace>/{journal_directory}/YYYY_MM_DD.md`
5. Create parent directories if they do not exist

**Journal file discovery:**
When loading the workspace:
1. Scan `<workspace>/{journal_directory}/` recursively for all `.md` files
2. For each file, extract the date from the filename (must match `%Y_%m_%d.md`)
3. Load the file as a journal page with that date as the page key
4. Files that do not match the date pattern are skipped with a warning
5. No migration is performed for legacy journal filenames

### 7.3 Page Rename and Delete Operations

#### Rename (normal pages only)
- Rename is allowed only for normal pages.
- Journal pages cannot be renamed.
- The new display name must satisfy the same character constraints as page creation (see §7.1).
- The canonical target key (`PageKey::from_name(new_name)`) must not already exist.
- Rename updates:
  - In-memory page key and display name.
  - File name of the page. The file stays in its folder.
  - All page-link targets that resolve to the old page key across the entire document.
- A rename is refused if another file exists at the new path. Changing only the case of the
  name is possible: where the file system ignores case, the new path names the page's own
  file.
- The renamed page counts as changed.
- Rename keeps the agreed base of the page (`96-file-reload.md` §4.3). If the file
  was changed outside Sinota and that version is not loaded yet, the file gets the
  new name and the change is a conflict: Sinota keeps both versions via a conflict
  copy.
- A running autosave MUST be finished before the file is renamed, so that Sinota's
  own write neither recreates the old file nor counts as an external change.

#### Link rewrite scope for rename
- Rewrite applies to recognized page-link targets only:
  - `[[Page Name]]`
  - Markdown page links with wiki target: `[Label]([[Page Name]])`
- Rewrite is key-based:
  - A link is rewritten when its parsed target canonicalizes to the renamed page's old key.
- Rewrite includes links in:
  - Content blocks
  - Property blocks (frontmatter lines stored as property blocks)
- Every page with a rewritten link counts as changed and MUST be saved like an
  edited page, also if it was not open or edited before. Pages without such a link
  MUST NOT be marked as changed.
- Rewrite does not change labels (e.g. `[Label](...)` keeps `Label`).
- Rewrite does not perform raw substring replacement.

> **Rationale:** Raw substring replacement was rejected (unsafe, produces noisy edits in unrelated text). Auto-alias backfill on rename was rejected (implicit metadata side effects without user intent).
- No automatic alias backfill is performed for old page name.

#### Delete (normal + journal pages)
- Delete is allowed for both normal and journal pages.
- Deleting a page removes:
  - The page file from disk (via configured strategy)
  - In-memory page entry and its blocks
- Links to deleted pages are preserved as valid page-link text.
- Sinota allows links to pages without existing files; such pages are treated as virtual pages until explicitly persisted.

#### Move to Another Workspace (normal pages only)
- Move-to-workspace is allowed only for normal pages.
- The command writes the page as a normal Markdown page into the target
  workspace's configured `pages/` directory.
- The target workspace path may be entered as:
  - an absolute path
  - a path relative to the parent directory of the current workspace
- The destination file path is constructed with the page's existing display
  name and normal-page filename rules.
- The move preserves:
  - page display name
  - canonical page key
  - all current block content and metadata
- The command supports two post-write modes in the current workspace:
  - remove mode: the page is removed from the current workspace document after
    the destination write succeeds
  - placeholder mode: the page remains in the current workspace with the same
    display name and canonical key, but its local content is replaced by
    exactly one normal root block containing a placeholder message
- In placeholder mode, Sinota MUST write the placeholder page back to the
  source workspace file path immediately as part of the same command.
- The move MUST fail without partial removal if:
  - the target workspace resolves to the current workspace
  - the destination page file already exists
  - a selected linked page's destination page file already exists
  - a selected linked page conflicts with another selected page's destination
    path
  - the target workspace does not exist and the user has not explicitly
    confirmed target workspace creation in the move dialog
  - writing the destination page fails
  - the source file of a moved page was changed outside Sinota
    (`96-file-reload.md` §4.3)
- The command does not rewrite links in either workspace.
- **Known limit (Alpha):** the command does not check the target workspace's
  format marker (`97-workspace-management.md` §2.6). This is documented in the
  README and not fixed before the Alpha.

#### Delete strategy
- Delete behavior is configurable (see `spec/15-configuration.md`):
  - `system_trash_auto` (default): move the file to the OS/system trash. If
    the trash is unavailable, disabled or fails, the delete fails; Sinota
    never falls back to permanent deletion.
  - `hard_delete`: directly remove file from disk. Permanent deletion happens
    only with this explicitly configured strategy.
- If deletion fails, the file, the in-memory page, its blocks and the undo
  history stay unchanged, and Sinota shows an error instead of a success
  message. For a failed trash move the error names the cause and mentions
  `strategy = "hard_delete"` as the option for systems without a trash.

### 7.4 Virtual System Pages (Non-Persistent)

Sinota may expose built-in virtual pages that do not map to markdown files.

Tasks Overview virtual page:
- Configured via `[tasks]` (see `spec/15-configuration.md`).
- Represents an aggregated view over existing source blocks.
- Must not create, rename, or delete any `.md` file when opened.
- Must not be written during save operations.
- `OpenPageByName` may resolve the configured tasks page title to this virtual
  page target.

History behavior:
- Navigating from Tasks Overview to a source page pushes navigation history
  entries as normal.
- Returning via back-navigation restores Tasks Overview view state
  (selection/scroll where possible).
- Tasks Overview restore MUST remember both:
  - the previously selected source block when it still exists in the overview
  - the previously selected selectable task position in the aggregated list
- If the previously selected task disappeared while the user was on the source
  page (for example after changing it to `DONE`), returning via history MUST
  select the task row now occupying that same selectable task position.
- If the remembered task position is beyond the new end of the list, restore to
  the last remaining task row; if no task rows remain, restore with no
  selection.

---

## 8. Parsing Rules

### 8.1 Block Detection and Continuation Lines

**Block detection:**
- A line is a block if it starts with `-` followed by a space (after leading whitespace)
- All other non-empty lines are continuation lines (appended to previous block)

**Not a block:**
- Lines without leading `-`
- Lines with `-` not followed by space (e.g., `--separator--`)

**Continuation line handling:**
- Any line NOT starting with `-` + space is appended to the previous block
- Continuation-line indentation does not determine block hierarchy;
  ordinary continuation-line whitespace is normalized tolerantly.
- Within fenced-code content, indentation beyond the recognized structural
  continuation prefix is part of the block text, not hierarchy indentation.
  Its preservation must not depend on an even number of spaces. The parser
  remains tolerant of malformed lines, but must not interpret content
  indentation as a reason to discard it when that prefix is present.
- Continuation lines are joined to block text with `\n` separator
- Empty lines (blank lines) are preserved as `\n` in block text
- The fenced-code leading-whitespace rule above takes precedence over
  ordinary continuation-line normalization. Trailing-whitespace behavior is
  unchanged by this rule.

**Exception: Metadata Properties**
- Outside an open fenced snippet, metadata property lines (§3.2: `id::` with a
  valid UUID, `collapsed::`) are stored as metadata, not block text; inside
  the snippet they remain code content.
- All other lines, including other property lines (§3.1), are continuation
  lines of the block text.
- Page properties (frontmatter) are handled separately before block parsing

**Block detection takes precedence:**
- Outside an open fenced snippet, `-` + space creates a new block even when
  indentation suggests a continuation line; within the snippet it is content.
- This ensures external edits with indentation errors are handled gracefully
- To include literal `-` in block text, use Markdown escaping: `\-`

### 8.2 Indentation Detection

Parser detects indentation width automatically:
- Scan first 10 indented blocks (lines where leading whitespace precedes `- `);
  exclude code content inside fenced snippets from this scan so a literal
  `- ` line cannot change the indentation unit of actual blocks.
- If any indented lines use tabs, return Tab style
- Otherwise compute the GCD of all observed leading-space widths; that GCD is the indent unit
- Supported units: any positive integer (2, 3, 4, 5, … spaces)
- If no indented lines are found, default to 4 spaces

### 8.3 Hierarchy Construction

- Track indentation level per line
- Increase in indentation → child block
- Decrease in indentation → return to ancestor level
- Same indentation → sibling block

### 8.4 Error Handling (Tolerant Parsing)

**Indentation that does not align to a multiple of the detected unit:**
- Round to nearest valid level using `(spaces + unit/2) / unit`
- Normalize to 4 spaces on save
- Log warning but continue parsing

**Orphaned continuation lines:**
- If continuation line appears before any block, create implicit root block with that text

**Missing bullet:**
- Non-empty lines without `-` are always treated as continuation of previous block
- Indentation is irrelevant (maximum tolerance)

**Circular references in properties:**
- Ignored (properties don't create hierarchy)

**Empty lines:**
- Preserved as `\n` in block text (allows paragraph breaks within blocks)

---

## 9. Serialization Rules

### 9.1 Normalization on Save

When saving to Markdown:
- Always use **4 spaces** per indentation level
- Always use `-` for bullets (no `*` or `+`)
- Ensure single space after `-`
- Write line endings as described in §9.1.1

#### 9.1.1 Line Endings

Block text always uses `\n` internally. The line-ending style is applied to
the whole file when it is written.

- When a page is loaded, its file's line-ending style is detected. A line
  ending is `\r\n` (CRLF) or a `\n` not preceded by `\r` (LF).
  - Every line ending is CRLF: the file is CRLF.
  - Every line ending is LF: the file is LF.
  - The file mixes both or contains no line ending: the platform-native style
    applies.
- Saving an existing page writes the detected style, so a CRLF file stays
  CRLF and an LF file stays LF.
- A new page that has no file yet is written in the platform-native style.
- Platform-native style: CRLF on Windows, LF on all other platforms.
- Reloading a page after an external change detects the style again.

### 9.2 Block Ordering

- Root blocks written in order from `Page.root_blocks`
- Child blocks written in order from `Block.children`
- Depth-first traversal

### 9.3 Block Property Serialization

- Only permanent IDs are written as `id::` property
- Temporary IDs are **not** written
- `collapsed:: true` is written only for collapsed blocks
- Metadata properties written immediately after block text, indented one level deeper
- If the block text has a `- ` line outside a fenced snippet, the metadata is written
  directly before the first such line. That line starts a new block on the next load (§8.1),
  and the metadata stays with the block it belongs to. A line consisting only of `-` counts
  as well. The first line of the block text never counts, as it follows the bullet.
- Property order: `id::` first, then `collapsed::`
- Other property lines are part of the block text and are written in place
  like any other continuation line (§3.2)
- Consequence for externally written files: a metadata line that stood
  between other lines of a block moves after the block text when Sinota saves
  the page, and `collapsed:: false` is not written back

**Example:**
```markdown
- Block with permanent ID
  id:: 7932eb1d-027d-4df5-a4eb-54b2e98bbf31
- Block with temporary ID (no property written)
```

### 9.4 Hard Line Break Serialization

Multi-line blocks are written with continuation lines indented with **2 spaces**:

```markdown
- First line
  Second line
  Third line

  Empty line above (2 spaces only)
    - Child block
      Continuation of child
```

**Rules:**
- Continuation lines are indented with **2 spaces** (not 4 spaces)
- This provides visual distinction from child blocks (which use 4 spaces)
- Empty lines within block text are written as blank lines with 2 spaces
- Hard line breaks (`\n`) in block text become continuation lines
- For fenced-code lines, these two structural spaces (plus block-depth
  indentation) are added before the exact stored leading code whitespace;
  they are not a substitute for it.
- A block whose text leaves a fenced snippet open
  (`spec/60-content-formatting.md` §3.4.2) is written with a closing line
  ` ``` ` after its last text line and before metadata lines that follow the text
  (§9.3). The block text in memory stays unchanged; the closing line becomes part of it on the next
  load. A block with all snippets closed is written without an added line.
- Whether a snippet is open is decided as the reader will see the written lines:
  outside an open snippet, a `- ` line in the block text starts a new block
  (§8.1), and the text after its bullet can open a snippet.
- This applies to every page content Sinota writes: page files, conflict copies
  and the recovery artefact. Page properties (frontmatter) are exempt, because
  they are read line by line without fence rules.

> **Rationale:** While a snippet is open, the reader takes `- ` lines and
> metadata lines as code content (§8.1). A page saved with an open snippet
> therefore lost all following blocks, their hierarchy and their permanent IDs
> to that block's text on the next load. Ending an open snippet at the next
> `- ` line while reading was rejected: such a line can be literal code.

---

## 10. Round-Trip Editing

### 10.1 External Editor Compatibility

Users can edit `.md` files in external editors (VS Code, Obsidian, etc.).

**Sinota must handle:**
- Indentation changes (tabs → 4 spaces, mixed indentation)
- Block merging (user deletes line break)
- Block splitting (user adds new `-` bullet)
- ID deletion (user removes `id::` property)
- Text edits (content changes)

### 10.2 Conflict Detection

When loading a file that was modified externally:
- Compare external-change signature with the last local-save signature.
  - The comparison MUST include the content hash; an equal modification time and size
    are not enough (`96-file-reload.md` §4.3).
- If the detected change matches the last local save signature, treat it as own-save and skip reload.
- If confirmed external, clear undo/redo history only for the affected page
  (`clear_history_for_page(page_key)` page isolation).
- Rebuild indices for the affected page.
- If the page is dirty, this is a conflict: Sinota keeps both versions via a
  conflict copy as specified in `96-file-reload.md` §4.3.

History-pruning isolation rule:
- `clear_history_for_page(page_key)` MUST only remove transactions that touch `page_key`
  and transactions that build on a removed one.
- A transaction builds on a removed one if it is in the same stack, would be undone
  or redone after it, and shares a page (`touched_pages`) with it or with another
  transaction removed for this reason. It was recorded for a state that is no
  longer reached and could remove or misplace blocks.
- A transaction touches a page if it belongs to that page or if a block that its
  Undo or Redo would change, move, remove or restore is on that page now. The
  second case arises when a block was removed from page `A` in Sinota and an
  external change puts a block with the same ID on page `B`: Undo on `A` MUST NOT
  change the block on `B`.
- Pruning also runs after the import of a page file that was created externally, and
  when a page is deleted or moved to another workspace in Sinota.
- Deleted/orphaned block IDs from unrelated pages MUST NOT cause cross-page history pruning.

### 10.3 Repair Strategies

**Missing IDs:**
- If a block is referenced (`((block-id))`) but ID is missing from file, assign new permanent ID
- Log warning to user

**Orphaned references:**
- If `((block-id))` references non-existent block, keep reference but mark as broken in backlinks
- Do not delete reference (user may restore block externally)

**Invalid indentation:**
- Normalize to nearest valid level (round to 4 spaces, tabs, or 2 spaces)
- Convert to 4 spaces on save
- Preserve hierarchy intent

**Duplicate IDs:**
- Block IDs are unique across the whole workspace, not only within a file.
- When several blocks carry the same `id::` value, the first occurrence keeps
  it as its permanent ID. Every later occurrence becomes a block with a new
  temporary ID (§4.1): its `id::` line is dropped from memory, so the next
  regular save of that page no longer writes it. Repair does not mark the page
  dirty and does not save it.
- "First" follows a fixed order: within a file, document order; across files
  on startup or workspace switch, the order in which roots are loaded, then
  the file path relative to its root, with `/` as separator on every platform,
  in byte order (independent of directory listing order and operating
  system).
- When a page is reloaded, imported or recovered, a block already present on
  another page of the document keeps the ID; the occurrence in the incoming
  page becomes the temporary copy. Blocks of the page being replaced do not
  count, nor do blocks which the changed file of the other page no longer holds
  (`96-file-reload.md` §3.3).
- If the block that kept the ID disappears while Sinota runs, its copy on another page gets
  the ID back as its permanent ID, for example if a file is copied and the original deleted
  afterwards:
  - This applies if the page of that block is removed, because it was deleted in Sinota or
    its file outside, and if it is reloaded from a file which no longer holds the ID. It does
    not apply if a single block is deleted in Sinota, because Undo can restore it.
  - Of several copies, the first in the order used on startup gets the ID.
  - If the file of the copy no longer holds the `id::` line because the page was saved
    meanwhile, the page counts as changed, so the line is written again. Shutdown writes it
    before Sinota ends, if resolving a conflict there has given the ID back.
  - Unsaved text and the cursor stay. The Undo history of the page is cleared as on a reload
    (`96-file-reload.md` §3.1).
  - A copy that has received another permanent ID meanwhile keeps that one. The blocks of a
    conflict copy (`96-file-reload.md` §4.3) never get an ID back.
- Two `id::` values are duplicates when they denote the same UUID, whatever
  their spelling (case, hyphens, braces or `urn:uuid:` prefix).
- `((id))` references keep pointing at the block that kept the ID.
- Each repair, within a file or across files, is logged at `warn` with the
  duplicate ID, the page that keeps it and the page of the copy (the same page
  for a duplicate within one file). A rejected import logs nothing. Logging never fails or panics on any block
  text (no byte slicing inside a character).

### 10.4 Workspace-Open Base Snapshot And Crash Recovery

- Unsaved local mutations are not durable until persisted to disk.
- On process startup and workspace switch, the initial base `Document` MUST be
  loaded only after the complete startup Git batch has reached its final disk
  state across all participating roots.
- The base snapshot MUST reflect the files observable on disk at that point and
  MUST NOT depend on the runtime file watcher replaying startup Git changes.
- Runtime MUST maintain a recovery artifact for unsaved dirty-page state
  (snapshot or equivalent) so abnormal exit can recover local mutations.
- On clean shutdown, the recovery artifact MUST be removed/cleared.
- On startup after abnormal exit, recovery MUST be applied after the post-Git
  base snapshot is loaded and before normal editing resumes.
- Recovered pages MUST be marked dirty. Autosave saves them without a further edit,
  once the idle time (`editor.auto_save_idle_seconds`) has passed after the workspace
  was opened.
- The recovery artifact records each page's agreed base; a recovered page whose
  file changed since that base is resolved as a conflict
  (`96-file-reload.md` §4.3). The artifact also records that a page was never saved;
  a file of its name found at recovery is a conflict too, unless its content is the
  same.
- Before a save writes a page, the artifact holds the text of that save. It also records
  for each page the content which a running save writes. A file with this content is
  Sinota's own save and no conflict at recovery, also if the page was edited further.
- A page is recovered into its recorded file also if the pages or journals directory is
  configured with `..`, as in `pages_directory = "../notes"`.
- Recovered dirty pages may intentionally differ from the final disk state.
  This explicit recovery overlay is the only exception to post-Git base-snapshot
  equality and is not a startup Git divergence.
- Recovery scope is page-content durability only; no block-level trash/safety-net semantics.
- An artifact is removed once none of its text is unsaved, also if all of it became conflict
  copies when it was recovered. The next opening would otherwise write the copies again.
- An artifact in the workspace which cannot be read is never overwritten or removed, and an
  alert names it. If its content is damaged, it is renamed to `damaged-<id>.json` in the
  same directory, for the user to inspect. If it cannot be read for another reason, or not
  be renamed, it stays for the next opening, and this session keeps its unsaved text in
  the local state directory (see below). Artifacts there are recovered in both cases.

**While the workspace cannot be written.** The artifact lies in the workspace
(`.sinota/recovery/`). If the drive of the workspace is disconnected
(`96-file-reload.md` §4.2) or the artifact cannot be written there, it is written to a
file of its own in the local state directory instead:
- `$XDG_STATE_HOME/sinota/recovery/`, by default `~/.local/state/sinota/recovery/`; on
  Windows `%LOCALAPPDATA%\sinota\recovery\`. On Unix, Sinota creates the directory
  readable for the user alone.
- The file names the workspace by its absolute path and up to 50 of its page files, or of
  its journal files if there are no others.
- Each session, which is one opening of the workspace by one running Sinota, writes only
  to its own file.
- Recovery creates nothing in the folder of a disconnected workspace.
- Once the artifact is written in the workspace again, or nothing is unsaved any more,
  the file is removed.
- Opening the workspace recovers these files together with the artifact in the
  workspace. A file stays until its text is saved or in another artifact.
- Of each session only the newest artifact counts. An artifact whose text a later session
  has recovered and stored again is outdated as well, for example if it could not be
  removed from a read-only drive.
- If two sessions left different text of the same page, the one in the workspace is
  recovered first, otherwise the newest. The file of the other is left alone until the
  next opening, and a warning says so. By then the first text is saved, so the other
  becomes a conflict copy (`96-file-reload.md` §4.3).
- If fewer than half of the named files exist when the workspace is opened, its drive is
  probably still disconnected. The file is then left alone and a warning names it.
- A file which names another path is recovered as well if the workspace has probably got
  this one, for example because its drive has another letter or mount point now. For this,
  the file must name at least three pages which are not journals, at least three quarters
  of them must exist in the opened workspace, and fewer than half of them at the path it
  names, with and without following its symbolic links as they were then. A path which was
  not valid UTF-8 cannot be checked, and its file is left alone. A notice gives the former
  path. A page whose file has changed since becomes a conflict copy as usual. Any other
  file for another path is left alone without a message. A copy of the workspace cannot be
  told from the workspace itself.
- If the text can be stored in neither place, an alert says so, once until it can be.
- If quitting leaves text in the state directory, or can store it nowhere, Sinota says so
  after the terminal is restored (`90-application-lifecycle.md` §4.5).

---

## 12. Performance Considerations

### 12.1 Parsing Performance

- Target: Parse 1000-block page in < 50ms
- Use streaming parser (line-by-line, no full AST)
- Avoid regex where possible (use simple string operations)

### 12.2 Serialization Performance

- Target: Serialize 1000-block page in < 50ms
- Use buffered writer
- Avoid repeated string allocations

### 12.3 Caching

- Parsed block structure is cached in `Document` (no re-parsing on every access)
- File modification time tracked to detect external changes

---

## 13. Acceptance Tests

### MP1 – Parse Simple Hierarchy
Given:
- Markdown file with 3 root blocks, 2 children each
When:
- Load file
Then:
- Document contains 9 blocks total
- Hierarchy matches indentation structure
- All blocks have temporary IDs

### MP2 – Parse Block with Permanent ID
Given:
- Markdown file with block containing `id::` property
When:
- Load file
Then:
- Block has permanent ID matching property value
- Property is not part of visible text

### MP3 – Parse Multi-Line Block
Given:
- Block with 3 continuation lines and 1 empty line
When:
- Load file
Then:
- Block text contains 3 hard line breaks (`\n`)
- Continuation lines are part of same block
- Empty line preserved as `\n` in block text

### MP4 – Serialize with Normalization
Given:
- Document with blocks using 2-space or 4-space indentation
When:
- Save to file
Then:
- File uses 4-space indentation
- All bullets are `-`

### MP5 – Round-Trip Preserves Structure
Given:
- Load file, modify block text, save file
When:
- Load file again
Then:
- Hierarchy unchanged
- Text changes preserved
- Temporary IDs regenerated (different UUIDs)
- Permanent IDs unchanged

### MP6 – Tolerant Parsing (Mixed Indentation)
Given:
- File with mixed tabs, 2-space, and 4-space indentation
When:
- Load file
Then:
- Hierarchy correctly parsed
- No errors thrown
- File normalized to 4 spaces on next save

### MP7 – ID Promotion on Reference
Given:
- Block with temporary ID
When:
- User creates block reference `((block-id))`
Then:
- Temporary ID promoted to permanent
- `id::` property added to block
- File marked dirty

### MP8 – External Edit Detection
Given:
- File modified externally (timestamp changed)
When:
- Load file
Then:
- Undo/redo history cleared
- Indices rebuilt
- Warning logged

### MP8b – Reload History Pruning Is Page-Isolated
Given:
- Undo stack contains transactions for page `A` and page `B`
When:
- Page `A` is reloaded externally and `clear_history_for_page(A)` runs
Then:
- Only transactions touching page `A`, and those that build on them (§10.2), are
  removed
- Transactions that concern only page `B` remain, unless they build on a removed
  transaction that changed both pages

### MP8b-2 – Undo Leaves A Block Alone That Moved Externally
Given:
- A block with a permanent ID was deleted from page `A`, or merged into its
  neighbour, and `A` was saved
- An external change puts a block with that ID on page `B`, either in the existing
  file or in a new one
When:
- Sinota reloads or imports `B`, then Undo runs
Then:
- Page `B` keeps the block, its text and its children
- Page `A` does not receive blocks from `B`
- Page `A` loses no block: earlier steps on `A` are removed as well, later steps on
  `A` can still be undone

### MP8c – Own-Save Reload Suppression
Given:
- Page `A` was just saved by Sinota
- File watcher emits a modify event for `A`
When:
- Reload check compares event file signature with last local-save signature
Then:
- Matching own-save event is ignored
- No reload and no page-history pruning occurs

### MP8d – Crash Recovery Restores Unsaved Dirty Pages
Given:
- Dirty in-memory mutations exist
- Application exits abnormally before save
When:
- Application restarts
Then:
- Recovery artifact is detected and loaded
- Unsaved page content is restored
- Restored pages are marked dirty
- Without any input, autosave writes them after the idle time and the recovery
  artifact is removed

### MP8e – Workspace-Open Base Snapshot Follows Startup Git

Given:
- Startup Git changes or removes a Markdown working-tree change
When:
- The document is loaded during process startup or workspace switch
Then:
- Loading occurs after the complete Git batch
- The base in-memory page content matches the final file on disk
- No runtime watcher event is required to establish that equality

### MP8f – Crash Recovery Is An Explicit Dirty Overlay

Given:
- The post-Git base document matches disk
- A valid recovery artifact contains newer unsaved page state
When:
- Recovery is applied
Then:
- The recovered content overlays the base document
- Every recovered page is marked dirty
- The intentional recovery difference is preserved for deterministic saving

### MP8g – Own Save Before A Crash Is No Conflict

Given:
- A save has written a page, also one which was edited further while the save was running
- Application exits abnormally before the recovery artifact is updated or removed
When:
- Application restarts
Then:
- The page has the text of the artifact and no conflict copy is written
- If another program has changed the file since the save, this is a conflict

### MP9 – Repair Missing ID
Given:
- File contains `((block-id))` reference
- Referenced block exists but has no `id::` property
When:
- Load file
Then:
- New permanent ID assigned to referenced block
- Warning logged

### MP10 – Page Naming Round-Trip
Given:
- Page with display name "Project Planning"
When:
- Save to file
Then:
- Filename is `Project Planning.md`
When:
- Load file
Then:
- Page key is `"project planning"`
- Display name is `"Project Planning"`

### MP10b – Hierarchical Page Naming
Given:
- Page with display name "Work/Projects/Alpha"
When:
- Save to file
Then:
- Filename is `Work___Projects___Alpha.md`
When:
- Load file
Then:
- Page key is `"work/projects/alpha"`
- Display name is `"Work/Projects/Alpha"`

### MP11 – Rename Rewrites Wiki Links Globally
Given:
- Page `Old Name` exists
- Other pages contain `[[Old Name]]` in content blocks and property blocks
When:
- Rename page to `New Name`
Then:
- All parsed page-link targets resolving to old key are rewritten to `[[New Name]]`
- Non-link text remains unchanged

### MP12 – Rename Preserves Markdown Link Labels
Given:
- A block contains `[Reference]([[Old Name]])`
When:
- Page `Old Name` is renamed to `New Name`
Then:
- Link target becomes `[Reference]([[New Name]])`
- Label `Reference` is unchanged

### MP13 – Rename Rejects Journal Pages and Key Collisions
Given:
- Current page is a journal page OR target key already exists
When:
- Rename is confirmed
Then:
- No file changes are performed
- No in-memory key migration is performed
- Operation returns localized validation/conflict error

### MP14 – Trash Delete Never Falls Back to Hard Delete
Given:
- Delete strategy `system_trash_auto`
When:
- Page delete is executed and the system trash fails
Then:
- The file is not removed
- The in-memory page, its blocks and the undo history stay unchanged
- An error is shown; no success message
- With strategy `hard_delete`, the same delete removes the file permanently

### MP15 – Non-Metadata Property Lines Round-Trip
Given:
- File content:
  ```markdown
  - Weekly
    template:: Weekly
    owner:: Alice
    id:: 7932eb1d-027d-4df5-a4eb-54b2e98bbf31
  ```
When:
- Page is loaded, edited elsewhere and saved
Then:
- Block text is `Weekly\ntemplate:: Weekly\nowner:: Alice`
- The block has the permanent ID from the file
- Saved file contains both `template:: Weekly` and `owner:: Alice` unchanged

### MP16 – Double-Colon Text Is Not a Property
Given:
- A block with continuation line `std::vec::Vec is a growable array`
When:
- Page is loaded and saved
Then:
- The line is part of the block text and is written back unchanged

---

## 13. Open Questions

- Additional property validation rules beyond `id::` (UUID) and `collapsed::` (boolean)
- Conflict resolution for concurrent edits (multi-device sync)
- Incremental parsing (only re-parse changed blocks)
- Support for other Markdown features (headings, code blocks)
- Property-based queries and indexing (tag search)

## Internal Serialization

The `serde_json` crate is used for internal serialization, tests, and the dirty-page
recovery artifact. It is not used to persist page files; page files are Markdown.

## Page Property Acceptance Tests

### PP1 – Parse Page Properties (Basic)
Given:
- Markdown file with `tags::` and `alias::` lines before first block
When:
- Load file
Then:
- Each frontmatter line becomes a property block (`BlockType::Property`)
- `block.text` preserves the line **as-is**
- First content block starts at the first `- ` line

### PP2 – Parse Comma-Separated Values
Given:
- Property line: `tags:: project/alpha, work\tasks, personal note`
When:
- Load file
Then:
- `parse_property_line()` returns `("tags", "project/alpha, work\\tasks, personal note")`
- Consumers may split on commas without mutating stored text

### PP3 – Multiple Property Lines (No Merge)
Given:
- File with:
  ```
  tags:: project, work
  tags:: urgent
  alias:: Alpha
  status:: draft
  status:: active
  ```
When:
- Load file
Then:
- Five property blocks are created, in the same order
- No merging or reordering occurs

### PP4 – Lossless Save (No Normalization)
Given:
- Property blocks including invalid lines and blank lines
When:
- Save to file
Then:
- Lines are written exactly as stored, in the same order
- Trailing empty property lines are removed
- Internal empty property lines are preserved

### PP5 – Empty Page with Properties
Given:
- Page with property blocks but no content blocks
When:
- Save to file
Then:
- File contains the property lines followed by `- ` (empty block)

### PP6 – Journal Page Preservation
Given:
- Journal page file with properties
When:
- Load and save journal page
Then:
- Property lines are preserved in file
- Properties are not rendered in UI
- Round-trip is lossless

### PP7 – Preserve Non-Property Lines
Given:
- Frontmatter with:
  ```
  tags:: project
  This is a comment
  # Heading
  alias:: Alpha
  - Block
  ```
When:
- Load and save file
Then:
- Journal page: all lines before the first `- ` block, including the comment
  and the heading, are preserved as property blocks
- Normal page: `tags::` and the comment are property blocks; the obvious
  heading ends the frontmatter (§5.2, §5.9) and starts the first content block,
  which absorbs the following unbulleted line, so the file is saved as
  `- # Heading` with `alias:: Alpha` as its continuation line

### PP8 – Empty Property Values (Preserved)
Given:
- File with:
  ```
  tags::
  alias:: Alpha
  status::
  ```
When:
- Load and save file
Then:
- `tags::` and `status::` lines are preserved as-is
- Only trailing empty lines may be removed

### PP9 – Round-Trip with External Edit
Given:
- File saved by Sinota
When:
- User adds property line externally and reloads
Then:
- New property line is preserved
- File is not normalized on next save

### PP10 – Frontmatter Without Blocks
Given:
- File with only frontmatter (no `- ` lines)
When:
- Load file
Then:
- Property blocks are created for every line
- One empty content block is created automatically
- No error is thrown

### PP11 – Alias Lookup (Exact Match)
Given:
- Page A: `display_name = "Project Alpha"`
- Page A has property `alias:: Alpha`
When:
- User opens page by query `Alpha` (or follows link `[[Alpha]]`)
Then:
- Page A is opened
- No new page is created

### PP12 – Alias Lookup Ranking (Prefix/Substring)
Given:
- Page A: name matches query by prefix
- Page B: alias matches query by prefix
- Page C: name matches query by substring
- Page D: alias matches query by substring
When:
- User opens by query
Then:
- Prefix matches are preferred over substring matches
- Name and alias have equal priority within the same match type

### PP13 – Alias Conflict Warning
Given:
- Two normal pages share alias `Alpha`
When:
- User opens query `Alpha`
Then:
- One deterministic page is opened (alphabetical display-name tie-break)
- Status bar shows ambiguity warning
- No automatic alias rewrite/removal is performed

### PP14 – Journal Pages Excluded from Alias Lookup
Given:
- Journal page contains property `alias:: Standup`
- Normal page does not contain this alias
When:
- User opens query `Standup`
Then:
- Journal alias is ignored for lookup
- Normal fallback behavior applies (create/open page from query)

---

## 14. Native Markdown v1 compatibility contract

The public-facing description, accepted as native Markdown v1 on 2026-12-07,
is [`docs/markdown-format.md`](../docs/markdown-format.md).
Its golden and negative sample inputs are catalogued in
[`tests/fixtures/markdown-v1/README.md`](../tests/fixtures/markdown-v1/README.md)
and asserted by `tests/markdown_v1_fixtures.rs`.

### 14.1 Scope and guarantees of v1

- The native format is UTF-8 text in bullet blocks, optional
  line-based `key:: value` frontmatter and ordinary block text, with canonical
  4-space child indentation and 2-space structural continuations.
- **Native Markdown v1 product decision (2026-11-01):** Frontmatter may
  contain only valid `key:: value` or `key::` lines and blank separators
  before the first `- ` block. Unbulleted headings and prose in that
  position are foreign Markdown. Current tolerant parsing and heading
  recovery remain available for existing files, without granting them
  native v1 compatibility.
- **Native Markdown v1 product decision (2026-11-01):** Fenced code
  snippets use exactly three backticks to open and close; the opening
  line may carry a language identifier. Tilde fences and extended
  backtick delimiters are outside the native compatibility guarantee.
  The parser currently toggles on lines starting with at least three
  backticks; this extra tolerance does not enlarge the v1 contract.
  Only backtick-fenced content receives the guaranteed literal-bullet
  and literal-metadata handling while the fence is open.
- `id::` (valid UUID) and `collapsed::` are **permanently reserved**
  block metadata (product decision 2026-10-31);
  ordinary text properties such as `due::`, `priority::`, `template::`
  and unknown keys remain part of the block text.
- Loaded native blocks must preserve logical text, child order, frontmatter
  lines, permanent IDs and recognised link targets across save/reload,
  allowing only documented normalisations in §§5.4 and 9.
- Unsupported foreign syntax is not automatically covered merely because
  tolerant parsing accepts it; arbitrary Markdown/GFM is not guaranteed to
  round-trip byte-for-byte or semantically.
- Mounted files remain writable by default (see `147-mountable-markdown-directories.md`
  §8.1). Opening alone does not rewrite. A save may normalise or lose
  foreign constructs; this is a documented limit, not guarded.
- The native page format version is independent of `Cargo.toml`'s release
  version. The workspace format marker `.sinota/workspace.toml` is specified
  in `97-workspace-management.md` §2.6.

### 14.2 Verification and changes

Positive fixture semantics and normalised outputs are verified through the
real page persistence path by `tests/markdown_v1_fixtures.rs`, and the foreign
constructs a save may normalise or lose are documented in
`docs/markdown-format.md` §8. The Windows run is recorded before the Alpha.
Global ID uniqueness follows §10.3. External conflicts follow
`96-file-reload.md` §4.3.

Do not turn a legacy parser tolerance into a permanent v1 guarantee without
a deliberate decision; any mismatch requires a spec correction or a separately
reviewed code change.
