# Backlog

Known defects, open decisions and upkeep that nobody is working on. Defects were
found by reading the code and are neither tested nor reproduced, unless an entry
says otherwise.

Each entry has a short unique name, the symptom, the code location and, if it is
known, how it was reproduced, in about three lines. Refer to entries by name, not by
position. Sort new defects by their worst effect. Delete an entry when it is
fixed, decided or moved to a task file; Git history is the archive.

## Decisions for the user

- **Quotes in table cells**: smart quotes in table editor cells.
- **Quote folding**: in page-link and tag autocomplete and the property browser.
- **Line breaks in table-cell links**: `spec/70` §3.1.
- **Enter after a task title**: whether Enter at the end of the title should keep
  the task's `due::`, `priority::` and `time::` lines. They move into the new block.

## Can change content or structure

- **Rename does not save other pages** (reproduced at command level): a rename
  rewrites the links in all pages but marks only the renamed page as changed
  (`execute_confirm_rename_page`). The files of the other pages keep the old link
  until something else changes them, so after a restart it leads to a missing page.
- **Undo steps of a deleted page** (reproduced): they stay in the history. If a page
  of that name is created with Quick Open or by renaming another page, Undo of a
  deletion or merge inserts blocks of the deleted page into it; after a merge the
  block refers to children which no longer exist. Following a link to the missing
  page is not affected, because it clears the history.
- **Redo of an excerpt root deletion**: for a block excerpt root without children
  it probably restores the text (`ExcerptRootClear`).
- **Undo above a new property line**: going to the page properties of a normal page
  can insert an empty property line without a step (`page_property.rs`). Between a
  deletion and its Undo, the restored blocks then land above that line.
- **Open code fence in copy and merge**: copying blocks in Select mode writes an
  open fence to the clipboard as it is (`serialize_block_subtree`), so pasting
  reads the blocks after it as code. Merging a code block behind text leaves its
  fence open. Files with an open fence written outside Sinota or before `0.194.8`
  are still read that way.
- **Dash line in block text**: a `- ` line in the text of a block (raw paste,
  `Shift+Enter`) starts a new block on the next load, as specified (`spec/95`
  §8.1). The `id::` and `collapsed::` of the original block, and usually its
  children, then belong to the split-off block, so references point to the wrong
  text.
- **Indentation unit after a property-like fence**: `detect_indentation_width`
  skips a fence line shaped like a property (`` ```:: x ``) and then takes the
  closing fence as an opening one. With an oddly indented `- ` line in that
  snippet the page can get a wrong indentation unit.

## Wrong index, navigation or interaction

- **Template status and link index**: deleting a selection that adds or removes a
  block's template status leaves its children wrongly indexed until the next
  rebuild (`sync_link_index_after_mutation`).
- **Cleared excerpt root in the link index** (reproduced): clearing a block excerpt
  root leaves the links of its text and children in the link index until the next
  rebuild. `sync_link_index_after_mutation` has no case for `ExcerptRootClear`.
- **Excerpt targets after page rename**: block excerpt targets in view state and
  navigation history keep the old page key.
- **Leaving a block excerpt**: block selection can leave an excerpt with
  Shift+Up/Down; a reload can move the cursor to a matching block outside it.
- **Clicks on query blocks**: clicks on non-focused query blocks probably do
  nothing (freshness stamp missing in the click lookup).
- **Numbering line between table rows**: with a hand-typed `list:: numbered`
  between table rows, table row selection and the table editor see only the rows
  above it.

## Display and minor defects

- **Highlights behind block references**: page search highlights use offsets in the
  stored text as offsets in the resolved text (`add_page_search_spans`). Syntax
  colours of a code block there can be shifted after the referenced text changes
  (highlight cache in `span_helpers.rs`).
- **Language label width**: the borderless `[lang]` label is not reserved in the
  wrap width.
- **Line-number width**: several snippets in one block share the line-number width
  of the first.
- **Cockpit page jump**: it moves by task count, not screen height.
- **Quick Open word boundaries**: for block words, only ASCII punctuation counts.

## Upkeep

- **Docker build volume**: the volume `sinota-target` of `check-docker.sh` gains a
  set of build files per version, which `cargo clean -p sinota` does not reach.
