# Block Excerpt View

## Depends on
  - `spec/10-core-architecture.md` (Document model, ViewMode, block ownership)
  - `spec/20-editor-interaction.md` (Editor modes, navigation, editing semantics)
  - `spec/40-rendering-pipeline.md` (Visual rows, viewport rendering)
  - `spec/50-command-model.md` (Command enum, keymap)
  - `spec/67-navigation-history.md` (NavigateBack/Forward)
  - `spec/75-backlinks-ui.md` (Backlinks section — suppressed in excerpt)

---

## 1. Goals & Non-Goals

### 1.1 Goals
- Allow the user to open any block (with or without children) in a focused excerpt view
- Display only the selected block and its subtree, with normalised indentation
- Support full interactive editing — all changes write directly to the source document
- Integrate with navigation history so the user can return to the source view
- Suppress backlinks and page properties in the excerpt view
- Support page-local search scoped to the excerpt subtree

### 1.2 Non-Goals
- Nested excerpts (opening an excerpt from within an excerpt); excluding them
  keeps navigation history simple and avoids confusing deep excerpt chains
- Excerpt of multiple non-contiguous blocks
- Excerpt across page boundaries
- Persisted excerpt state (excerpt is a transient view — see §4.6)
- Excerpt-specific undo/redo boundaries (undo/redo operates on the source document as usual)

---

## 2. Terminology

### 2.1 Excerpt Root Block
The block selected when the user opens the excerpt view. This block and its
entire subtree form the excerpt content.

### 2.2 Source Page
The page that owns the excerpt root block in the document model. Determined
via `Document::find_page_of_block()`, not by which view the user was in when
they opened the excerpt.

### 2.3 Excerpt View
A transient, virtual view mode that presents a subset of a page's blocks.
The excerpt view operates directly on the source document — there is no
copy or shadow buffer.

---

## 3. Architecture

### 3.1 ViewMode Variant

A new variant is added to `ViewMode`:

```rust
ViewMode::BlockExcerpt {
    /// The page that owns the excerpt root block.
    source_page: PageKey,
    /// The block that forms the root of the excerpt.
    root_block_id: BlockId,
}
```

**Rationale:** A dedicated `ViewMode` variant was chosen over a modifier
on `SinglePage` because Sinota treats each distinct viewing context as a
first-class variant (TasksOverview, NamespaceTarget, TagTarget, etc.). An
excerpt replaces the page content rather than augmenting it, which is a
different semantic from the backlinks virtual section. A modifier would mix
two conceptual states and make navigation, search, and rendering conditionally
complex within `SinglePage`.

### 3.2 ViewTarget Variant

A corresponding variant is added to `ViewTarget`:

```rust
ViewTarget::BlockExcerpt {
    source_page: PageKey,
    root_block_id: BlockId,
}
```

### 3.3 No Nesting

Opening an excerpt from within an active excerpt view is not supported.

- The `OpenBlockExcerpt` command is **not available** in `BlockExcerpt` mode.
- It does not appear in the Command List (F1) or the status bar when the
  current view is `BlockExcerpt`.
- The same unavailability applies to view modes where excerpts are not
  supported: `TasksOverview`, `NamespaceTarget`, `TagTarget`,
  `PropertyKeyTarget`, `PropertyValueTarget`. In those views,
  `OpenBlockExcerpt` is not listed in the Command List or status bar.

---

## 4. Opening an Excerpt

### 4.1 Command

A new command is added:

```
OpenBlockExcerpt
```

### 4.2 Default Keybinding

```
Ctrl+K e -> OpenBlockExcerpt (Edit or Select, SinglePage and JournalStream)
```

- In **Edit mode**: the command first transitions to Select mode (same as Esc),
  keeping the current block selected, then opens the excerpt for that block.
- In **Select mode**: opens the excerpt for the currently selected block.
- In **None-selected** state: no-op success.
- In **BlockExcerpt** view mode: command is unavailable (see §3.3).
- In **TasksOverview**, **NamespaceTarget**, **TagTarget**,
  **PropertyKeyTarget**, **PropertyValueTarget**: command is unavailable
  (see §3.3).

### 4.3 Source Page Resolution

The source page is determined by looking up the block's owning page in the
document model, regardless of the current view mode. This means:

- On a **SinglePage**: the source page is that page.
- In **JournalStream** on a content block: the source page is the journal day
  page that owns the block.
