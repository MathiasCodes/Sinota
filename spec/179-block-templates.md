# Block Templates

## Depends on
- `20-editor-interaction.md` (modes, hard line breaks, palette overlays §11.4)
- `50-command-model.md` (command registry, availability, `Ctrl+K` layer)
- `61-indexing-links-backlinks.md` (link, tag and backlink indices)
- `70-clipboard-integration.md` (block insertion position, §5.2)
- `80-journal-model.md` (journal dates, local time zone)
- `95-persistence.md` (block text, block property lines, §3)
- `144-block-excerpt-view.md` (excerpt boundary, §7.3, §10.2)
- `147-mountable-markdown-directories.md` (pages from mounted directories)

## 1. Goal and Scope

Recurring structures, such as the record of a regular meeting, are written
once as a template and inserted on demand. A template is ordinary content of
the workspace, defined with the `template::` block property and
edited like any other block. Insertion is manual, through one command and a
picker. Template content may contain placeholders for a date and for the
cursor position.

## 2. Template Definition

### 2.1 Template Container

A **template line** is a line of a block's text, including its first line,
that has the form of a property line (`spec/95-persistence.md` §3.1) with the
key `template`, compared case-insensitively, and a non-empty trimmed value,
and that does not lie inside an open fenced snippet
(`spec/60-content-formatting.md` §3.4).

A block that contains a template line is a **template container**. The trimmed
value of its first template line is the **template name**; further template
lines in the same block have no additional effect.

The container's children, with their complete subtrees and in their order,
are the **template content**. The container's own text is never inserted.

```markdown
- Architecture meeting
  template:: Architecture meeting
    - # Architecture meeting
      #Meeting
        - ## Participants
            - [[Alice]], [[Bob]]
        - ## Discussion
            - [Protocol](https://example.com/protocols.html#Architecture<% date %>)
            - <% cursor %>
- template:: Weekly
    - ## Weekly review
```

- The second container shows a block that consists
  only of properties; it is a template named `Weekly`.
- Containers may sit anywhere: on normal and journal pages, as root blocks or
  nested, and inside the content of another template. Every container is a
  template of its own.
- Users create, rename and remove a template by editing the template line as
  ordinary block text (for example `Shift+Enter`, then `template:: Name`).
  There is no dedicated command for this.

> **Rationale:** Inserting only the children keeps the template line on the
> container, allows several root blocks per template, and needs no rule for
> removing the template line from the inserted root. Logseq's
> `template-including-parent::` is not interpreted.

### 2.2 Template Sources

- Templates come from the real pages of the current workspace, including pages
  from mounted directories (`spec/147-mountable-markdown-directories.md`).
  Virtual and system pages contribute none. Templates of other workspaces are
  never offered.
- Discovery uses the in-memory document state: unsaved edits count, and
  externally changed pages count once they are reloaded
  (`spec/96-file-reload.md`). Opening the picker never scans the file system.
- Template names are compared case-insensitively after trimming. Several
  containers may share a name; each one is a separate template.
- A **template reference** identifies a template by its source page, its name
  and its ordinal among the containers with that name on that page in document
  order. Block IDs are not used, because temporary IDs change on reload
  (`spec/95-persistence.md` §4.1).
- References are resolved against the current document when applied. If a
  same-name container on the source page is removed or renamed while the
  picker is open, ordinals may shift: the selected row can then insert a
  different same-name container at that ordinal. This is accepted; the picker
  does not guarantee identity across concurrent or external source changes.

## 3. Placeholders

### 3.1 Syntax

A placeholder starts with `<%` and ends at the next `%>`. Between them stand
optional whitespace, a name of one or more lowercase ASCII letters, optional
whitespace, optionally `:` followed by an argument, and optional whitespace.
The argument is the text between `:` and `%>`, trimmed of leading and trailing
whitespace.

| Placeholder | Replacement |
|---|---|
| `<% date %>` | Target date as `%Y-%m-%d`, for example `2026-10-22` |
| `<% date:FORMAT %>` | Target date formatted with the non-empty chrono strftime `FORMAT`, the format family of `journal_title_template` (`spec/95-persistence.md` §2.1) |
| `<% cursor %>` | Removed; marks the focus position (§4.4); takes no argument |

