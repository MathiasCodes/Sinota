# Concept: Numbered Lists

**Status:** Clarified with the user (2026-12-22); all questions in §9 are
decided. This document is non-canonical: it changes no top-level spec, starts
no initiative and reserves no initiative number or version. Statements still
marked **Proposal** are the Product Owner's recommendation and are confirmed
or changed when the canonical specs are written.

## 1. Motivation

Every block is shown with the same bullet (`visual.standard_bullet`, or
`visual.collapsed_bullet` when collapsed). Steps, rankings and agendas read
better as `1.`, `2.`, `3.`. Typing the number into the block text works today,
but the numbers do not follow when blocks are moved, inserted, deleted,
indented or outdented.

Goal: the user marks a list as numbered once; Sinota then shows each item's
position as its number and keeps the numbering correct on every structural
change.

## 2. Current behaviour (relevant facts)

- On disk every block is a `- ` bullet (`spec/95-persistence.md` §2.2, §9.1).
  A line `1. Item` is not a block; it is a continuation line of the previous
  block (§8.4 "Missing bullet"). This concept does not change that.
- `spec/60-content-formatting.md` §10 lists Markdown lists as unsupported
  markup.
- Only `id::` and `collapsed::` are reserved block metadata. Every other
  `key:: value` line is ordinary, editable block text, even when a feature
  interprets it (`due::`, `priority::`, `template::`, `time::`;
  `spec/95-persistence.md` §3.2–3.4, `docs/markdown-format.md` §1 item 3).
- The bullet glyph is chosen in each renderer path separately; its width is
  part of `prefix_width` for wrapping and mouse/cursor coordinate mapping
  (`spec/40-rendering-pipeline.md` §4.8).

## 3. Key decision: an ordinary text property, not new metadata

**Product decision (2026-12-22):** Numbering is stored as an ordinary
property line in the text of the block that *owns* the list, not as reserved
block metadata. The line is `list:: numbered` (decided 2026-12-22, §9 Q1).

User-visible difference to metadata such as `collapsed::`: the line appears
and can be edited or typed directly while the owner block is in Edit mode, and
it is found by full-text search. Metadata would be invisible in all modes and
changeable only through the command. On disk both look the same.

Rationale:

- A new reserved metadata key would change the meaning of existing native v1
  content: a user's `list:: …` text line would silently become hidden
  metadata. `docs/markdown-format.md` §1 items 2–3 forbid that without an
  explicit migration and a new `format_version`.
- As ordinary text, the line follows the established pattern of `due::` and
  `template::`: lossless round-trip, editable in Edit mode, visible to other
  editors, searchable, no format change, no migration.
- If a user already uses `list::` with another value, nothing changes; only
  the exact value `numbered` is interpreted. If a user already wrote
  `list:: numbered` for another purpose, the only effect is that the children
  are displayed with numbers; no data changes.

## 4. Model

- **Owner of a list:** a content block's children form one list owned by that
  block. The root blocks of a page form one list owned by the page.
- **Numbered list:** a list whose owner carries a valid numbering line:
  - for a block: a property line (`spec/95-persistence.md` §3.1) in the block
    text, outside an open fenced snippet;
  - for a page's root list: a frontmatter property line
    (`spec/95-persistence.md` §5.2).
- **Valid numbering line (Proposal):** key `list`, compared
  case-insensitively as for task properties (`spec/180-task-cockpit.md` §2.1);
  trimmed value `numbered`, compared case-insensitively. Any other value is
  ordinary text without effect. With several `list::` lines, the last one
  decides (mirrors the metadata last-line-wins rule).
- **Item number:** the 1-based position of a content block among the content
  children of its owner, in document order. Collapsed state, filters and
  views do not change the number (see §6).
- **Scope (decided 2026-12-22, §9 Q4):** Numbering applies to one level
  only, always as decimal `1.`, `2.`, …. Grandchildren are bulleted unless
  their own parent carries `list:: numbered`; each numbered level counts from
  1 independently of the levels above.

## 5. Rendering

