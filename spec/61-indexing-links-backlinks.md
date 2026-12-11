# Indexing, Links & Backlinks

## Depends on
  - 10-core-architecture.md (block/page model)
  - 20-editor-interaction.md (editing operations affecting index)
  - 30-text-buffer.md (transactions, revisions)
  - 60-content-formatting.md (supported link syntaxes)
## Related
  - 179-block-templates.md (template subtrees are excluded, §4.5)

---

## 1. Goals & Non-Goals

### Goals
- Support wiki-style linking:
  - `[[Page Name]]` page links
  - `((block-id))` block references
- Support namespace-style page names (`Project/Topic`) with virtual namespace targets
- Support tag classification (`#tag`) for cross-page block retrieval
- Provide backlinks:
  - For a given page, list all blocks that reference it
  - For a given block, list all blocks that reference it
- Keep indexing fast and incremental during editing
- Persist and reload indices efficiently

### Non-Goals
- Graph visualization
- Advanced query language (Datalog, etc.)
- Full text search ranking
- External sync or collaboration

---

## 2. Terminology & Identifiers

### 2.1 Page
A **Page** is a named entity, referenced via `[[Page Name]]`.

- Page names are case-insensitive for lookup
- Canonical form:
  - Trim whitespace
  - Collapse internal whitespace runs to a single space
  - Preserve original display casing (first seen) for UI

### 2.2 Block Reference
A **Block Reference** is `((block-id))` where `block-id` matches a block identifier format.

Current constraints:
- `block-id` is assumed to be a stable unique id (e.g., UUID)
- No validation required at parse time, but invalid references are ignored by index

### 2.3 Link Occurrence
A **Link Occurrence** is a single mention of a page or block reference inside a block's text.

### 2.4 Namespace Target (MVP)
A **Namespace Target** is a virtual target derived from path-style page names using `/`.

Example:
- Concrete page: `Project/Alpha/Notes`
- Virtual namespace targets:
  - `Project`
  - `Project/Alpha`

Namespace target behavior (MVP):
- Namespace targets are virtual and not persisted as normal pages.
- Opening a namespace target lists child concrete pages as page links.
- Listing includes all descendant concrete pages below that namespace prefix.
- Each listed concrete descendant is one selectable result row identified by its
  exact existing `PageKey`; headings and other presentation rows are not selectable.
- Opening the target selects the first result row when one exists and otherwise
  leaves row selection empty.
- Activating a selected row opens that exact existing page as `SinglePage` in Select
  mode with no selected block and no source reveal. It does not restore a stored
  page state, materialize a namespace page, mutate the document, or clear undo/redo.
- A target change pushes the previous active state to active navigation history.
- A missing or stale selected page identity is a successful no-op.

### 2.5 Tag Target (MVP)
A **Tag Target** is a virtual target for tag queries:
- Form: `tag:<canonical-tag>`
- Example: `tag:meeting`

Tag targets list blocks that contain the corresponding tag token.
Each listed block is one selectable source row identified by its exact existing
source `PageKey` and `BlockId`; source-page headings and other presentation rows are
not selectable.
Opening the target selects the first source row when one exists and otherwise leaves
row selection empty.
Activating a selected source row opens the exact source block through the established
source-block navigation path: an ordinary-page source opens its `SinglePage`, while a
journal-page source opens `JournalStream` anchored to the source date.
The destination focuses the exact source block in Edit mode rather than editing the
virtual tag row in place.
Activation does not materialize a `tag:<canonical-tag>` page or mutate the document;
it pushes active navigation history on a target change and preserves undo/redo.
A missing or stale source identity is a successful no-op.

---

## 3. Index Data Structures

### 3.1 Forward Index (per block)
For each block:
- `out_page_links: Vec<PageKey>`
- `out_block_refs: Vec<BlockId>`

Stored as:
- `BlockLinks { revision: u64, pages: Vec<PageKey>, blocks: Vec<BlockId> }`

### 3.2 Reverse Index (backlinks)
Reverse index maps targets to sources:

- `page_backlinks: HashMap<PageKey, Vec<BlockId>>`
- `block_backlinks: HashMap<BlockId, Vec<BlockId>>`

Where the Vec contains **source block ids**.

Constraints:
- Source lists MUST be de-duplicated
- Order MAY be unspecified in storage, but UI can sort by timestamp or document order

### 3.3 Optional: Page Registry
Maintain:
- `page_registry: HashMap<PageKey, PageDisplayName>`

### 3.4 Namespace and Tag Indices (MVP)

- Namespace index (derived; no persistence requirement):
  - `namespace_children: HashMap<PageKey, Vec<PageKey>>`
  - maps namespace target -> descendant concrete pages
- Tag reverse index:
  - `tag_backlinks: HashMap<TagKey, Vec<BlockId>>`
  - maps canonical tag -> source blocks containing that tag
- Tag display registry:
  - `tag_display_names: HashMap<TagKey, String>`
  - maps canonical tag -> deterministic display spelling for UI surfaces
  - selection rule: preserve the first-seen original casing for that canonical
    tag key

---

## 4. Parsing Rules for Indexing

Indexing SHALL parse only the supported syntaxes from `spec/60-content-formatting.md`.

### 4.1 Page Link Parsing
Detect sequences:
- `[[` + content + `]]`

Rules:
- Content may contain any characters except `]`
- Empty names ignored
- Canonicalize to PageKey

### 4.2 Block Ref Parsing
Detect sequences:
- `((` + id + `))`

Rules:
- id must match configured regex (default: UUID-ish)
- If not matching, ignore (still rendered verbatim)

### 4.3 Complexity
- Parsing is O(n) in block length
- Parsing results cached per `(block_id, revision)`

