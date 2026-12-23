# Project Status

Version: `0.194.8`

## Current

No work in progress. Initiative 194 (numbered lists,
`spec/194-numbered-lists.md`) is complete as `0.194.0`; the bugfixes `0.194.1`
to `0.194.8` (undo, character selection, clicks behind block references, open
code fences on save) follow it. All of it is on local `main`. The state up to
`0.194.7` passed the user's manual test on 2026-12-23; `0.194.8` has not been
tested by the user. It is neither pushed nor released; the latest release tag is
`v0.193.0`.
Development runs in the public `Sinota` repository; `Sinota-Dev` remains a
frozen private archive.

## Next

1. The user runs `./check.sh` outside the agent sandbox, pushes `main` and
   decides on the release tag. In the sandbox the script stops at cargo-deny
   (read-only lock of the advisory database); agents run clippy and the tests
   separately, as listed at the end of `check.sh`.
2. Bugfix `0.194.9`, not started: a character selection can outlive a change of
   its text. Page rename rewrites links in the cursor's block and keeps the
   offsets (`execute_confirm_rename_page`); reproduced on 2026-12-23: Backspace
   then deletes unselected text, and copy panics after a rename to a much shorter
   name. Not reproduced: history back/forward and the return from the page
   properties restore a stored selection without checking it
   (`navigation_history.rs`, `page_property.rs`); Split View possibly does the
   same with a stored view. Since `0.194.5` an anchor outside the text or inside
   a character is dropped before Enter, deletion and typing
   (`clamp_edit_cursor_to_current_block`), but not before cut and copy.

## Later

Undo and Redo, found by reading:

- Possible data loss, rare: `UndoMerge` in `undo.rs` chooses between Undo and
  Redo by whether a block with the removed ID exists anywhere. If a block on
  another page has taken over that ID meanwhile (external edit, Git pull), Undo
  merges again: it moves that block's children to the merged block and removes
  the block.
- `UndoSplit` in `undo.rs` stores neither block type nor ID kind. Redo of Enter in
  a property block creates a normal block, which is then saved as content instead
  of frontmatter (reproduced on 2026-12-23). Redo also gives a block a temporary ID if its ID had become
  permanent before the Undo (Copy Block Reference), so `id::` is no longer saved
  and the copied reference can break after a restart.
- `UndoMerge` stores block texts, and a page rename replaces only the page keys in
  the history. Undo or Redo of a merge recorded before a linked page was renamed
  brings back the old link text.
- When the cursor or selection changed between Undo and Redo, the opposite step
  of a text edit or of moving several blocks is built from the wrong blocks
  (`inverse_delta_for` in `undo.rs`), so a later Undo or Redo has no effect or
  moves another block.
- Redo of deleting a block excerpt root without children probably restores its
  text (`ExcerptRootClear`).
- Undo steps of a deleted page stay in the history and apply to a later page of
  the same name.
- Undo of a cockpit fold or `Ctrl+T` also restores block text changed meanwhile
  by non-undoable commands such as page rename; Redo of a text edit issued from
  the cockpit leaves the text unchanged (seen in 192A).

Other defects, read in the code but not tested unless stated:

- Deleting a selection that adds or removes a block's template status leaves its
  children wrongly indexed until the next rebuild
  (`sync_link_index_after_mutation`).
- Block excerpts: targets in view state and navigation history keep the old page
  key after a page rename; block selection can leave an excerpt with
  Shift+Up/Down; a reload can move the cursor to a matching block outside it.
- Clicks on non-focused query blocks probably do nothing (freshness stamp missing
  in the click lookup).
- Page search highlights behind a block reference use offsets in the stored text
  as offsets in the resolved text (`add_page_search_spans`); syntax colours of a
  code block behind a block reference can be shifted after the referenced text
  changes (highlight cache in `span_helpers.rs`).
- The borderless `[lang]` label is not reserved in the wrap width; several
  snippets in one block share the line-number width of the first.
- With a hand-typed `list:: numbered` between table rows, table row selection and
  the table editor see only the rows above it.
- Copying blocks in Select mode writes an open code fence to the clipboard as it
  is (`serialize_block_subtree`), so pasting reads the blocks after it as code.
  A file written outside Sinota or before `0.194.8` with an open fence is still
  read that way. Merging a code block behind text leaves its fence open.
- A `- ` line in the text of a block (raw paste, `Shift+Enter`) starts a new block
  on the next load, as specified (`spec/95` §8.1). The `id::` and `collapsed::`
  of the original block, and usually its children, then belong to the split-off
  block, so references point to the wrong text.
- `detect_indentation_width` skips a fence line shaped like a property
  (`` ```:: x ``) and then takes the closing fence as an opening one. With an
  oddly indented `- ` line in that snippet the page can get a wrong indentation
  unit.
- Cockpit page jump moves by task count, not screen height; Quick Open block word
  boundaries recognise only ASCII punctuation.

Decisions, tests and upkeep:

- Decide: smart quotes in table editor cells; quote folding in page-link and tag
  autocomplete and the property browser; line breaks in table-cell links
  (`spec/70` §3.1); whether Enter at the end of a task's title should keep its
  `due::`, `priority::` and `time::` lines (they move into the new block).
- Timing-dependent tests failed once and passed on later runs: the URL-launcher
  tests in `open_first_link_tests.rs` and `tests/startup_progress_pty.rs`. No TQ8
  regression test for the table editor and dialogs.
- Check the 30-minute CI timeout; test the `check-docker.sh` cargo-deny install;
  neutralise "Logseq" in `src/core` comments.
- Build folders grow to 20-90 GB per checkout and filled the disk once. Run
  `cargo clean` in finished worktrees; in the main checkout it also removes
  `target/release/sinota`, which the user runs for manual tests.

No push, tag or release without an explicit request.

## Blockers

None.