- **Prefix:** an item of a numbered list renders `<n>. ` in place of
  `visual.standard_bullet`.
- **Alignment (Proposal):** all items of one list right-align their number to
  the width of the list's highest number, so text columns line up
  (` 9. ` and `10. `). The prefix width is therefore constant within one list
  and may differ between lists. It is used for wrapping, continuation
  indentation and mouse/cursor coordinate mapping exactly as the bullet width
  is today (`spec/40-rendering-pipeline.md` §4.8, §17).
- **Collapsed items (decided 2026-12-22, §9 Q3):** a collapsed item renders
  its number followed by `visual.collapsed_bullet` in place of `. `, for
  example `2▶ ` with the default `"▶ "`. The list's prefix width is the
  widest number plus the wider of `. ` and `visual.collapsed_bullet`, so
  collapsing an item never shifts the text column.
- **Numbering line visibility (decided 2026-12-22, §9 Q2):** in non-focused
  display, a valid numbering line of a block is not rendered as a row; in
  Edit mode the block shows its raw text including the line, as for all other
  markers. A numbering line in frontmatter is shown with the other page
  properties.
- Spacing rows, placeholder rows, code blocks, tables and image rows inside an
  item keep their existing layout; only the item's prefix changes.

## 6. Views

The rule is uniform: a block shows its number whenever its owner is numbered,
and the number is always its position in the source hierarchy.

- **Single page and journal stream:** as §5.
- **Block excerpt view** (`spec/144-block-excerpt-view.md`) and **split view
  reference pane** (`spec/165-split-view-reference-pane.md`): the excerpt
  root shows its source number if its owner is numbered; its children follow
  §5.
- **Backlinks** (`spec/75-backlinks-ui.md`): a referencing block shows its
  source number if its owner is numbered.
- **Task cockpit** (`spec/180-task-cockpit.md`, **Proposal**): task rows keep
  `standard_bullet` / `collapsed_bullet`, because tasks from different lists
  and pages are aggregated there; child subtree rows render as on ordinary
  pages (§3.5), including numbers.
- **Query views:** `VIEW LIST` rows have no prefix and stay unchanged.

## 7. Editing

- **New command (Proposal):** `ToggleNumberedList`, available in Select and
  Edit mode, listed in the Command List with a localised name and
  description (`spec/98-internationalization.md`). Default key binding: none
  (decided 2026-12-22, §9 Q5); a user may bind it in `keymap.toml`
  (`spec/15-configuration.md` §3.7) like any other command.
  - Target: the owner of the list containing the selected block (its parent
    block, or the page for a root block). In Edit mode the edited block is
    the selected block; Edit mode stays active.
  - When the list is not numbered, append `list:: numbered` as the last line
    of the owner's text, or as the last frontmatter line for the page.
  - When it is numbered, remove every valid numbering line of the owner.
  - With a multi-block selection, the target state is the inverse of the
    first selected block's list state and is applied to every distinct owner
    of the selection.
  - One Command -> Transaction per invocation; one Undo restores the previous
    text of every changed owner; Redo reapplies it.
- **Structural edits need no special handling:** inserting, deleting,
  moving, indenting and outdenting change positions, and numbers are derived
  at render time. A block indented under its previous sibling leaves the
  numbered list; a new sibling created with Enter is numbered automatically.
- **Manual editing:** typing or deleting the line in Edit mode has the same
  effect as the command after the block is left.
- **Templates** (`spec/179-block-templates.md`): the line is block text and is
  copied with the template.

## 8. Persistence, clipboard and compatibility

- No change to the file format, parser, serializer, `format_version` or the
  native v1 fixtures' meaning. The line is saved verbatim at its position.
- `docs/markdown-format.md` and `spec/95-persistence.md` §3.3 gain `list::`
  in the list of ordinary keys that a feature interprets.
- Select-mode copy keeps `- ` bullet Markdown including the property line
  (`spec/70-clipboard-integration.md`); pasting into Sinota restores the
  numbering. Export as `1.` Markdown for other applications is out of scope
  (decided 2026-12-22, §9 Q6).
