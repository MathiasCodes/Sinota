# Initiative 194 — Numbered Lists

Version: `0.194.0-initiative` · Started: 2026-12-22 · Start commit: 94d3e0a

Branch: `feature/init-194-numbered-lists`

## Goal

The user marks a list of blocks as numbered with `list:: numbered`. Its items
show `1.`, `2.`, … instead of bullets, and the numbers follow every structural
change. A command switches numbering on and off.

## Specs

- `spec/194-numbered-lists.md` (new)
- Adjusted: `spec/20-editor-interaction.md` §4.1, §4.9a;
  `spec/40-rendering-pipeline.md` §4.8; `spec/60-content-formatting.md` §10;
  `spec/95-persistence.md` §3.3; `spec/180-task-cockpit.md` §3.4;
  `docs/markdown-format.md` §5, §6
- Relied on: `spec/60-content-formatting.md` §3.4B (callout bar and frame),
  `spec/144-block-excerpt-view.md` §7

## Tasks

| Task | Risk | Status | Commit |
|---|---|---|---|
| 194A One source for the block prefix | risky | done | see Git log |
| 194B Numbered rendering | risky | done | see Git log |
| 194C Hidden numbering line | risky | done | see Git log |
| 194D Toggle command | risky | done | see Git log |
| 194E Enter and merging keep the line | risky | done | see Git log |
| 194F Clicks on displayed code blocks | risky | done | see Git log |
| 194G Journal navigation skips hidden frontmatter | risky | done | see Git log |
| 194H Cursor entry and task lines respect the numbering line | risky | done | see Git log |

Status values: `open`, `in progress`, `review`, `done`.

Order: A, B, F, C, D, G, E; D and E use the recognition function of B. F comes
before C, because C needs working clicks on code blocks. The initiative must not
be released without G, because D makes frontmatter on journal days common.

## Decisions

- 2026-12-22: Ordinary text property instead of reserved metadata: no format
  change, editable and searchable.
- 2026-12-22: Name `list:: numbered`, one line at the list's owner.
- 2026-12-22: The line is hidden in non-focused display.
- 2026-12-22: A collapsed item shows `2▶`.
- 2026-12-22: Each level counts independently, decimal only.
- 2026-12-22: Command List only, no default key.
- 2026-12-22: No export as `1.` Markdown.
- 2026-12-22 (Product Owner, not asked): key and value are case-insensitive
  and the last `list::` line decides; numbers are right-aligned; cockpit task
  rows keep bullets; with several selected blocks the first one decides.
- 2026-12-22 (Product Owner, not asked; found while planning): Enter and
  merging keep the line at the list's owner. Otherwise Enter at the end of the
  title would move the line into the new block and end the numbering.
- 2026-12-22 (Product Owner, not asked; found while planning): child blocks
  keep the ordinary indentation, so below a `10. ` item they start left of the
  item's text.
- 2026-12-22 (Product Owner, not asked; found while planning): on the root of a
  block excerpt the command is a no-op, like other edits across the excerpt
  boundary.
- 2026-12-22 (Product Owner, not asked; found in the 194B review): clicks on
  non-focused code blocks are ignored, a defect older than this initiative. It
  is fixed here as 194F, because NL-5 requires correct clicks on every item.
- 2026-12-22 (Product Owner, not asked): a numbered horizontal rule shows its
  number although an ordinary rule has no bullet; tag, property and namespace
  overviews show source numbers like the other document block views.
- 2026-12-22 (Product Owner, not asked; found in the 194D review): cursor and
  selection skip the undisplayed frontmatter of journal days; fixed here as
  194G. The alternative, no numbering for root blocks of a journal day, would
  contradict the goal for the most used pages.
- 2026-12-22 (Product Owner, not asked; found in the 194E review): merging two
  blocks that both end with a numbering line keeps one of them; Ctrl+Delete in
  the text before the line never reaches it.
- 2026-12-22 (Product Owner, not asked; found in the final review): entering an
  owner at the end of its text places the cursor before the numbering line, and
  task commands insert their lines before it (194H). Up from the first child
  still reaches the line, because vertical movement goes row by row.
- 2026-12-22: Final review of 94d3e0a..b7a71b2 passed; its findings are handled
  in 194H and in `spec/95-persistence.md` §5.7.

## Open Questions

- None.

## Manual Test

- Create `Einkaufsliste` with a few children, select a child, run "Nummerierte
  Liste umschalten" from the Command List: numbers appear, the property line is
  not visible. Run it again: bullets return.
- Edit `Einkaufsliste`: `list:: numbered` is visible and can be deleted and
  typed again.
- Select `Einkaufsliste`, press Enter and type: the text is added to the title and
  the list stays numbered. Up from the first child still enters the property
  line; check whether that feels right.
- Put the cursor at the end of the title and press Enter: a new first child
  appears and the list stays numbered. Press Delete there: the first child is
  merged into the title and the list stays numbered.
- Move, indent, outdent, insert and delete items; undo and redo.
- A list with more than 9 items: numbers align. Collapse an item: `2▶`, the text
  does not move. Long wrapped items: Up/Down and mouse clicks hit the right
  position.
- Run the command on a root block: all root blocks of the page are numbered and
  the page properties contain the line.
- Run the command on a root block of today's journal page, leave the journal,
  open today again and type: the text appears in the first block, the list stays
  numbered, and Up from the first block does not reach an invisible line.
- Check Journal Stream, backlinks, block excerpt, Split View and the task
  cockpit.
- Try a task, a heading, a code block and a callout as list items.
- In Edit mode, click into the code of another block, with and without
  numbering: the cursor lands on the clicked character.
