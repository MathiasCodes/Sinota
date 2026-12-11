# Spec 136: Table Editor Dialog

## 1. Overview

The table editor is a modal dialog for visually editing the **first Markdown pipe table**
in the currently selected block. It follows the established dialog architecture
(alongside `RenamePageDialog`, `WorkspaceSwitcher`, etc.) and provides a grid-based
editing experience without modifying the general Edit-mode raw-text approach.

When the dialog is closed with save, only the table segment (first table in the block)
is replaced in the block text. All other block content (text before/after the table,
any subsequent tables) is preserved unchanged. Blocks with two or more tables are
supported only for display; the editor always targets the first table.

The replacement is recorded as a single `TextEdit` transaction and is therefore
fully undo-able.

The dialog also snapshots the original block text at open time so save can
detect external block changes and avoid overwriting unrelated edits.

Dialog-local key hints are not rendered inside the overlay itself. While the
table editor is open, the normal application status bar becomes table-editor-aware
and shows the relevant bindings for Navigation mode or Cell-Edit mode.

---

## 2. Activation

- **Trigger:** `OpenTableEditor` command, default binding `Ctrl+K s` in Select mode
- **Precondition:** A block is selected and its text contains a valid Markdown pipe table
  as its first table segment (detected via `first_markdown_table_segment()`).
- **If precondition is not met on the normal registry/keymap route:** The command is
  unavailable. The `Ctrl+K` overlay hides its continuation when it has no available
  descendant; if the configured continuation is entered, dispatch emits the localized
  unavailable-command flash defined by `spec/50-command-model.md` §4.6. It does not
  open the dialog or change the document, selection, mode, transaction history, or alert.
- **Defensive direct execution:** `CommandExecutor::execute_open_table_editor` retains
  its inert no-data result for a stale or non-registry direct call with no selected block,
  missing block, or unparsable first table segment. This defensive guard is not normal-route
  availability feedback.
- **Edit mode:** The dialog cannot be opened from Edit mode. The `Ctrl+K s` binding has
  condition `mode = select`.

---

## 3. Available Width

When the runner dispatches `OpenTableEditor { available_width }`, it passes the
pixel-column width available to the table in the current viewport (the same value
used for table rendering in Select mode). The dialog uses this value as the maximum
total table width, applying the same `fit_column_widths` calculation as the renderer
so the user sees how the table will look after saving.

---

## 4. Dialog State Model

The dialog has two sub-modes:

### 4.1 Navigation Mode (`cell_editing = false`)

The cursor is on a cell. Structural operations and navigation are available.
All keys are mapped through the keymap system with `table_editor = active`.

### 4.2 Cell-Edit Mode (`cell_editing = true`)

The active cell is being edited inline. Printable characters, backspace, delete,
and cursor movement are directed to the cell buffer. This mode reuses the
shared single-line overlay text-input component defined in
`spec/20-editor-interaction.md` §11.4, including cursor-aware insert-at-cursor
editing plus `Home` / `End` jumps within the current cell. Tab confirms and
advances; Enter confirms and stays; Esc cancels (restores the cell's prior
content).

### 4.3 Open-Time Cell Normalization

If a parsed header or body cell contains one or more literal line breaks, the
dialog clips that cell to its first visual line and appends `…` when additional
lines were present. This clipping only affects the in-dialog working copy. If
the dialog is cancelled or the application exits before save, the original block
text remains untouched.

---

## 5. Keybindings

All Table Editor Navigation-mode command bindings use
`when = { table_editor = "active" }`. They are registered as regular commands in
the keymap system and are configurable via `keymap.toml`. Cell-Edit text-input
operations remain the explicitly hardcoded, non-registry inputs in §5.2.

### 5.1 Navigation Mode