- `spec/concepts/structured-clipboard-paste.md` currently keeps pasted
  `1.` numbers as text. When that concept becomes an initiative, it should
  decide whether a pasted numbered list sets `list:: numbered` instead.

## 9. Questions decided with the user

- **Q1 Property name:** decided 2026-12-22: `list:: numbered`. The key
  leaves room for other list kinds later. Rejected: `numbered:: true` (on/off
  only) and Logseq's per-item `logseq.order-list-type:: number`.
- **Q2 Visibility of the line:** decided 2026-12-22: a valid numbering line
  is hidden in non-focused display and shown in Edit mode (§5). Rejected:
  showing it as ordinary property text like `template::`.
- **Q3 Collapsed numbered items:** decided 2026-12-22: `<n>▶ `, the number
  with the collapsed glyph in place of the dot (§5). Rejected:
  `collapsed_bullet` replacing the number, and collapse shown by style only.
- **Q4 Nesting:** decided 2026-12-22: each level independent, decimal only
  (§4). Outline numbering (`2.1`) or alternating `1.` / `a.` / `i.` may be
  added later as further `list::` values; not part of this feature.
- **Q5 Key binding:** decided 2026-12-22: Command List only, no default key
  (§7).
- **Q6 Export:** decided 2026-12-22: out of scope. A copy variant for other
  applications that writes `1.` Markdown would be a separate feature, together
  with the handling of `id::`, links and other Sinota-specific syntax.

## 10. Acceptance criteria (draft)

- **NL-1** A block with `list:: numbered` shows its content children as
  `1.`, `2.`, … in document order; grandchildren stay bulleted.
- **NL-2** Frontmatter `list:: numbered` numbers the page's root blocks.
- **NL-3** Insert, delete, move up/down, indent and outdent renumber
  immediately without changing any block text other than the edited one.
- **NL-4** Numbers of one list right-align; wrapping, continuation rows,
  mouse clicks and cursor placement use the list's prefix width (tested with
  lists of 9 and 10+ items and with wide Unicode text).
- **NL-5** `ToggleNumberedList` adds and removes the line on the correct
  owner (parent block or page frontmatter), in one transaction; Undo/Redo
  restore text and display.
- **NL-6** Save and reload preserve the line verbatim; no other block text
  changes; native v1 fixtures still pass.
- **NL-7** `list:: other` or a numbering line inside a fenced snippet has no
  effect and remains text.
- **NL-8** Excerpt, split pane and backlinks show source numbers; cockpit task
  rows keep bullets while their child rows show numbers.
- **NL-9** Journal stream behaves like single page mode.

## 11. Spec changes on acceptance

New feature spec `spec/<N>-numbered-lists.md` (numbered by the initiative,
added to `spec/README.md`), plus: `spec/95-persistence.md` §3.3;
`spec/60-content-formatting.md` §10; `spec/40-rendering-pipeline.md` §4.8 and
§17; `spec/20-editor-interaction.md` (command);
`spec/50-command-model.md` (registry, if required);
`spec/180-task-cockpit.md` §3.4–3.5 and TC-26; `spec/144`, `spec/165`,
`spec/75` (one sentence each); `spec/98-internationalization.md` (strings);
`docs/markdown-format.md` (interpreted ordinary keys).

## 12. Preliminary task split and risk

1. **Central block prefix:** one function decides prefix text and width for
   a rendered block; all current `standard_bullet` / `collapsed_bullet`
   selections use it. No visible change. Risky (rendering architecture,
   coordinate mapping).
2. **Numbered rendering:** list-state interpretation, numbers, alignment,
   hidden line, all views of §6. Risky (wrapping and coordinate mapping).
3. **Toggle command:** command, transaction, Undo/Redo, i18n, Command List.
   Risky (writes source text through persistence).
4. **Docs and fixtures:** `docs/markdown-format.md`, a native v1 fixture with
   a numbered list, manual test list.

The initiative number and version are chosen only when the initiative starts,
after reconciling with the then-current `main`
(`spec/92-versioning-and-releases.md`).
