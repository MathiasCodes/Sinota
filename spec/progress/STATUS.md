# Project Status

Version: `0.194.12`

## Current

No work in progress. Initiative 194 (numbered lists,
`spec/194-numbered-lists.md`) is complete as `0.194.0`; the bugfixes `0.194.1`
to `0.194.12` (undo and redo, character selection, clicks behind block
references, open code fences on save, stale cursor and selection offsets) follow
it. All of it passed the user's manual test and was released as `v0.194.12` on
2026-12-23. Development runs in the public `Sinota` repository; `Sinota-Dev` remains a
frozen private archive.

Upkeep since the release, without a version change: smaller build folders, stable
timing tests and TQ8 coverage. Before the push the user runs the full
`./check.sh`; the first CI run after it also compiles the Windows branch of
`link_open.rs`, which was changed but only read.

## Next

1. Reproduce the first, second and fourth Undo and Redo findings below (merge and
   page rename, workspace switch, deleted page), because they can change content.
   Fix those which are confirmed; none has been reproduced yet.

In the agent sandbox `./check.sh` stops at cargo-deny (read-only lock of the
advisory database); agents run clippy and the tests separately, as listed at the
end of `check.sh`. The user runs the full script before a push.

## Later

Undo and Redo, found by reading:

- `UndoMerge` stores block texts, and a page rename replaces only the page keys in
  the history. Undo or Redo of a merge recorded before a linked page was renamed
  brings back the old link text.
- A workspace switch with two save conflicts, where resolving the second one fails,
  keeps the workspace open after reloading the first page without
  `clear_history_for_page` (`workspace_switch.rs`, loop over `report.conflicts`).
- Redo of deleting a block excerpt root without children probably restores its
  text (`ExcerptRootClear`).
- Undo steps of a deleted page stay in the history and apply to a later page of
  the same name.
- Going to the page properties of a normal page can insert an empty property line
  without a step (`page_property.rs`). Between a deletion and its Undo, the restored
  blocks then land above that line.
- Undo of a cockpit fold or `Ctrl+T` also restores block text changed meanwhile
  by non-undoable commands such as page rename.

Other defects, read in the code but not tested unless stated:

- Deleting a selection that adds or removes a block's template status leaves its
  children wrongly indexed until the next rebuild
  (`sync_link_index_after_mutation`).
- Clearing a block excerpt root probably leaves the links of its text and children in
  the link index until the next rebuild (`clear_excerpt_root_block`).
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
- Test the `check-docker.sh` cargo-deny install; agents have no access to Docker,
  so the user has to run it. Its build volume `sinota-target` also gains a set of
  build files per version, which `cargo clean -p sinota` does not reach.
- Build folders grew to 20-90 GB per checkout and filled the disk once, because
  every version bump added about 10 GB. With line tables as the only debug info
  in the dev profile it is about 5 GB, and `AGENTS.md` (Validation) now requires
  `cargo clean -p sinota` after a bump. Run a plain `cargo clean` only in finished
  worktrees; in the main checkout it also removes `target/release/sinota`, which
  the user runs for manual tests.

No push, tag or release without an explicit request.

## Blockers

None.
