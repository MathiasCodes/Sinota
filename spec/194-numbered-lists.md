# Numbered Lists

Status: Specified; implementation in Initiative 194.

## Depends on

- `spec/16-configuration-structure.md` (`standard_bullet`, `collapsed_bullet`)
- `spec/20-editor-interaction.md` §4.1, §4.3, §4.4 (Enter, Delete, Backspace)
- `spec/40-rendering-pipeline.md` §4.2, §4.8, §17 (wrapping, bullets, mouse
  coordinate mapping)
- `spec/50-command-model.md` (commands, transactions)
- `spec/60-content-formatting.md` §3 (block recognition), §3.4B (callouts)
- `spec/95-persistence.md` §3.1, §5.2 (property lines, frontmatter)

## 1. Goals and Non-Goals

### Goals

- The user marks a list as numbered once; Sinota shows each item's position as
  its number instead of a bullet.
- Numbers stay correct on every structural change, because they are derived
  while rendering and never stored.

### Non-Goals

- Outline numbering (`2.1`) or alternating styles (`1.` / `a.` / `i.`). They
  may be added later as further values of `list::`.
- Reading `1. ` lines in a file as blocks, or writing them. A `1. ` line stays
  a continuation line (`spec/95-persistence.md` §8.4).
- Copying as `1.` Markdown for other applications.
- A configurable number format, start value or colour.

## 2. Storage and Recognition

```markdown
- Einkaufsliste
  list:: numbered
    - Milch
    - Brot
```

- **Owner:** The children of a block form one list, owned by that block. The
  root content blocks of a page form one list, owned by the page.
- **Numbering line of a block:** a property line (`spec/95-persistence.md`
  §3.1) with the key `list` and the trimmed value `numbered`, both compared
  case-insensitively. As a property line it is a continuation line outside an
  open fenced snippet; the first line of a block never counts.
- **Numbering line of a page:** a frontmatter property line with the same key
  and value.
- If an owner has several property lines with the key `list`, the last one
  decides. Any other value has no effect.
- A list is **numbered** when its owner has an effective numbering line.
- The line is ordinary text, not block metadata: it is saved verbatim at its
  position, can be typed, edited and searched, and changes neither the file
  format nor `format_version`.

> **Rationale:** A new reserved metadata key would change the meaning of
> existing native v1 text (`docs/markdown-format.md` §1). A property on every
> single item, as in Logseq, was rejected in favour of one line per list.

## 3. Numbers

- The number of an item is its 1-based position among the content blocks of
  its list in document order. Frontmatter lines are not counted.
- Collapsed state, search and the current view do not change the number.
- Numbering covers one level. Children of an item have bullets unless the item
  itself has a numbering line; each numbered level counts from 1.

## 4. Rendering

### 4.1 Prefix

```
 9. Neunter Eintrag
10▶ Zehnter Eintrag (eingeklappt)
11. Elfter Eintrag
```

- An item shows its number followed by `. ` in place of
  `visual.standard_bullet`. A collapsed item shows its number followed by
  `visual.collapsed_bullet` in place of `. `.
- The number is right-aligned to the width of the list's highest number. The
  marker after it is padded on the right to the wider of `. ` and
  `visual.collapsed_bullet`. All items of one list therefore have the same
  prefix width, and collapsing an item does not move its text.
- The prefix uses the style of the bullet it replaces. It appears on the first
  visual row of the block; further rows are blank for the prefix width.
- All kinds of content block are numbered, including headings, tasks, code,
  tables, query blocks, callouts and horizontal rules, which have no bullet
  otherwise. The bar or frame of a callout follows the
  prefix (`spec/60-content-formatting.md` §3.4B).
- The focused block keeps its number while it is edited.
- Child blocks keep the ordinary indentation of `visual.indent_width` per
  level, whatever the width of their parent's prefix.

### 4.2 Wrapping and Coordinates

- The text of an item wraps narrower by the number of columns by which its
  prefix is wider than `visual.standard_bullet`.
- Rendering, vertical cursor movement and mouse mapping use the same prefix
  width and wrap width.
- When a change to the list alters its prefix width, for example from 9 to 10
  items or by adding the numbering line, all items are rewrapped, although
  their own text has not changed.

### 4.3 Visibility of the Numbering Line

- A non-focused block does not show its effective numbering line. The other
  lines render, and block kinds (heading, quote, horizontal rule, table, code,
  query) are recognised, as if the line were absent. A `list::` line without
  effect stays visible.
- The block being edited shows its raw text including the line.
- Frontmatter numbering lines are shown or hidden like every other page
  property; journal pages show none.
- Clicks on a non-focused block map to correct raw offsets even when the
  hidden line lies between visible lines.

### 4.4 Views

A block shows the number of its position in the source page wherever it is
rendered as a document block: single page, Journal Stream, backlinks sections,
tag, property and namespace overviews, block excerpt view (including the excerpt
root) and both Split View panes.

