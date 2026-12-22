# 194G — Journal navigation skips hidden frontmatter

Initiative: 194 · Risk: risky: changes entry targets and navigation of journal
days; a missed path lets the user type into an invisible line

## Goal

Cursor and selection never reach a frontmatter line of a journal day, because
journal pages do not display them. Without this, `ToggleNumberedList` on a root
block of today makes the next typed text land in the invisible line
`list:: numbered`, where it is saved and ends the numbering.

## Context

- Specs: `spec/20-editor-interaction.md` §2.5 (journal pages);
  `spec/95-persistence.md` §5.1, PP6; `spec/194-numbered-lists.md` §5
- Found in the 194D review by reading the code. The gap is older, but journal
  frontmatter was rare until 194D.
- Rendering skips the lines: `src/ui/renderer/viewport/page_rows.rs`
  (`is_journal`), for the Journal Stream and for a day opened as a single page.
- Entry targets use `root_blocks[0]` or `.first()`:
  `src/core/commands/journal/{stream_navigation,stream_toggle,page_ops}.rs`,
  `src/core/commands/executor/runtime.rs` (fallback of the view state restore).
  The correct pattern exists in the same `runtime.rs`: first root block that is
  not a property block.
- Navigation without a property filter: `first_block_in_view` and
  `previous_block_in_page` (`src/core/commands/helpers/navigation/core.rs`),
  `next_stream_day_first_block` and other uses of first and last root blocks in
  `virtual_sections.rs`, `src/core/commands/navigation/cursor_nav.rs`,
  `src/core/commands/selection/block_navigation.rs`.
- Further uses to check: `src/app/entry_helpers.rs`,
  `src/app/runtime/{state,workspace_switch,background_tick}.rs`,
  `src/core/commands/{lifecycle,page_open,undo}.rs`.
- Code that asks whether a day has blocks (`root_blocks.is_empty()`) must ask
  for content blocks.

## Acceptance Criteria

1. Every command that opens or enters a journal day places the cursor or
   selection on a content block, never on a frontmatter line. `GoToPageProperty`
   has no effect on a journal day, also when it is opened as a single page.
2. Up, Down, Shift+Up, Shift+Down, page jumps, first and last block, in Edit and
   Select mode, skip the frontmatter lines of every loaded day, also between two
   days.
3. A journal day with frontmatter but without content blocks behaves like an
   empty day: entering it provides an empty content block to edit. Deleting the
   last content block behaves as on a day without frontmatter.
4. A restored view state or undo step never places the cursor on a frontmatter
   line of a journal day.
5. Normal pages are unchanged: their property lines remain reachable and
   editable.
6. The frontmatter of journal pages is preserved on save (PP6).
7. `./check.sh` passes.

## Tests

- Number the root list of today with `ToggleNumberedList`, leave, open today
  with each entry command and type: the text is in the content block and the
  list stays numbered.
- Up, Shift+Up and Select-mode Up on the first item of a numbered day, with and
  without a newer day above it; Down from the previous day into it.
- A day with only frontmatter; deleting its last content block.
- One regression test that a normal page still reaches its property lines.

## Out of Scope

- Displaying or editing properties on journal pages.
- Block selection leaving a block excerpt.