| Default key       | Command ID                  | Action                                         |
|-------------------|-----------------------------|------------------------------------------------|
| `Up`              | `table_move_cursor_up`      | Move cursor one row up                         |
| `Down`            | `table_move_cursor_down`    | Move cursor one row down                       |
| `Left`            | `table_move_cursor_left`    | Move cursor one column left                    |
| `Right`           | `table_move_cursor_right`   | Move cursor one column right                   |
| `Tab`             | `table_next_cell`           | Next cell (wraps to next row; new row at end)  |
| `Shift+Tab`       | `table_prev_cell`           | Previous cell (wraps to previous row)          |
| `Enter`           | `table_enter_cell_edit`     | Start editing the active cell                  |
| `Esc`             | `table_close_editor`        | Save and close the dialog                      |
| `r`               | `table_insert_row_below`    | Insert empty row below active row              |
| `R`               | `table_insert_row_above`    | Insert empty row above active row              |
| `c`               | `table_insert_col_right`    | Insert empty column to the right               |
| `C`               | `table_insert_col_left`     | Insert empty column to the left                |
| `x`               | `table_delete_row`          | Delete active row (guard: ≥1 body row must remain) |
| `X`               | `table_delete_col`          | Delete active column (guard: ≥1 column must remain) |
| `Alt+Up`          | `table_move_row_up`         | Move active row one position up                |
| `Alt+Down`        | `table_move_row_down`       | Move active row one position down              |
| `Alt+Left`        | `table_move_col_left`       | Move active column one position left           |
| `Alt+Right`       | `table_move_col_right`      | Move active column one position right          |
| `Alt+a`           | `table_cycle_alignment`     | Cycle column alignment: None → Left → Center → Right → None |

The header row is navigable and editable like body rows.

### 5.2 Cell-Edit Mode

Cell-edit mode keys are **hardcoded** (not in the keymap system) because they are
standard text-input operations, not configurable commands:

| Key               | Action                                                   |
|-------------------|----------------------------------------------------------|
| Printable chars   | Insert at cursor position                                |
| `Backspace`       | Delete character before cursor                           |
| `Delete`          | Delete character after cursor                            |
| `Left` / `Right`  | Move cursor within cell                                  |
| `Home` / `End`    | Jump to start / end of current cell                      |
| `Tab`             | Confirm cell edit and advance to next cell               |
| `Enter`           | Confirm cell edit, return to Navigation mode             |
| `Esc`             | Cancel cell edit, restore prior cell content             |

---

## 6. Rendering

The dialog renders as a modal overlay centered in the terminal.

### 6.1 Layout

```
┌─ Table Editor ─────────────────────────────────────────┐
│  Col A         Col B         Col C                      │
│ ─────────────────────────────────────────────────────   │
│  cell (1,1)    cell (1,2)    cell (1,3)                 │
│ [cell (2,1)]   cell (2,2)    cell (2,3)   ← active row  │
│  cell (3,1)    cell (3,2)    cell (3,3)                 │
└────────────────────────────────────────────────────────┘
```

### 6.2 Column Widths

Column widths are computed from `available_width` using the same `fit_column_widths`
logic and effective active table visual configuration as the Select-mode table
renderer. The initial result is calculated when the dialog opens and stored in
`TableEditorState`; it is recomputed after structural operations or confirmed
cell edits that can change preferred widths. Cell content that exceeds the
computed column width is truncated with `…` in the display (the full content is
preserved in the buffer).

### 6.3 Active Cell

The active cell is highlighted with the same theme-driven cursor / focus palette
used elsewhere in the application rather than a table-editor-specific hardcoded
color pair. In Cell-Edit mode the cell additionally shows a blinking cursor at
the edit position.

### 6.4 Header Row

The header row is rendered with bold text and/or an accent color (same as the
Select-mode table renderer). It is navigable and editable like body rows.

### 6.5 Visible Body Viewport

If the table body is taller than the available dialog height, the header row and
delimiter remain visible while the body rows scroll vertically. Cursor movement,
`Tab` / `Shift+Tab` wrapping, row insertion, row deletion, and row reordering
must keep the active row visible automatically.

### 6.6 Status Bar Hints

The dialog does **not** render its own shortcut footer. Instead, the main
status bar displays the relevant table-editor bindings while the dialog is open:

- Navigation mode shows the highest-value structural/navigation bindings.
- Cell-Edit mode shows only `Enter=Confirm` and `Esc=Cancel`.
- Global hints that are not executable inside the table editor are suppressed.

---

## 7. Save and Close Semantics

### 7.1 Saving (`table_close_editor` / `Esc` in Navigation mode)

1. Serialize the in-memory table state back to aligned Markdown:
   - Pad all cells in each column to the maximum cell width in that column.
   - Preserve alignment markers in the delimiter row.
   - Escape `|` characters inside cell content as `\|`.
2. Replace the first table segment byte range in the block text with the serialized
   Markdown via `Command::ConfirmTableEdit { block_id, byte_range, new_table_markdown }`.
3. This produces a single `TextEdit` transaction — one undo step restores the
   original block text.