In the task cockpit, task rows keep their bullet, because tasks from different
lists are collected there, and hide an effective numbering line. Child rows
show numbers as on ordinary pages (`spec/180-task-cockpit.md` §3.5).

Query results, Quick Open and block references are unchanged.

## 5. Command

`ToggleNumberedList` ("Toggle Numbered List" / "Nummerierte Liste
umschalten") has no default key binding. It is offered in the Command List and
can be bound in `keymap.toml` (`spec/15-configuration.md` §3.7).

- **Target:** the list that contains the edited or selected block, so the
  owner is the parent block, or the page for a root block.
- **Switching on** appends the line `list:: numbered` to the owner. In a block
  it becomes the last line, or is placed before an unclosed fenced snippet. On
  a page it becomes the last frontmatter line. If the owner has `list::` lines
  with another value, they stay; the new line decides because it is last. An
  existing `list::` line behind an unclosed fence is not a property line. If the
  unclosed snippet opens in the block's first line, no position is effective and
  the owner stays unchanged.
- **Switching off** removes every numbering line of the owner, so an earlier
  one cannot take effect again. `list::` lines with other values stay.
- **Several selected blocks:** the first selected block decides whether
  numbering is switched on or off; the result applies to every distinct owner
  of the selected blocks.
- Mode, cursor and selection stay unchanged.
- Each invocation is one transaction. Undo and Redo restore the text of all
  changed owners and the frontmatter.
- **Availability:** Edit and Select mode on a content block in single page,
  Journal Stream and block excerpt view. Not available on frontmatter lines,
  backlinks, in the task cockpit or in other virtual views; a selection that
  contains a frontmatter line counts as one. On the root of a block excerpt it is
  a no-op, because the owner lies outside the excerpt; in a selection of several
  blocks the root and blocks outside the excerpt are skipped.

## 6. Editing the Owner

The numbering line stays with the block that owns the list. These rules apply
when the block has an effective numbering line that is its last line:

- **Entering the block:** where a command enters Edit mode or moves the cursor
  from another block to the end of this block's text, the cursor is placed at the
  end of the text before that line, for example Enter in Select mode, Left from
  the first child or opening a task from the cockpit. Vertical movement, clicks
  and movement inside the block reach the line as usual.
- **Task properties:** setting a due date or priority and starting time tracking
  insert their line before the numbering line, so it stays last.
- **Enter** with the cursor before that line splits the text as if the line
  were absent; the line stays at the end of the upper block. Enter at the end
  of `Einkaufsliste` therefore behaves like Enter at the end of a block and
  creates a new first child (`spec/20-editor-interaction.md` §4.1).
- **Merging** a following block into it (Delete, Backspace and their word
  variants, `spec/20-editor-interaction.md` §4.3, §4.4) inserts the merged text
  before the line, at the end of the preceding text. The cursor moves to that
  merge point. Delete and Ctrl+Delete with the cursor at the end of the
  preceding text act as at the end of the block, so they merge instead of
  joining the line to the text. As everywhere, Ctrl+Delete merges only the next
  block on the same level, not the first child
  (`spec/20-editor-interaction.md` §4.3.1).
- **Merging a block with its own trailing numbering line** into such a block
  drops the merged block's line, because the list already has one.
- **Ctrl+Delete** with the cursor inside the preceding text deletes at most up to
  the end of that text; it never reaches the line break or the line.

If the merged text or a split leaves a code fence open before the line, the line
is part of the snippet and has no effect (§2). Undo restores the previous state.

In every other position the line behaves like ordinary text.

## 7. Acceptance Criteria

- **NL-1** A block with `list:: numbered` shows its children as `1.`, `2.`, …
  in document order; grandchildren keep bullets.
- **NL-2** Frontmatter `list:: numbered` numbers the root blocks of the page,
  and frontmatter lines are not counted.
- **NL-3** Inserting, deleting, moving, indenting and outdenting blocks
  renumbers the list on the next render without changing any stored text for
  the numbering.
- **NL-4** Lists of 9, 10 and 100 items align as in §4.1; a collapsed item
  shows `<n>▶ ` and its text column does not move.
- **NL-5** Going from 9 to 10 items and back rewraps all items; cursor movement,
  selection and clicks match the rendered rows, also for wide Unicode text and
  for callouts.
- **NL-6** The effective numbering line is hidden in non-focused blocks and
  shown while editing; clicks around the hidden line map to correct offsets;
  a heading, quote, horizontal rule or table with the line renders as without
  it.
- **NL-7** `list:: other`, `list:: numbered` as a block's first line and the
  line inside a fenced snippet have no effect and stay visible.
- **NL-8** `ToggleNumberedList` follows §5 for a child, a root block, several
  selected blocks and an unclosed fence; Undo and Redo restore text and
  display.
- **NL-9** Enter and merging follow §6; Undo restores the previous state.
- **NL-10** Journal Stream, backlinks, block excerpt and Split View show source
  numbers; cockpit task rows keep bullets while their child rows show numbers.
- **NL-11** Saving and reloading preserves the line verbatim; existing native
  v1 fixtures are unchanged.
