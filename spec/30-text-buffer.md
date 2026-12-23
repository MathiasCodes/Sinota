# Text Buffer & Editing Model

## Depends on
- `20-editor-interaction.md`

## 1. Goals & Non-Goals

### Goals
- Enable fast, predictable text editing in a TUI editor
- Support grapheme-aware cursor movement
- Allow cheap splits/merges of blocks
- Provide undo/redo with clear transactional boundaries
- Scale to large notes (10k+ blocks, long journals)

### Non-Goals
- IME composition
- Collaborative editing
- CRDT / multi-writer concurrency

---

## 2. Core Design Decision

### 2.1 Buffer Model: Rope (Selected)

The editor SHALL use a **Rope-based text buffer** per block.

#### Rationale
- Efficient insert/delete in middle of text
- Cheap split and merge operations (critical for Enter/Backspace semantics)
- Stable performance for large blocks
- Well-understood behavior in editors

Piece Table was considered but rejected because:
- Slightly more complex undo semantics
- Less intuitive block-splitting behavior

---

## 3. Text Addressing Model

### 3.1 Internal Indexing
- Rope indexes are stored as **byte offsets**
- Cursor movement operates on **grapheme clusters**
- A mapping layer converts:
  - grapheme index ↔ byte offset

### 3.2 Cursor Position Contract
The cursor MUST satisfy:
- Always point to a valid grapheme boundary
- Never point into the middle of a UTF-8 sequence
- preferred_visual_x is independent of buffer index

---

## 4. Grapheme Handling

- Unicode grapheme segmentation per UAX #29
- Recommended crate: unicode-segmentation
- Wide characters (CJK, emoji) must report display width
- Recommended crate: unicode-width

Fallback behavior:
- If width calculation fails, treat grapheme width as 1

---

## 5. Block-Level Operations

### 5.1 Split Block (Enter)

Operation:
- Input: (block_id, cursor_offset)
- Output:
  - Original block keeps left rope segment
  - New block created with right rope segment

Constraints:
- No reallocation of text data if possible
- Cursor moves to start of new block

### 5.2 Merge Blocks (Backspace)

Operation:
- Input: (prev_block, current_block)
- Output:
  - One block containing concatenated ropes
  - Removed block id invalidated

Cursor:
- Positioned at merge boundary

---

## 6. Undo / Redo Model

### 6.1 Transactional Editing

All edits MUST occur inside a **Transaction**.

Transaction examples:
- Insert character
- Delete character
- Split block
- Merge blocks
- Indent / Outdent

### 6.2 Undo Stack

- Undo stack contains transactions
- Redo stack cleared on new transaction
- Transactions are atomic
- Undo and Redo act on the blocks of the transaction, wherever the cursor is
  (`50-command-model.md` §4.2)

Grouping rule:
- Sequential character inserts in the same block MAY be coalesced
- Structural edits (split/merge/indent) MUST be isolated

---

## 7. Performance Constraints

### 7.1 Complexity Targets
- Insert/delete: O(log n)
- Split/merge: O(1) to O(log n)
- Cursor movement: O(1) amortized

### 7.2 Memory Constraints
- Rope nodes should be reused where possible
- Avoid full-string copies

---

## 8. Acceptance Tests

### B1 – Grapheme Safety
Given:
- Text contains emoji or combining characters
When:
- Cursor moves left/right
Then:
- Cursor never lands inside UTF-8 sequence

### B2 – Split Does Not Copy Entire Buffer
Given:
- Large block (10k chars)
When:
- Split block
Then:
- Operation completes within performance budget

### B3 – Undo Split
Given:
- Block split via Enter
When:
- Undo
Then:
- Original block restored exactly

When:
- Redo
Then:
- The created block has its former ID, block type and text again, and the ID kind
  (temporary or permanent) and collapsed state it had before the Undo. A line
  created in the page frontmatter stays a property line

### B4 – Undo Merge
Given:
- Two blocks merged
When:
- Undo
Then:
- Blocks restored with correct cursor position
- The removed block has its former ID, ID kind (temporary or permanent), block
  type, collapsed state and children again

### B5 – Redo Restores Text Wherever The Cursor Is
Given:
- Text was typed or deleted in a block
When:
- The cursor moves to another block, then Undo and Redo
Then:
- Undo restores the text before the edit, Redo the text after it
- The text of the other block does not change, and no blocks are merged

Given:
- `a` was typed, then removed with Backspace
When:
- Undo twice, then Redo twice
Then:
- The text is the same as after the Backspace

---

## 9. Open Questions (Explicitly Deferred)

- Hard line break normalization
- Block-local undo vs global undo
- Snapshot vs command-based undo storage

---

## End of Spec
