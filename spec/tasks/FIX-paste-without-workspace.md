# FIX-paste-without-workspace — Paste text while the workspace is disconnected

Initiative: none · Risk: normal: no file is written; the paste keeps its transaction

## Goal

Pasting text into a page of a mount works while the drive of the workspace is disconnected.

## Context

- Specs: `spec/96-file-reload.md` §4.2
- Code: `try_paste_clipboard_image` (`src/core/commands/clipboard.rs`)
- Cause: the folder for images is resolved before the clipboard is asked for an image. With
  the workspace, `mounts.toml` is gone, so this fails for a page of a mount, and the failure
  ends the command for text as well. The result does not say that nothing was changed, so the
  page is marked as unsaved.
- Reproduced with text and with an image in the clipboard: "Failed to resolve page asset
  root: mount alias 'kb' not found", the text of the block is unchanged and the page is dirty.

## Acceptance Criteria

1. In the reproduction, text is pasted like at any other time, as one step for Undo.
2. An image fails with an alert. The block is unchanged, the page does not become dirty and
   nothing is written.
3. Saving an image which fails for another reason does not make the page dirty either.
4. Pasting images and text into pages of connected mounts and of the workspace is unchanged.

## Tests

- Beside `paste_image_on_page_of_a_disconnected_mount_writes_nothing` in
  `src/core/commands/tests/clipboard_tests/mounted_image_paste_tests.rs`.

## Out of Scope

- Saving pages of a connected mount while the workspace is disconnected.
