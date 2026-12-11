# Backlinks UI

## Depends on
  - `spec/61-indexing-links-backlinks.md` (Link indexing, backlinks queries)
  - `spec/40-rendering-pipeline.md` (Visual rows, viewport rendering)
  - `spec/80-journal-model.md` (Cross-page editing pattern)
  - `spec/10-core-architecture.md` (Document model, block ownership)

---

## 1. Goals & Non-Goals

### 1.1 Goals
- Display backlinks inline at the end of pages and journal entries
- Group backlinks by source page with clear visual hierarchy
- Keep backlinks text read-only in the backlinks section
- Integrate seamlessly with existing navigation and targeted actions
- Provide configurable sorting and display options
- Support backlinks in both Single Page and Journal Stream modes
- Display the complete backlink collection without a user-facing cap or
  pagination.

### 1.2 Non-Goals
- Backlinks overlay/popup widget
- Filtering or searching within backlinks
- Backlinks graph visualization
- Toggle to hide/show backlinks section

---

## 2. Terminology

### 2.1 Backlink
A **backlink** is a reference from another page/block to the current page.
- **Source block:** The block containing the link
- **Target page:** The page being linked to (current page)
- **Backlink snippet:** The source block + all its children, displayed in the backlinks section

### 2.2 Backlinks Section
The **backlinks section** is the inline area at the end of a page/journal entry that displays all backlinks.
- Only shown if backlinks exist (empty sections are omitted)
- Always visible (no toggle functionality)
- Grouped by source page

### 2.3 Journal Key Normalization
Backlink resolution for journal pages uses the canonical journal page key from `spec/80-journal-model.md`.

- Canonical journal key: `YYYY_MM_DD`
- Link input may use either `[[YYYY-MM-DD]]` or `[[YYYY_MM_DD]]`
- Both link forms MUST normalize to `YYYY_MM_DD` before backlink lookup/rendering

---

## 3. UI Layout & Rendering

### 3.1 Single Page Mode

```
┌─────────────────────────────────────────────────────────┐
│ Page Title (if enabled)                                 │
├─────────────────────────────────────────────────────────┤
│ • Normal content block 1                                │
│ • Normal content block 2                                │
│   • Child block                                         │
│ • Normal content block 3                                │
│                                                         │
│ Backlinks                          ← Section header     │
│                                                         │
│ Source Page A                      ← Source page header │
│ • Backlink block from A            ← Read-only content  │
│   • Child of backlink              ← Read-only content  │
│ • Another backlink from A          ← Read-only content  │
│                                                         │
│ Source Page B                      ← Source page header │
│ • Backlink block from B            ← Read-only content  │
└─────────────────────────────────────────────────────────┘
```

### 3.2 Journal Stream Mode

```
┌─────────────────────────────────────────────────────────┐
│ 2025-12-20                         ← Date header        │
│ • Content for Dec 20                                    │
│ • More content                                          │
│                                                         │
│ Backlinks                          ← Section header     │
│ Project Notes                      ← Source page header │
│ • Referenced Dec 20 in meeting     ← Read-only content  │
│                                                         │
│ 2025-12-21                         ← Date header        │
│ • Content for Dec 21                                    │
│                                                         │
│ Backlinks                          ← Section header     │
│ Weekly Review                      ← Source page header │
│ • Mentioned Dec 21 standup         ← Read-only content  │
└─────────────────────────────────────────────────────────┘
```

---

## 4. Visual Row Types

### 4.1 PageVisualRow Extension

Extend `PageVisualRow` enum in `src/ui/renderer/types.rs`:

```rust
pub enum PageVisualRow {
    PageHeader { /* existing */ },
    Content(VisualRow),
    
    // NEW: Backlinks support
    BacklinksHeader {
        text: String,           // "Backlinks"
        style: Style,           // Bold
        is_section_header: bool, // true for "Backlinks", false for source page
    },
    BacklinksSpacing,           // Empty line between groups
}
```

### 4.2 StreamVisualRow Extension

Extend `StreamVisualRow` enum in `src/ui/renderer/types.rs`:

```rust
pub enum StreamVisualRow {
    DateHeader { /* existing */ },
    Content(VisualRow),
    
    // NEW: Backlinks support
    BacklinksHeader {
        text: String,
        style: Style,
        is_section_header: bool,
    },
    BacklinksSpacing,
}
```

---

## 5. Rendering Algorithm

### 5.1 Single Page Mode