- In **JournalStream** on a backlink block: the source page is the page that
  actually owns the block (the backlink's source page), not the journal day.

### 4.4 Navigation History

Before switching to `BlockExcerpt` mode, the current view state is pushed to
navigation history (same as any other view-target switch). This enables
`NavigateBack` (`Ctrl+K Left`, with permanent `Alt+Left` alias) to return to the
previous view.

### 4.5 Initial Editor State

On opening the excerpt view:

- Mode is set to **Select mode** with the excerpt root block selected.
- Scroll position starts at the top (offset 0).

### 4.6 Transient State

The excerpt view is **not persisted** across application sessions. If the
user quits Sinota while an excerpt view is open, the next startup falls back
to the source page (not the excerpt). The view-state serialisation in
`spec/90-application-lifecycle.md` maps `BlockExcerpt` to its `source_page`
for restart purposes.

---

## 5. Rendering

### 5.1 Block Collection

The excerpt view collects blocks starting from `root_block_id`:

1. The root block itself.
2. All descendants via depth-first traversal (respecting collapse state).

This is a subset of the source page's blocks. No page header is rendered.
No backlinks section is rendered.

### 5.2 Indentation Normalisation

The excerpt root block is rendered at **indentation level 0**, regardless of
its actual depth on the source page. All descendant blocks are rendered
relative to this normalised root:

- If the root block is at depth 3 on the source page and a child is at
  depth 4, the child renders at depth 1 in the excerpt.
- The document model is **not modified** — normalisation is purely visual,
  applied at render time.

### 5.3 Page Properties

No page properties (frontmatter) are shown in the excerpt view.
`GoToPageProperty` (`Ctrl+K p` by default) is unavailable in excerpt view.

### 5.4 Backlinks

No backlinks section is rendered. The backlinks collection step is skipped
entirely for `BlockExcerpt` mode.

---

## 6. Status Bar / Title Display

### 6.1 Title Format

The second status-bar line displays the excerpt title:

```
<Source Page Display Name> — Excerpt
```

Where `<Source Page Display Name>` is the `display_name` of the source page
(the page that owns the excerpt root block).

Examples:
- Normal page: `Project Plan — Excerpt`
- Journal page: `2026-04-27 — Excerpt`

### 6.2 Additional Status Bar Information

The same information line may additionally show the following low-priority
page metadata when width permits:
- Character count of the excerpt root block (or total across visible blocks)
- No backlink count (backlinks are suppressed)

---

## 7. Editing Behaviour

### 7.1 Full Interactivity

All editing commands work normally in excerpt view:

- **Text editing:** InsertText, DeleteBackward, DeleteForward, word-delete,
  hard line breaks — all operate on the source document directly.
- **Structural:** SplitBlock, IndentBlock, OutdentBlock, MoveBlockUp/Down —
  all modify the source document's block structure.
- **Task status:** CycleTaskStatus works on the focused/selected block.
- **Collapse/Expand:** ToggleBlockCollapse, CollapseBlock, ExpandBlock work
  normally.

### 7.2 Indentation Constraints

Because the excerpt root block renders at normalised level 0:

- **OutdentBlock** on the root block is a **no-op** (it is already at visual
  level 0 in the excerpt). On the source page, the root block retains its
  original indentation.
- **OutdentBlock** on children works normally, bounded by the normalised
  visual hierarchy.
- **IndentBlock** works normally for all blocks.

### 7.3 Boundary-Preserving Block Creation

Enter/SplitBlock must preserve the excerpt boundary. The excerpt view is
defined as the excerpt root block and its descendants only; editing commands
must not create a sibling of the excerpt root while the user is in
`BlockExcerpt` mode.

When the current block is the excerpt root:

- Enter/SplitBlock at the **end** of the root creates a first child of the
  root, even when the root currently has no children. The cursor moves to the
  new child.
- Enter/SplitBlock at the **start** of the root is a no-op.
- Enter/SplitBlock in the **middle** of the root is a no-op.
- Inserting a template on the root adds its blocks as the last children of
  the root and never replaces the root (`spec/179-block-templates.md` §4.3).

When the current block is a descendant of the excerpt root, normal SplitBlock
semantics apply as long as the resulting block remains inside the excerpt
subtree. This allows normal sibling creation among descendants without
escaping the root boundary.

If normal empty-block Enter semantics would outdent a direct child of the
excerpt root into a root sibling, the command is a no-op instead.

### 7.4 Undo/Redo

Undo and redo operate on the source document's transaction stack as usual.
There is no excerpt-specific undo boundary. An undo may affect blocks outside
the excerpt subtree if the transaction scope includes them.

### 7.5 Auto-Save

Auto-save continues to work normally. Changes in the excerpt view are saved
to the source page's file via the same persistence pipeline.

---

## 8. Navigation

### 8.1 Block Navigation

Up/Down, Home/End, Ctrl+Home/Ctrl+End, PageUp/PageDown navigate within the
excerpt's block set:

- **Up/Down (Edit mode):** visual-line navigation within the excerpt blocks.
- **Up/Down (Select mode):** blockwise navigation within the excerpt blocks.
- **Home/End (Select mode):** container-local jump. The "container" for an
  excerpt is the excerpt itself (root block to last descendant).
- **Ctrl+Home/Ctrl+End (Edit mode):** jump to first/last block of the excerpt.

Navigation does **not** escape the excerpt view. At the top/bottom boundary
of the excerpt blocks, further Up/Down is a no-op. The same holds for extending the
selection with Shift+Up/Down (`20-editor-interaction.md` §11.2).

### 8.2 Returning to Source

`NavigateBack` (`Ctrl+K Left`, with permanent `Alt+Left` alias) pops the
navigation history and returns to the source view (SinglePage or JournalStream)
with its stored ViewState.

There is no dedicated "close excerpt" command — NavigateBack is sufficient.

### 8.3 Link Following

`FollowLink`, `OpenFirstLink`, `OpenLinkAtIndex` work normally. If a link
points to another page, the excerpt closes and the target page opens (with
navigation history preserved). If a link points to a block on the same source
page, behaviour follows existing link-follow semantics.

### 8.4 Actionable Target Semantics

A selected block in Block Excerpt is ordinary editable content, not a virtual or
source-backed result row. `OpenActionableTarget` and
`OpenActionableTargetInReferencePane` are silent successful no-ops for that
Select-mode block. Indexed-link commands remain explicit, and in Edit mode
`OpenActionableTarget` continues to open the link exactly under the cursor.

---

## 9. Page Search (Ctrl+F)

### 9.1 Availability

Page search (`OpenPageSearch`) is available in `BlockExcerpt` mode.

### 9.2 Search Scope

Search is scoped to the excerpt subtree only:

- Blocks collected for search: the root block and all its descendants
  (same set as rendered).
- Backlink blocks are **not** included (backlinks are suppressed).

### 9.3 Behaviour

All other search behaviour follows the `SinglePage` search spec:
- Case-insensitive substring matching
- Active match tracking with `FindNextMatch`/`FindPreviousMatch`
- Collapsed ancestors are expanded when a match is activated
- Viewport scrolls to reveal the active match

---

## 10. Excerpt Root Block Deletion

### 10.1 External Deletion

If the excerpt root block is deleted externally (file reload, external editor),
the excerpt view detects that the root block no longer exists in the document:

1. An **Alert Box warning** is shown: a localised message indicating that the
   excerpt source block was deleted.
2. The excerpt view is **closed**.
3. Navigation falls back to the source page via `NavigateBack`. If the source
   page also no longer exists, the fallback follows existing view-state
   restoration rules (nearest valid target).

### 10.2 Self-Deletion

The user **cannot delete** the excerpt root block. `DeleteSelectionSubtree`
on the excerpt root block behaves the same as on the last remaining root
block of a page: the block's content (text and children) is removed, but
the block itself remains as an empty root block. No warning is displayed.

Specifically:
- All children of the root block are deleted from the source document.
- The root block's text is cleared to an empty string.
- The root block remains in the excerpt view as an empty, editable block.
- The user stays in the excerpt view (no automatic close or navigation).
- Undo restores the text and the children, Redo removes them again, also if the root
  block had no children.

---

## 11. Acceptance Criteria

- **EX-01:** `Ctrl+K e` on a selected block with children opens the excerpt view
  showing the root block and all descendants.
- **EX-02:** `Ctrl+K e` on a leaf block opens the excerpt view showing only that
  one block.
- **EX-03:** The status bar shows `"<Page Name> — Excerpt"`.
- **EX-04:** No backlinks section is rendered in excerpt view.
- **EX-05:** No page properties are shown in excerpt view.
- **EX-06:** The excerpt root block renders at indentation level 0; children
  render at their relative depth.
- **EX-07:** Text edits in the excerpt view modify the source document directly
  and are persisted on auto-save.
- **EX-08:** `Alt+Left` (NavigateBack) returns to the source view with restored
  ViewState.
- **EX-09:** `OpenBlockExcerpt` is not available (not listed in Command List
  or status bar) when the current view is `BlockExcerpt`.
- **EX-10:** `OpenBlockExcerpt` is not available in TasksOverview,
  NamespaceTarget, TagTarget, PropertyKeyTarget, PropertyValueTarget.
- **EX-11:** Ctrl+F opens page search scoped to the excerpt subtree.
- **EX-12:** External deletion of the excerpt root block shows a warning and
  closes the excerpt view.
- **EX-12a:** `DeleteSelectionSubtree` on the excerpt root block clears its
  content and children but keeps an empty root block; no warning is shown.
- **EX-12b:** Quitting Sinota while an excerpt is open and restarting falls
  back to the source page, not the excerpt.
- **EX-13:** Undo/redo in excerpt view operates on the source document
  transaction stack.
- **EX-14:** In JournalStream, opening an excerpt from a backlink block shows
  the owning page's name in the title, not the journal day's name.
- **EX-15:** OutdentBlock on the excerpt root block is a no-op.
- **EX-16:** SplitBlock on the excerpt root never creates a root sibling:
  at the end it creates a first child; at the start or in the middle it is a
  no-op.

---

## 12. Spec Cross-References

The feature is integrated with:

- **`spec/20-editor-interaction.md`** — Add `BlockExcerpt` to §1.7 ViewTarget,
  document excerpt-specific navigation and editing rules.
- **`spec/50-command-model.md`** — `OpenBlockExcerpt` command and `Ctrl+K e`
  standard binding.
- **`spec/40-rendering-pipeline.md`** — Document indentation normalisation
  for excerpt rendering.
- **`spec/67-navigation-history.md`** — Mention `BlockExcerpt` as a history
  target.
