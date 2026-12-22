# 194C — Hidden numbering line

Initiative: 194 · Risk: risky: removes a line from the display text, so every
display-to-raw offset after it depends on correct mapping

## Goal

A non-focused block does not show its effective `list:: numbered` line.

## Context

- Specs: `spec/194-numbered-lists.md` §4.3; `spec/180-task-cockpit.md` §3.4
- Depends on 194B (recognition of the effective line).
- Display text is built in `get_or_wrap_block` and
  `get_non_focused_display_text` (`src/ui/renderer/viewport.rs`); line metadata
  in `block_row_layout` (`src/ui/renderer/viewport/block_rows.rs`), which maps
  rows through `display_to_raw`.
- Existing models: `DisplayMapping::replace_raw_prefix`
  (`src/core/format/display_mapping.rs`) keeps raw offsets correct while
  changing display text. `cockpit_task_source_text`
  (`src/ui/renderer/viewport/cockpit_text.rs`) drops lines from the source text
  without correcting offsets, which is enough only for non-editable cockpit
  rows.
- Horizontal rules require the exact text `---`, and quotes, tables and
  queries are recognised from the block text, so recognition must not see the
  line.

## Acceptance Criteria

1. NL-6 and the visibility part of NL-7 of `spec/194-numbered-lists.md` §7.
2. The line leaves no empty row, whether it is the last line or between other
   lines.
3. With several `list::` lines only the effective one is hidden.
4. In the cockpit the line is hidden in the task row (table and compact layout)
   and in child rows.
5. In Edit mode, a click behind the hidden line of another block places the
   cursor at the clicked character (`spec/20-editor-interaction.md` AC-M1; in
   Select mode a click only selects, AC-M2).
6. Raw text, search results and saved files are unchanged.
7. `./check.sh` passes.

## Tests

- Renderer tests with the line at the end and in the middle of a multi-line
  block, on a heading, a quote, `---`, a table, a code block and a callout.
- Focused rendering shows the raw text.
- Click mapping on the line after a hidden middle line, with multi-byte text
  before it.
- Cockpit table and compact layout.

## Out of Scope

- Hiding other property lines; page properties.