In `ViewportRenderer::build_page_visual_rows()`:

```rust
pub fn build_page_visual_rows(&mut self) -> (Vec<PageVisualRow>, Option<(usize, usize)>, bool) {
    let mut rows = Vec::new();

    // 1. Page Header (if enabled and not journal page)
    if self.config.page_header.enabled && !is_journal_page(...) {
        rows.push(PageVisualRow::PageHeader { /* ... */ });
    }

    // 2. Normal Content Blocks
    let (content_rows, cursor_pos, had_error) = self.build_visual_rows();
    rows.extend(content_rows.into_iter().map(PageVisualRow::Content));

    // 3. Backlinks Section (NEW!)
    if let Some(backlinks_rows) = self.build_backlinks_section() {
        rows.extend(backlinks_rows);
    }

    (rows, cursor_pos, had_error)
}
```

### 5.2 Backlinks Section Builder

```rust
fn build_backlinks_section(&mut self) -> Option<Vec<PageVisualRow>> {
    let current_page = self.get_current_page()?;
    let backlink_block_ids = self.link_index.get_page_backlinks(&current_page.key);

    if backlink_block_ids.is_empty() {
        return None; // No backlinks → omit section entirely
    }

    let mut rows = Vec::new();

    // Section Header: "Backlinks" (bold)
    rows.push(PageVisualRow::BacklinksSpacing); // Empty line before section
    rows.push(PageVisualRow::BacklinksHeader {
        text: "Backlinks".to_string(),
        style: Style::default().add_modifier(Modifier::BOLD),
        is_section_header: true,
    });
    rows.push(PageVisualRow::BacklinksSpacing); // Empty line after header

    // Group by source page
    let grouped = self.group_backlinks_by_page(backlink_block_ids);

    for (source_page_key, block_ids) in grouped {
        // Source Page Header (italic)
        rows.push(PageVisualRow::BacklinksHeader {
            text: source_page_key.display_name(),
            style: Style::default().add_modifier(Modifier::ITALIC),
            is_section_header: false,
        });

        // Render each backlink block + all children (recursive)
        for block_id in block_ids {
            let block_rows = self.render_block_with_children(block_id);
            rows.extend(block_rows.into_iter().map(PageVisualRow::Content));
        }

        // Spacing between groups
        rows.push(PageVisualRow::BacklinksSpacing);
    }

    Some(rows)
}
```

### 5.3 Grouping and Sorting

```rust
fn group_backlinks_by_page(
    &self,
    block_ids: Vec<BlockId>
) -> Vec<(PageKey, Vec<BlockId>)> {
    let mut groups: HashMap<PageKey, Vec<BlockId>> = HashMap::new();

    for block_id in block_ids {
        if let Some(page) = self.document.find_page_of_block(&block_id) {
            groups.entry(page.key.clone())
                .or_default()
                .push(block_id);
        }
    }

    // Sort by page name (configurable via VisualConfig)
    let mut result: Vec<_> = groups.into_iter().collect();

    match self.config.backlinks.sort_order {
        BacklinksSortOrder::Alphabetical => {
            result.sort_by(|(a, _), (b, _)| a.as_str().cmp(b.as_str()));
        }
        BacklinksSortOrder::MostRecent => {
            // Sort by page modification time (newest first)
            result.sort_by(|(a, _), (b, _)| {
                let a_mtime = self.document.get_page(a).and_then(|p| p.mtime);
                let b_mtime = self.document.get_page(b).and_then(|p| p.mtime);
                b_mtime.cmp(&a_mtime) // Reverse for newest first
            });
        }
    }

    result
}
```

### 5.4 Recursive Block Rendering

```rust
fn render_block_with_children(&mut self, block_id: BlockId) -> Vec<VisualRow> {
    let mut rows = Vec::new();

    // Render parent block (full content, no truncation)
    let parent_rows = self.render_single_block(block_id);
    rows.extend(parent_rows);

    // Render all children recursively
    if let Some(block) = self.document.get_block(&block_id) {
        for child_id in &block.children {
            let child_rows = self.render_block_with_children(*child_id);
            rows.extend(child_rows);
        }
    }

    rows
}
```

### 5.5 Journal Stream Mode

In `ViewportRenderer::build_stream_visual_rows()`:

```rust
pub fn build_stream_visual_rows(
    &mut self,
    stream_blocks: &[StreamBlock],
) -> (Vec<StreamVisualRow>, Option<(usize, usize)>, bool) {
    let mut rows = Vec::new();
    let mut current_date: Option<NaiveDate> = None;

    for stream_block in stream_blocks {
        match stream_block {
            StreamBlock::DateHeader { date } => {
                current_date = Some(*date);
                rows.extend(StreamVisualRow::date_header(*date, ...));
            }
            StreamBlock::ContentBlock { block_id, .. } => {
                // Normal content
                let content_rows = self.render_block(*block_id);
                rows.extend(content_rows.into_iter().map(StreamVisualRow::Content));
            }
        }
    }

    // After all blocks for a day, add backlinks for that day
    if let Some(date) = current_date {
        if let Some(backlinks) = self.build_backlinks_for_day(date) {
            rows.extend(backlinks);
        }
    }

    (rows, cursor_pos, had_error)
}
```

---

## 6. Cursor Navigation

### 6.1 Navigation Behavior

**Backlinks Header Rows:**
- Cursor **skips** over `BacklinksHeader` rows (like Date Headers)
- Up/Down navigation automatically jumps to next/previous content row
- No special handling needed (existing skip logic applies)

**Backlinks Content Rows:**
- Cursor **can land** on backlink content rows
- Navigation works exactly like normal content blocks
- No visual distinction from normal blocks
- SinglePage navigation and targeting carry `MainContent` or `Backlinks`
  occurrence context. This remains necessary when a self-link source block is
  rendered in both locations with the same `BlockId`.

### 6.2 Visual Row Skipping

In `src/ui/renderer/viewport.rs`:

```rust
// Existing logic for skipping non-content rows
fn is_navigable_row(row: &PageVisualRow) -> bool {
    matches!(row, PageVisualRow::Content(_))
}

// Backlinks headers and spacing are automatically skipped
```

### 6.3 Virtual Section Navigation

**Problem:** Backlink blocks belong to source pages, which may be another page or
the current page for a self-link. Standard navigation
(`next_block_in_page()`, `previous_block_in_page()`) only knows about blocks in
`page.root_blocks`, and `BlockId` membership alone cannot distinguish a
self-link's main-content and Backlinks occurrences.

**Solution:** Extend navigation helpers to recognize "virtual sections" — blocks from other pages displayed within the current view.

#### 6.3.1 Architecture Pattern

Backlinks are **virtual sections** similar to how Journal Stream displays blocks from multiple pages. The solution reuses the stream navigation pattern:

1. **Try page-level navigation first** (existing behavior)
2. **If at boundary, check for virtual sections** (backlinks)
3. **Navigate into/out of virtual sections** seamlessly

This pattern applies to **both view modes**:
- **SinglePage:** Navigate from page content → backlinks → end
- **JournalStream:** Navigate from day content → day backlinks → next day

SinglePage virtual-section navigation accepts the current
`single_page_cursor_context` and returns the target block together with its target
context. Entering or moving within backlinks returns `Backlinks`; leaving them,
opening a source occurrence, or selecting ordinary page content returns
`MainContent`.

The same virtual-section ordering also defines Select-mode jump behavior:
- `Home` targets the first **normal content** block of the current page/day
- `End` targets the last **normal content** block first
- Repeated `End` on that boundary enters the last backlink block for the same
  page/day when backlinks exist

#### 6.3.2 Implementation Requirements

`CommandExecutor` owns the current SinglePage and JournalStream contexts and uses
the existing `LinkIndex` for rendered backlink order.

SinglePage virtual-section helpers MUST accept the current `BlockId` and
`SinglePageCursorContext` and return a target containing both values:

```rust
SinglePageNavTarget {
    block_id: BlockId,
    context: SinglePageCursorContext,
}
```

The SinglePage host is always the page from `ViewMode::SinglePage`, never the
owning page inferred from the current block.

- From `MainContent`, navigate only in the host page's authored block order and
  enter its first backlink after the authored end.
- From `Backlinks`, navigate only in the host page's rendered backlink order and
  return to its last authored block before the first backlink.
- Return `MainContent` for authored targets and `Backlinks` for backlink targets.
- Do not infer the current occurrence from backlink membership because a
  self-link's `BlockId` belongs to both orders.

JournalStream helpers retain the corresponding
`StreamCursorContext::Backlinks { host_page_key }` contract and may cross day
boundaries according to the stream rules.

#### 6.3.3 Integration into Move Commands