Before dispatching `ConfirmTableEdit`, the runner compares the block's current
full text with the original block snapshot captured when the dialog opened. If
they differ, save is aborted, the dialog stays open, and a flash message informs
the user that the block changed externally.

### 7.2 Cancelling

If the user closes their terminal or the application exits during an open dialog,
no replacement is performed. There is no explicit "cancel and discard" key in
Navigation mode — `Esc` always saves. (Granular undo is available after closing.)

### 7.3 Guard Conditions

- **Delete row:** At least one body row must remain after the deletion. Attempting to
  delete the last body row is a no-op (optionally shown as a flash message).
- **Delete column:** At least one column must remain. Attempting to delete the last
  column is a no-op.

---

## 8. Multi-Table Blocks

If a block contains two or more Markdown pipe tables, the dialog opens on the
**first** table only. The byte range covers only that table's text. Content between
or after tables is untouched. There is no UI indication that subsequent tables exist;
this is an acknowledged limitation of v1.

---

## 9. BindingCondition Extension

The keymap system gains a new condition dimension:

```toml
# keymap.toml example
[commands.table_insert_row_below]
keys = ["r"]
when = { mode = ["select", "edit"], table_editor = "active" }
```

```rust
pub enum TableEditorCondition {
    Any,      // default — matches regardless of dialog state
    Active,   // matches only when the table editor dialog is open
    Inactive, // matches only when the dialog is closed
}
```

Navigation-mode bindings use `table_editor = "active"`.
All existing bindings default to `table_editor = "any"` and are unaffected.
The dispatcher extracts the dialog-open state from the runner and passes
`in_table_editor: bool` to `keymap.map()`.

`Any` overlaps both `Active` and `Inactive` for conflict validation, while
`Active` and `Inactive` are disjoint. The condition only narrows a registry
entry's inherent availability; it cannot make a Table Editor command executable
while the editor is closed. Unsupported values or shapes reject that command's
user entry.

---

## 10. Commands

| Command ID                  | Enum Variant                  | Mutates doc? | Notes                           |
|-----------------------------|-------------------------------|--------------|---------------------------------|
| `open_table_editor`         | `OpenTableEditor { available_width }` | No  | Core; triggers dialog open      |
| `confirm_table_edit`        | `ConfirmTableEdit { block_id, byte_range, new_table_markdown }` | Yes | Core; segment replacement |
| `table_move_cursor_up`      | `TableMoveCursorUp`           | No           | UI state only                   |
| `table_move_cursor_down`    | `TableMoveCursorDown`         | No           | UI state only                   |
| `table_move_cursor_left`    | `TableMoveCursorLeft`         | No           | UI state only                   |
| `table_move_cursor_right`   | `TableMoveCursorRight`        | No           | UI state only                   |
| `table_next_cell`           | `TableNextCell`               | No           | UI state only                   |
| `table_prev_cell`           | `TablePrevCell`               | No           | UI state only                   |
| `table_enter_cell_edit`     | `TableEnterCellEdit`          | No           | UI state only                   |
| `table_close_editor`        | `TableCloseEditor`            | Yes (via ConfirmTableEdit) | Triggers save + close |
| `table_insert_row_below`    | `TableInsertRowBelow`         | No           | UI state only                   |
| `table_insert_row_above`    | `TableInsertRowAbove`         | No           | UI state only                   |
| `table_insert_col_right`    | `TableInsertColRight`         | No           | UI state only                   |
| `table_insert_col_left`     | `TableInsertColLeft`          | No           | UI state only                   |
| `table_delete_row`          | `TableDeleteRow`              | No           | UI state only (guard applies)   |
| `table_delete_col`          | `TableDeleteCol`              | No           | UI state only (guard applies)   |
| `table_move_row_up`         | `TableMoveRowUp`              | No           | UI state only                   |
| `table_move_row_down`       | `TableMoveRowDown`            | No           | UI state only                   |
| `table_move_col_left`       | `TableMoveColLeft`            | No           | UI state only                   |
| `table_move_col_right`      | `TableMoveColRight`           | No           | UI state only                   |
| `table_cycle_alignment`     | `TableCycleAlignment`         | No           | UI state only                   |

"UI state only" commands modify `TableEditorState` in the runner and do not reach
the core `CommandExecutor`. Only `OpenTableEditor` and `ConfirmTableEdit` are
dispatched to the core executor.
