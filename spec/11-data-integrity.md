# Data Integrity & Validation

## Depends on
  - 10-core-architecture.md (block/page model)
  - 90-application-lifecycle.md (startup sequence)
  - persistence.rs (load/save operations)

## 1. Goals & Non-Goals

### Goals
- Detect data corruption early (at load time)
- Provide clear warnings/errors for corrupted data
- Enable graceful degradation (skip corrupted blocks instead of crashing)
- Prevent navigation failures due to missing blocks
- Log validation issues for debugging

### Non-Goals
- Automatic repair of corrupted data
- Data migration or schema versioning
- Backup/restore functionality
- Atomic file operations (deferred)

---

## 2. Validation Rules

### 2.1 Document Structure Validation

Pages are stored as Markdown. The parser builds the block tree from
indentation, so every parsed tree is consistent by construction: no file
content can reference a missing block or carry a wrong parent pointer. The
checks below are therefore a defence of the in-memory model, run on every
page built from a file (load, reload and recovery) by
`validate_and_repair_page`. They cannot be triggered by editing a `.md` file;
tests exercise them with hand-built blocks.

The following invariants MUST be checked:

#### V1: Root Block Existence
**Rule:** Every block ID in `page.root_blocks` MUST have a corresponding entry in `blocks`.

**Violation:** If a root block ID is referenced but the block does not exist:
- Log a warning with page key and missing block ID
- Skip the missing block (remove from root_blocks list)
- Continue loading the rest of the page

**Rationale:** Missing root blocks cause navigation failures because `get_block()` returns `None`, breaking depth-first traversal.

#### V2: Child Block Existence
**Rule:** Every block ID in `block.children` MUST have a corresponding entry in `blocks`.

**Violation:** If a child block ID is referenced but the block does not exist:
- Log a warning with parent block ID and missing child ID
- Skip the missing child (remove from children list)
- Continue loading the rest of the block

**Rationale:** Missing children cause incomplete tree traversal and navigation issues.

#### V3: Circular Child References
**Rule:** The children of a block MUST NOT lead back to the block itself or to
one of its ancestors.

**Violation:** If a child edge closes a cycle:
- Log a warning with the parent and child block IDs
- Remove the offending edge from the parent's children list
- Continue loading

**Rationale:** Cycles cause endless traversal in navigation and rendering.

#### Not checked
Parent-child consistency (a child's `parent` pointer names the block that
lists it) and orphaned blocks (blocks unreachable from `root_blocks`) are not
checked: the Markdown parser sets both from the same indentation, so neither
can occur for a parsed page. `InconsistentParent` and `OrphanedBlock` exist in
`ValidationWarning` and its log format but are never produced.

---

## 3. Validation Implementation

### 3.1 Load-Time Validation

`validate_and_repair_page()` is called for each page built from a file:

```rust
pub fn validate_and_repair_page(page: &mut Page, blocks: &mut HashMap<BlockId, Block>) -> ValidationReport {
    let mut report = ValidationReport::new();

    // V1: Check root blocks exist
    page.root_blocks.retain(|&block_id| {
        if !blocks.contains_key(&block_id) {
            report.add_warning(ValidationWarning::MissingRootBlock {
                page_key: page.key.clone(),
                block_id,
            });
            false // Remove from root_blocks
        } else {
            true
        }
    });

    // V2: Check children exist
    for block in blocks.values_mut() {
        block.children.retain(|&child_id| {
            if !blocks.contains_key(&child_id) {
                report.add_warning(ValidationWarning::MissingChild {
                    parent_id: block.id,
                    child_id,
                });
                false // Remove from children
            } else {
                true
            }
        });
    }

    // V3: circular child references (see source)

    report
}
```

### 3.2 Validation Report

```rust
pub struct ValidationReport {
    warnings: Vec<ValidationWarning>,
}

pub enum ValidationWarning {
    MissingRootBlock { page_key: PageKey, block_id: BlockId },
    MissingChild { parent_id: BlockId, child_id: BlockId },
    CircularChildReference { parent_id: BlockId, child_id: BlockId },
    InconsistentParent { block_id: BlockId, expected: Option<BlockId>, actual: Option<BlockId> },
    OrphanedBlock { block_id: BlockId },
}
```

### 3.3 Logging

Validation warnings MUST be logged to the application log with:
- Timestamp
- Warning type
- Affected page/block IDs
- Suggested action (e.g., "Block removed from root_blocks")

---

## 4. Graceful Degradation in Navigation

### 4.1 Skip Missing Blocks in Traversal

Cursor navigation MUST never return the ID of a block that is missing from the
document. When a children list or a page's `root_blocks` names a missing block
where traversal looks for a target (first child, next sibling, next root,
first root of the next journal day), traversal:

1. logs a `NAVIGATION_ERROR` entry for the missing block (action `skipped`),
2. skips it and continues with the next entry of the same list, and
3. continues with the normal fallback (parent's next sibling, next day, or no
   target) when the list holds no further existing block.

Moving backwards (`deepest_last_descendant`, previous sibling or root) applies
the same rule, scanning from the end of the list.

When the block the cursor is on is itself missing, navigation has no position
to continue from: it returns no target and logs the block as before.

### 4.2 Rendering Already Handles Missing Blocks

The renderer already skips missing blocks correctly (see `renderer.rs:286-290`):

```rust
let block = if let Some(b) = self.document.get_block(&block_id) {
    b
} else {
    continue; // Skip missing block
};
```

**No changes needed for rendering.**

---

## 5. Acceptance Criteria

### AC1: Load-Time Validation
- [x] A page whose blocks reference missing root blocks or children (hand-built
  in memory, not reachable from a `.md` file) is repaired and reported
- [x] A circular child reference is removed and reported
- [x] The validation report is logged on load, reload, import and recovery

### AC2: Graceful Navigation
- [ ] Navigation commands skip missing blocks instead of failing
- [ ] Navigation errors are logged with block IDs
- [ ] User can continue navigating after encountering missing blocks

### AC3: No Crashes
- [ ] Application does not crash when loading corrupted data
- [ ] Application does not crash when navigating through corrupted data
- [ ] All validation warnings are logged, not silently ignored

---

## 6. Open Questions

1. **Should we auto-save repaired data?** (Deferred)
   - Pro: Prevents repeated warnings on every load
   - Con: May hide underlying bugs that cause corruption

2. **Should we validate on save?** (Deferred)
   - Pro: Prevents writing corrupted data
   - Con: Adds overhead to save operations

3. **How to handle orphaned blocks?** (Deferred)
   - Keep in memory? Delete? Move to special "orphaned" page?