Edit and Select movement MUST install the returned context together with the
target block.
Crossing into Backlinks from Edit changes to Select before installing the target.
Blockwise movement, `Home`, `End`, and pagewise movement use the same context-aware
ordering and cannot reconstruct context from the returned `BlockId`.

#### 6.3.4 Helper Functions

First/last-backlink helpers use the host page's rendered backlink order.
Any predicate that asks whether the current selection is in Backlinks MUST require
`SinglePageCursorContext::Backlinks` or the matching JournalStream context; owning
page inequality is not an occurrence predicate.

## 7. Backlinks Interaction Model (Read-Only + Targeted Actions)

### 7.1 Read-only contract

Backlink content rows are selectable but not directly editable in the backlinks section.

- SinglePage identifies a selected row by `(block_id, single_page_context)`.
- JournalStream identifies it by `(block_id, stream_context)`.
- Entering the backlinks section while currently in Edit mode MUST switch to Select mode.
- While selection stays in the backlinks section, direct text editing and structural edit commands are disallowed (no-op success). Exception: `InsertTemplate` is unavailable there and gives rejection feedback (`spec/179-block-templates.md` §4.1).
- Moving from backlinks back to the main content area does not auto-enter Edit mode; mode remains Select.

### 7.2 Allowed actions in backlinks section

The following actions are allowed on selected backlink rows:

- `CycleTaskStatus` (`Ctrl+T`) applies to the selected source block.
- Link following is allowed from Select mode on backlink rows, and uses the same
  commands as on ordinary selected blocks:
  - `OpenFirstLink` follows the first resolvable link of the selected backlink block.
  - `OpenLinkAtIndex(index)` continues to open the indexed link from the selected backlink block.
  - `FollowLink` is not available here; it is an Edit-mode cursor command.
- `OpenActionableTarget` (`Ctrl+O`) opens the selected backlink source block
  through the ordinary active-pane navigation path; it does not follow the
  first link inside that source block.
- `OpenActionableTargetInReferencePane` (`Ctrl+K Enter`) resolves the same source
  block but changes only the inactive/reference pane target and history.
- `Enter` opens the selected backlink's source block using the normal view-target switching mode rules from `spec/20-editor-interaction.md` §2.3.
  - `Enter` in backlinks never means "enter edit here".
  - `Enter` does not prioritize in-place link follow; source-jump behavior is unconditional.
  - `Enter` does not force Edit mode; destination mode is determined by stored ViewState/carry-over semantics like other §2.3 target switches.

### 7.3 Ownership and persistence for targeted actions

**Key Principle:** every backlink row references a source block owned by another (or the same) page.

A same-page source remains visible and fully actionable in the Backlinks section.
Its `Backlinks` occurrence resolves to the source block, while the same `BlockId`
in `MainContent` remains ordinary selected content. Active source opening changes
the occurrence context to `MainContent`; reference source opening reveals that
main-content occurrence in the inactive pane.

For allowed mutating actions (currently `CycleTaskStatus`):
1. Action resolves the selected backlink source `block_id`.
2. Mutation executes against that source block.
3. Persistence writes the owning source page.
4. Backlinks view rebuild/remap follows normal virtual-section selection rules.

Transactions capture SinglePage occurrence context together with editor mode.
Undo, redo, and transaction coalescing preserve that context just as they preserve
JournalStream context, so a mutation cannot move a self-backlink selection to its
identical MainContent occurrence.

---

## 8. Configuration

### 8.1 VisualConfig Extension