### 4.4 Tag Parsing for Indexing (MVP)

Detect sequences:
- `#` + tag-body

Rules:
- Reuse formatting spec precedence/exclusion rules (`spec/60-content-formatting.md` §9.1).
- Parse tag membership with the effective `[links.schemes]` table used by
  rendering, not a fixed built-in-only table. Rebuild the index with the
  effective schemes on startup and workspace switch; incremental block updates
  and externally reloaded pages use the same table. Changing `config.toml`
  takes effect at the next supported configuration load, not through a new
  runtime hot-reload mechanism.
- Canonicalize tag keys to lowercase for indexing/query.
- Preserve a display form for UI suggestion surfaces from the first-seen tag
  spelling per canonical key.
- Multiple same-tag occurrences in one block count as one source entry per block.

### 4.5 Template Subtree Exclusion

Blocks in a template subtree (`spec/179-block-templates.md` §5) are not
sources in the reverse indices: they add no entries to `page_backlinks`,
`block_backlinks` or `tag_backlinks`. Their page links also create no virtual
page targets. Rendering and link navigation of these blocks are unchanged.

---

## 5. Incremental Index Updates

### 5.1 Trigger Points
Index updates MUST occur on these transactions:
- `InsertText`
- `DeleteBackward/DeleteForward`
- `SplitBlock`
- `MergeBlock`
- Any operation that changes a block's text

Operations that only change structure (indent/outdent) do NOT require re-indexing unless text changes
or a block's template-subtree membership changes (§4.5, `spec/179-block-templates.md` §5).

### 5.2 Update Algorithm (per mutated block)
On block text change:
1. Compute new `BlockLinks` (forward links) for the block
2. Compute delta vs previous links:
   - added pages, removed pages
   - added block refs, removed block refs
3. Apply delta to reverse indices:
   - For each added target, add source block id
   - For each removed target, remove source block id

### 5.3 Split/Merge Handling
SplitBlock:
- Original block becomes A, new block becomes B
- Reindex both A and B (they have new revisions)
- Apply deltas accordingly

MergeBlock:
- Merged block becomes A
- Removed block B:
  - Remove B as a source from all reverse index targets (using B's stored forward links)
- Reindex A and apply delta

---

## 6. Persistence

### 6.1 Storage Requirements
The index SHOULD be persistable to disk to avoid full rebuild at startup.

Persist:
- Per-block forward links (BlockLinks) and revisions
- Reverse indices MAY be rebuilt from forward links on load

Recommended approach:
- Store forward index; rebuild reverse index on startup for correctness

### 6.2 Startup Rebuild
On load:
- Iterate blocks
- Parse links (or load cached forward links if revision matches)
- Populate reverse indices

---

## 7. Backlinks Queries

### 7.1 Get Page Backlinks
API:
- `fn backlinks_for_page(page_key: &PageKey) -> Vec<BlockId>`

Behavior:
- Returns source blocks referencing the page
- UI can sort by:
  1) document order
  2) journal date then order (if journal model exists)

### 7.2 Get Block Backlinks
API:
- `fn backlinks_for_block(block_id: &BlockId) -> Vec<BlockId>`

---

## 8. Basic Search Hooks

While full search is out of scope, indexing shall provide hooks:
- `pages_by_prefix(prefix) -> Vec<PageKey>` for autocomplete
- `blocks_referencing(page/block) -> Vec<BlockId>`
- `pages_in_namespace(namespace_key) -> Vec<PageKey>`
- `blocks_by_tag(tag_key) -> Vec<BlockId>`

---

## 9. Performance Constraints

- Reindex on single-character edit MUST be bounded:
  - Only the current block is reparsed
  - Delta application is O(k) where k is number of links in that block
- Reverse index lists must avoid excessive allocations:
  - Use smallvec or hashset during update to dedupe then store Vec
- Backlink display must include all backlinks; rendering may virtualize the full
  list without imposing a user-facing item limit.

---

## 10. Acceptance Tests

### L1 – Page Link Detected
Given:
- Block text: "See [[My Page]]"
When:
- Index updated
Then:
- out_page_links contains "my page" (canonical)
- page_backlinks["my page"] contains this block id

### L2 – Block Ref Detected
Given:
- Block text: "Ref ((123e4567-e89b-12d3-a456-426614174000))"
When:
- Index updated
Then:
- out_block_refs contains that id
- block_backlinks[target] contains this block id

### L3 – Delta Update on Edit
Given:
- Block initially links to [[A]]
When:
- User edits text to link to [[B]] instead
Then:
- backlink removed from A
- backlink added to B

### L4 – Merge Removes Source
Given:
- Block B links to [[X]]
When:
- B merged into A and B removed
Then:
- X backlinks do not contain B

### L5 – Namespace Target Lists Descendants
Given:
- Existing pages: `Project/Alpha`, `Project/Beta/Notes`, `Personal/Ideas`
When:
- Namespace target `Project` is opened
Then:
- Result includes links to `Project/Alpha` and `Project/Beta/Notes`
- Result does not include `Personal/Ideas`

### L6 – Tag Index Is Case-Insensitive
Given:
- Block A contains `#Meeting`
- Block B contains `#meeting`
When:
- Tag target `tag:meeting` is queried
Then:
- Both block ids are returned

### L7 – Tag and Page Link Stay Distinct
Given:
- Block text: `#Meeting [[Meeting]]`
When:
- Index updated
Then:
- `tag_backlinks["meeting"]` contains the block id
- `page_backlinks["meeting"]` contains the block id (from page link)
- Tag and page-link lookups remain separate APIs/targets

---

## 11. Open Questions (Deferred)
- Link navigation commands

---

## End of Spec
