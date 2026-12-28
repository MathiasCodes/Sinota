# FIX-git-unreadable-folder — Do not commit unreadable files as deleted

Initiative: none · Risk: risky: can remove files from a shared repository

## Goal

A commit made by Sinota never deletes tracked files because their folder cannot be read. Today
they are probably committed and pushed as deleted, and other clones lose them with the next
pull. Since version 0.194.62, a workspace with such a folder can be opened, so this can be
reached with an ordinary commit, or without any input if
`git.auto_commit_push_on_autosave` is enabled.

## Context

- Specs: `spec/85-git-integration.md` §5.3 and §6.2
- Code: `commit_all_changes`, `build_scoped_commit_tree` and `has_stashable_changes` in
  `src/core/git/commands.rs`; `count_uncommitted` in `src/core/git/status.rs`
- Root cause, found by reading: libgit2 treats a folder which it cannot open like a missing one
  (`filesystem_iterator_frame_push` in `iterator.c`), so `Index::add_all` removes its files
  from the index. The callback of `add_all` can skip a path.
- The Git command line is not affected: `git stash push` stops with "Unable to process path"
  and changes nothing (tried out).

First write the test for criterion 1 and see it fail. If it passes without a change, stop and
report that.

## Acceptance Criteria

1. If a folder with tracked files cannot be read, a commit of other changes keeps these files
   in the tree and in the index as they were. This holds for a folder at any depth, and for
   one which can be listed but not entered.
2. Tracked files which are gone are still committed as deleted: a single file, a whole folder,
   and a folder replaced by a file.
3. If nothing else has changed, no commit is created.
4. The number of uncommitted changes, and the check whether changes have to be stashed, do not
   count such files as deleted.
5. A file whose absence cannot be determined for another reason than a missing permission
   counts as not certain too.
6. Without such folders, commits, counts and their speed stay as they are: files are looked at
   again only if libgit2 reports them as deleted.

## Tests

- `src/core/git/commands.rs` and `status.rs`, or their test modules: criteria 1 to 4 with
  folders of mode 000 and 600 (`Unreadable` in `src/core/permission_test_support.rs`,
  `#[cfg(unix)]`), and with a content root which is a subfolder of the repository.

## Out of Scope

- An alert about files which are not committed: the one at opening names the folder.
- What `git stash` or a rebase report about such a folder.