Add to `src/core/config.rs`:

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BacklinksConfig {
    /// Sort order for backlink groups
    pub sort_order: BacklinksSortOrder,

    /// Whether to show backlinks section (always true)
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum BacklinksSortOrder {
    /// Sort source pages alphabetically (default)
    Alphabetical,
    /// Sort source pages by modification time (newest first)
    MostRecent,
}

impl Default for BacklinksConfig {
    fn default() -> Self {
        Self {
            sort_order: BacklinksSortOrder::Alphabetical,
            enabled: true,
        }
    }
}
```

### 8.2 Configuration File

In `config.toml`:

```toml
[backlinks]
enabled = true
sort_order = "Alphabetical"  # or "MostRecent"
```

---

## 9. Performance Considerations

### 9.1 Rendering Performance

**Concern:** Large number of backlinks (100+) could slow rendering.

**Mitigation:**
- Backlinks are rendered once per viewport build (same as normal content)
- No additional overhead beyond normal block rendering

### 9.2 Index Lookup Performance

**Concern:** `get_page_backlinks()` lookup on every render.

**Mitigation:**
- Link index is already optimized (HashMap lookup: O(1))
- Grouping and sorting: O(n log n) where n = number of backlinks
- Acceptable for typical use cases (<100 backlinks per page)

---

## 10. Edge Cases

### 10.1 No Backlinks

**Behavior:** Backlinks section is completely omitted.
- No "No backlinks" message
- No empty section header
- Page ends with normal content

### 10.2 Circular References

**Scenario:** Page A links to Page B, Page B links to Page A.

**Behavior:** No issue — backlinks show only **incoming** links.
- Page A shows backlink from B
- Page B shows backlink from A
- No infinite recursion

### 10.3 Self-References

**Scenario:** Page links to itself.

**Behavior:** Self-reference appears in backlinks section.
- Source page = current page
- Displayed like any other backlink group

### 10.4 Orphaned Blocks

**Scenario:** Backlink block exists but not in any page.

**Behavior:** Skipped during grouping.
- `find_page_of_block()` returns `None`
- Block is not displayed in backlinks section

---

## 11. Testing Requirements

### 11.1 Unit Tests

**Grouping and Sorting:**
- Test alphabetical sorting
- Test most-recent sorting
- Test empty backlinks (returns None)
- Test single source page
- Test multiple source pages

**Rendering:**
- Test backlinks section rendering
- Test header styles (bold, italic)
- Test spacing between groups
- Test recursive child rendering

**Navigation:**
- Test cursor skips header rows
- Test cursor lands on content rows
- Test Up/Down navigation across backlinks
- Test paired self-link occurrences: the main-content row retains normal
  traversal and the Backlinks row retains virtual-section traversal.
- Test cursor projection and mouse selection distinguish those paired rows.

### 11.2 Integration Tests

**Read-only + targeted actions:**
- Test entering backlinks from Edit switches to Select
- Test text/structural edit commands are blocked while selection is in backlinks
- Test `Enter` on backlink row opens the source block without forcing Edit mode
- Test `CycleTaskStatus` from backlink row mutates source block and persists source page
- Test link-follow commands from backlink row (`OpenFirstLink`, `OpenLinkAtIndex`) resolve against selected source block text
- Test `FollowLink` is unavailable from a selected backlink row
- Test undo/redo for allowed source-block mutations triggered from backlinks
- Test a SinglePage self-backlink is actionable only from its `Backlinks`
  occurrence and opens its `MainContent` source occurrence.
- Test SinglePage Backlinks occurrence context survives pane-local ViewState
  save/restore and focus switching.

**Invalidation:**
- Test source-block mutation from backlinks updates source page + host page viewport
- Test link index updates on text changes
- Test backlinks section updates on link changes

**Journal Stream:**
- Test backlinks appear at end of each day
- Test empty days have no backlinks section
- Test read-only + targeted-actions behavior in stream-mode backlinks

---

## 12. Acceptance Criteria

### 12.1 Single Page Mode

- [ ] Backlinks section appears at end of page
- [ ] Section header "Backlinks" is bold
- [ ] Source page headers are italic
- [ ] Backlinks are grouped by source page
- [ ] Groups are sorted alphabetically (default)
- [ ] Full blocks + children are displayed
- [ ] No truncation of backlink content
- [ ] Empty backlinks → no section shown
- [ ] Cursor can land on backlink blocks
- [ ] Cursor skips header rows
- [ ] Self-backlink and main-content occurrences are distinguished by
      SinglePage occurrence context
- [ ] Entering backlinks from Edit switches to Select
- [ ] Direct text/structural edits are blocked in backlinks section
- [ ] `Enter` on backlink row jumps to the source block without forcing Edit mode
- [ ] `CycleTaskStatus` is allowed from backlink rows and mutates source block
- [ ] Link-follow commands are allowed from backlink rows
- [ ] Moving back to main content keeps Select mode

### 12.2 Journal Stream Mode

- [ ] Backlinks appear at end of each day
- [ ] Only shown if backlinks exist for that day
- [ ] Same grouping and sorting as Single Page
- [ ] Read-only + targeted-actions model matches Single Page backlinks behavior
- [ ] Navigation seamless across days and backlinks

### 12.3 Configuration

- [ ] Sort order configurable (Alphabetical, MostRecent)
- [ ] Configuration persists in config.toml
- [ ] Changes apply immediately on reload

---

## End of Specification