- `date` inserts plain text, never a page link. Textual month and weekday names
  follow chrono's English output (`spec/98-internationalization.md` §1).
- The **target date** is the journal date of the page that receives the
  blocks when that page is a journal page, including a day in the Journal
  Stream. On every other page it is today's date in the local time zone
  (`spec/80-journal-model.md` §2.2).
- Placeholders are replaced in the text of every inserted block, including
  inside code and when the receiving block lies in a template subtree.
  Replacement is a single pass; replaced text is not scanned again.
- Every `<%` that does not start a valid placeholder stays literal text: an
  unknown name (for example Logseq's `<% today %>`), `<%` without a following
  `%>`, an empty or invalid date format, an argument to `cursor`, or other
  text such as `<%= x %>`. Insertion still happens and shows one localized
  warning flash message (`spec/90-application-lifecycle.md` §3). There is no
  escape syntax.
- Placeholders are evaluated only in inserted copies. In the template itself
  they are ordinary text when it is displayed or edited.

> **Rationale:** The target date lets a meeting be recorded later on the
> correct journal day. The name `date` avoids Logseq's `<% today %>`, which
> always means the current day and inserts a link.

## 4. Insert Template Command

### 4.1 Command and Availability

- Command `InsertTemplate`, stable ID `insert_template`, default binding
  `Ctrl+K i`, listed in the Command List. It opens the template picker (§4.2).
- The command requires an active block that is an editable content block of
  the active pane: the edited block in Edit mode, or the single selected block
  in Select mode. A table-row target (`spec/20-editor-interaction.md` §3.2.5)
  counts as a selection of its block. A character selection in Edit mode does
  not change the active block.
- The command is unavailable (`spec/50-command-model.md` §4.6) in every other
  context: no selected block, a multi-block selection
  (`spec/20-editor-interaction.md` §11.2), a page-property block, and rows that
  are not editable content blocks, such as the Tasks Overview, tag, namespace
  and property views, backlink rows and query result rows. For backlink rows
  this rejection replaces the no-op success of
  `spec/75-backlinks-ui.md` §7.1.
- A workspace without templates does not make the command unavailable; the
  picker then shows its empty hint.

### 4.2 Template Picker

The picker is a palette overlay (`spec/20-editor-interaction.md` §11.4) with a
localized title and a filter input using the shared single-line text input.

- Each row shows the template name and the display name of its source page.
  For a page from a mounted directory, the row also shows the content-root
  alias (`spec/147-mountable-markdown-directories.md` §7).
- Rows are sorted by template name (case-insensitive), then by source page
  display name, then by document order.
- The filter matches the template name as a case-insensitive substring and
  updates the list live.
- Rows whose name is shared by another template carry a localized
  duplicate-name marker.
- `Up` / `Down` and `PageUp` / `PageDown` move the selection. `Enter` inserts
  the selected template and closes the picker. `Esc` clears a non-empty filter
  first and closes the picker otherwise. Nothing is inserted on close.
- With no template, or no row matching the filter, the picker shows a
  localized hint and `Enter` is a no-op.
- When `Enter` is pressed, the selected row's template reference (§2.2) and
  the then-current active block are resolved. If the reference no longer
  resolves (for example the template line or container was removed without a
  same-name successor at that ordinal) or no eligible active block exists
  (§4.1), the picker closes, nothing is inserted, and a localized warning
  flash message is shown. A reference that now resolves to a different
  same-name container is inserted without a stale-selection warning (§2.2).

### 4.3 Insertion

The inserted root blocks are placed relative to the active block `A`:

- In Block Excerpt (`spec/144-block-excerpt-view.md`), when `A` is the excerpt
  root, the inserted root blocks become the last children of `A`, and `A` is
  never replaced.
- Otherwise, if `A`'s text is empty or whitespace only, `A` has no children
  and `A` has no permanent ID (`spec/95-persistence.md` §4.1), the inserted
  root blocks replace `A` at its position. This covers the empty first block
  of a new journal day.
- Otherwise they become siblings directly after `A` and its subtree, as with
  Select-mode block paste (`spec/70-clipboard-integration.md` §5.2).
- Insertion never crosses pages. In the Journal Stream the receiving page is
  `A`'s page.

The inserted blocks are copies of the template content with the same
structure:

- The template content is copied before anything changes, so the result is
  the same when `A` lies inside the chosen template.
- Every inserted block is a new block with a temporary ID. Permanent IDs and
  `collapsed::` state are not copied; inserted blocks are expanded.
- All block text, including property lines, is copied verbatim; then
  placeholders are replaced (§3); then every template line (§2.1) is removed
  from the inserted text, so inserting never creates a new template. A block
  whose text becomes empty stays as an empty block.
- A template without content inserts nothing, records no transaction and shows
  a localized warning flash message.
- Insertion is one transaction (Command -> Transaction). One `Undo` removes all
  inserted blocks and restores a replaced block; `Redo` restores the same text
  without evaluating placeholders again.

### 4.4 Focus After Insertion

- If the inserted text contained `<% cursor %>`, Sinota enters Edit mode in the
  block of the first occurrence, in pre-order of the inserted blocks and then
  text order, with the cursor where that placeholder stood. All further
  `<% cursor %>` occurrences are removed without effect.
- Otherwise Select mode selects the first inserted root block.
- The viewport reveals the focused block.

## 5. Index Exclusion

A **template subtree** is a template container together with all its
descendants. Blocks in a template subtree are not sources for:

- page backlinks and block backlinks (`spec/61-indexing-links-backlinks.md`
  §3.2), including the backlinks sections of `spec/75-backlinks-ui.md`;
- virtual page candidates in page-link autocomplete
  (`spec/66-page-link-autocomplete.md` §3.1);
- the tag index (`spec/61-indexing-links-backlinks.md` §3.4) and everything
  derived from it, such as tag targets and tag suggestions;
- the Tasks Overview (`spec/20-editor-interaction.md` §4.11,
  `spec/60-content-formatting.md` §4.6);
- `FROM blocks` query results (`spec/60-content-formatting.md` §3.6.3.1).

Not affected: Quick Open block search and View Search find template blocks;
links on the template page render and navigate normally; outgoing links of
template blocks still count where a feature follows a page's outgoing links,
such as the recursive linked-page selection of
`spec/141-recursive-move-linked-pages.md`; rename link rewrite covers template
subtrees (`spec/95-persistence.md` §7.3); a block referenced from a template
still receives a permanent ID (`spec/95-persistence.md` §4.2).

Membership in a template subtree changes when a template line is added,
removed or emptied, and when blocks move into or out of a template subtree
(indent, outdent, move, paste, cut, delete, insertion, rename rewrite,
external reload). The indices are updated for every block whose membership
changed, in the same transaction, even when its text did not change.

> **Rationale:** Placeholder links such as `[[Alice]]` or the `#Meeting` tag in
> a template are not real occurrences. Without the exclusion, every template
> would appear permanently in backlinks, tag views and the Tasks Overview.

## 6. Acceptance Criteria

### TPL1 – Discovery
- A block with `template:: Weekly` on its second line is listed as `Weekly`.
- A block whose only text is `template:: Weekly` is listed as `Weekly`.
- `template::` with an empty value, or one inside a fenced snippet, makes no
  template.
- A template on a page of a mounted directory is listed with the mount alias;
  a template of another workspace is not.

### TPL2 – Only Children Are Inserted
- Inserting the first §2.1 example inserts `# Architecture meeting` with its
  subtree; neither the container's first line nor any `template::` line
  appears in the inserted blocks.

### TPL3 – Empty Journal Block Is Replaced
- Given a new journal day with one empty block selected, inserting a template
  leaves no empty block before or after the inserted blocks.
- An empty, childless block with a permanent ID is not replaced; the template
  follows it.

### TPL4 – Non-Empty Block
- Given block `A` with children and a following sibling `B`, the inserted root
  blocks appear after `A`'s subtree and before `B`.

### TPL5 – Target Date
- On 2026-10-23, inserting into journal day 2026_10_22 turns
  `#Architecture<% date %>` into `#Architecture2026-10-22`.
- On 2026-10-23, inserting into a normal page yields `2026-10-23`.
- `<% date:%d.%m.%Y %>` yields `22.10.2026` on journal day 2026_10_22.

### TPL6 – Focus
- With `<% cursor %>` in an otherwise empty child block, Sinota is in Edit mode
  in that block with an empty text and the cursor at offset 0.
- Without `<% cursor %>`, Select mode selects the first inserted root block.
- In both cases the focused block is visible.

### TPL7 – Literal Placeholders
- `<% today %>`, `<% date:%Q %>`, `<% date: %>`, `<% cursor:x %>` and an
  unterminated `<% date` stay literal, the template is inserted, and one
  warning flash message appears.

### TPL8 – Copy Semantics
- A template block with a permanent ID and `collapsed:: true` is inserted with
  a temporary ID and expanded. A line `owner:: Alice` in a template block is
  copied verbatim.
- A nested container `Sub` with the lines `template:: A` and `template:: B`
  is inserted as `Sub` without either line, and the copy is not a template.

### TPL9 – Undo and Redo
- One `Undo` removes all inserted blocks and restores the replaced empty block.
  `Redo` restores identical text, even on a later day.

### TPL10 – Index Exclusion
- `[[Alice]]`, `#Meeting` and `TODO Prepare` inside a template subtree create
  no backlink for Alice, no `meeting` tag entry and no Tasks Overview row.
- Quick Open finds the template block by its text.
- Inserted copies are indexed according to their position: normally outside
  template subtrees, excluded inside one.

### TPL11 – Membership Changes
- Indenting a block that links `[[Alice]]` under a template container removes
  it from Alice's backlinks; `Undo` restores the backlink.
- Removing the template line from a container makes its subtree indexed again.
- Renaming page `Alice` rewrites the link inside the template without adding
  the template to the backlinks of the renamed page.

### TPL12 – Availability
- `InsertTemplate` is rejected with rejection feedback for a multi-block
  selection, in the Tasks Overview and on a backlink row.
- In a workspace without templates the picker opens and shows its empty hint.

### TPL13 – Picker Robustness
- Two templates named `Weekly` on different pages are listed separately with
  their page names and the duplicate-name marker.
- If the selected reference no longer resolves after its container disappears
  or loses its template line while the picker is open, `Enter` inserts nothing
  and shows a warning. If a same-name container disappears and a
  different container moves into the selected ordinal, `Enter` inserts that
  container's children instead (§2.2). An unchanged external reload does not
  prevent insertion.
- A template without children inserts nothing and shows a warning.

### TPL14 – Round Trip
- A page containing a template container is loaded and saved without
  changing the template line (`spec/95-persistence.md` MP15).

### TPL15 – Block Excerpt
- In a Block Excerpt whose empty root is selected, inserting a template adds
  the template's root blocks as the last children of the root; the root stays.

### TPL16 – Inserting Into a Template
- Inserting template `B` below a block inside template `A` replaces `B`'s
  placeholders; the copies are part of `A`'s subtree and excluded from the
  indices.
- Inserting a template below its own container copies the content as it was
  before the insertion.

## 7. Non-Goals

- Automatic insertion, for example on certain weekdays when a journal day is
  created (`spec/80-journal-model.md` §17)
- A command that creates a template from selected blocks
- Placeholders other than `date` and `cursor`, including Logseq's
  `<% today %>`, `<% time %>` and `<% current page %>`, and interactive prompts
- Keeping placeholders unevaluated when inserting into a template
- An escape syntax for literal `<%` in template content
- Templates from other workspaces
- Interpreting Logseq's `template-including-parent::`
- Localized month and weekday names in date output
- Special rendering of template containers or property lines
