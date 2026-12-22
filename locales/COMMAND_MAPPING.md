# Command to Translation Key Mapping

This document maps all `Command` enum variants and `KeyAction` variants to their translation keys in `locales/*.yml`.

## Command Enum Variants

| Command Variant | Translation Key (short/long) | Notes |
|----------------|------------------------------|-------|
| `MoveUp` | `commands.short.move_up` / `commands.long.move_up` | |
| `MoveDown` | `commands.short.move_down` / `commands.long.move_down` | |
| `MoveLeft` | `commands.short.move_left` / `commands.long.move_left` | |
| `MoveRight` | `commands.short.move_right` / `commands.long.move_right` | |
| `MoveWordLeft` | `commands.short.move_word_left` / `commands.long.move_word_left` | |
| `MoveWordRight` | `commands.short.move_word_right` / `commands.long.move_word_right` | |
| `Home` | `commands.short.home` / `commands.long.home` | |
| `End` | `commands.short.end` / `commands.long.end` | |
| `DocumentHome` | `commands.short.document_home` / `commands.long.document_home` | |
| `DocumentEnd` | `commands.short.document_end` / `commands.long.document_end` | |
| `SelectPrevBlock` | `commands.short.select_prev_block` / `commands.long.select_prev_block` | |
| `SelectNextBlock` | `commands.short.select_next_block` / `commands.long.select_next_block` | |
| `MoveSelectionUp` | `commands.short.move_selection_up` / `commands.long.move_selection_up` | |
| `MoveSelectionDown` | `commands.short.move_selection_down` / `commands.long.move_selection_down` | |
| `ExtendSelectionLeft` | `commands.short.extend_selection_left` / `commands.long.extend_selection_left` | |
| `ExtendSelectionRight` | `commands.short.extend_selection_right` / `commands.long.extend_selection_right` | |
| `ExtendSelectionUp` | `commands.short.extend_selection_up` / `commands.long.extend_selection_up` | |
| `ExtendSelectionDown` | `commands.short.extend_selection_down` / `commands.long.extend_selection_down` | |
| `ExtendSelectionWordLeft` | `commands.short.extend_selection_word_left` / `commands.long.extend_selection_word_left` | |
| `ExtendSelectionWordRight` | `commands.short.extend_selection_word_right` / `commands.long.extend_selection_word_right` | |
| `ExtendSelectionHome` | `commands.short.extend_selection_home` / `commands.long.extend_selection_home` | |
| `ExtendSelectionEnd` | `commands.short.extend_selection_end` / `commands.long.extend_selection_end` | |
| `ExtendBlockSelectionUp` | `commands.short.extend_block_selection_up` / `commands.long.extend_block_selection_up` | |
| `ExtendBlockSelectionDown` | `commands.short.extend_block_selection_down` / `commands.long.extend_block_selection_down` | |
| `InsertText { text }` | `commands.short.insert_text` / `commands.long.insert_text` | Special case: `text == "\n"` → `insert_hard_line_break` |
| `DeleteBackward` | `commands.short.delete_backward` / `commands.long.delete_backward` | |
| `DeleteForward` | `commands.short.delete_forward` / `commands.long.delete_forward` | |
| `DeleteWordBackward` | `commands.short.delete_word_backward` / `commands.long.delete_word_backward` | |
| `DeleteWordForward` | `commands.short.delete_word_forward` / `commands.long.delete_word_forward` | |
| `DeleteSelection` | `commands.short.delete_selection` / `commands.long.delete_selection` | |
| `DeleteSelectionSubtree` | `commands.short.delete_selection_subtree` / `commands.long.delete_selection_subtree` | |
| `DeleteMultiBlockSelection` | `commands.short.delete_multi_block_selection` / `commands.long.delete_multi_block_selection` | |
| `ReplaceSelection { text }` | `commands.short.replace_selection` / `commands.long.replace_selection` | |
| `SplitBlock` | `commands.short.split_block` / `commands.long.split_block` | |
| `Indent` | `commands.short.indent` / `commands.long.indent` | |
| `Outdent` | `commands.short.outdent` / `commands.long.outdent` | |
| `IndentMultiBlockSelection` | `commands.short.indent_multi_block_selection` / `commands.long.indent_multi_block_selection` | |
| `OutdentMultiBlockSelection` | `commands.short.outdent_multi_block_selection` / `commands.long.outdent_multi_block_selection` | |
| `CopySelection` | `commands.short.copy_selection` / `commands.long.copy_selection` | |
| `CutSelection` | `commands.short.cut_selection` / `commands.long.cut_selection` | |
| `PasteFromClipboard` | `commands.short.paste_from_clipboard` / `commands.long.paste_from_clipboard` | |
| `CopyCodeBlockToClipboard` | `commands.short.copy_code_block_to_clipboard` / `commands.long.copy_code_block_to_clipboard` | |
| `CopyBlockSelection` | `commands.short.copy_block_selection` / `commands.long.copy_block_selection` | |
| `CutBlockSelection` | `commands.short.cut_block_selection` / `commands.long.cut_block_selection` | |
| `PasteBlocksFromClipboard` | `commands.short.paste_blocks_from_clipboard` / `commands.long.paste_blocks_from_clipboard` | |
| `CopyBlockReference` | `commands.short.copy_block_reference` / `commands.long.copy_block_reference` | |
| `EnterSelectionMode` | `commands.short.enter_selection_mode` / `commands.long.enter_selection_mode` | |
| `EnterEditFromSelection` | `commands.short.enter_edit_from_selection` / `commands.long.enter_edit_from_selection` | |
| `ClearSelection` | `commands.short.clear_selection` / `commands.long.clear_selection` | |
| `GoToPageProperty` | `commands.short.go_to_page_property` / `commands.long.go_to_page_property` | |
| `ToggleBlockCollapse` | `commands.short.toggle_block_collapse` / `commands.long.toggle_block_collapse` | |
| `ToggleNumberedList` | `commands.short.toggle_numbered_list` / `commands.long.toggle_numbered_list` | |
| `FollowLink` | `commands.short.follow_link` / `commands.long.follow_link` | |
| `FollowLinkInReferencePane` | `commands.short.follow_link_in_reference_pane` / `commands.long.follow_link_in_reference_pane` | Configurable; no default binding. |
| `OpenFirstLink` | `commands.short.open_first_link` / `commands.long.open_first_link` | |
| `OpenLinkAtIndex` | `commands.short.open_link_at_index` / `commands.long.open_link_at_index` | Uses `%{index}` placeholder |
| `ToggleJournalStream` | `commands.short.open_journal_stream` / `commands.long.open_journal_stream` | User-facing label reflects the keymap command name |
| `JumpToTodayAndEdit` | `commands.short.jump_to_today_and_edit` / `commands.long.jump_to_today_and_edit` | |
| `JumpToPreviousDay` | `commands.short.jump_to_previous_day` / `commands.long.jump_to_previous_day` | |
| `JumpToNextDay` | `commands.short.jump_to_next_day` / `commands.long.jump_to_next_day` | |
| `NavigateBack` | `commands.short.navigate_back` / `commands.long.navigate_back` | |
| `NavigateForward` | `commands.short.navigate_forward` / `commands.long.navigate_forward` | |
| `Undo` | `commands.short.undo` / `commands.long.undo` | |
| `Redo` | `commands.short.redo` / `commands.long.redo` | |
| `GitCommit` | `commands.short.git_commit` / `commands.long.git_commit` | |
| `GitPullRebase` | `commands.short.git_pull_rebase` / `commands.long.git_pull_rebase` | |
| `GitFetch` | `commands.short.git_fetch` / `commands.long.git_fetch` | |

## KeyAction Variants (App Actions)

| KeyAction Variant | Translation Key (short/long) | Notes |
|------------------|------------------------------|-------|
| `KeyAction::OpenQuickOpen` | `commands.short.open_quick_open` / `commands.long.open_quick_open` | |
| `KeyAction::OpenWorkspaceSwitcher` | `commands.short.open_workspace_switcher` / `commands.long.open_workspace_switcher` | |
| `KeyAction::OpenCommandList` | `commands.short.open_command_list` / `commands.long.open_command_list` | |
| `KeyAction::Quit` | `commands.short.quit` / `commands.long.quit` | |
| `KeyAction::None` | `commands.short.none` / `commands.long.none` | |
| `KeyAction::Command(cmd)` | See Command mapping above | |

## Modifier Keys

| Modifier | Translation Key | English | German |
|----------|----------------|---------|--------|
| Ctrl | `modifiers.ctrl` | "Ctrl" | "Strg" |
| Alt | `modifiers.alt` | "Alt" | "Alt" |
| Shift | `modifiers.shift` | "Shift" | "Umschalt" |

## Special Cases

### InsertText with Hard Line Break

When `InsertText { text }` has `text == "\n"`, use:
- Short: `commands.short.insert_hard_line_break`
- Long: `commands.long.insert_hard_line_break`

Otherwise, use:
- Short: `commands.short.insert_text`
- Long: `commands.long.insert_text`

## Commands Not in action_label()

The following commands exist in the `Command` enum but are not currently displayed in `action_label()`:

- `InsertPageLink { title }` — Not bound to a key, triggered by autocomplete
- `MergeWithPrevious` — Internal command, not directly bound
- `OpenTodayJournal` — Superseded by `JumpToTodayAndEdit`
- `OpenJournalDate { date }` — Internal command
- `OpenPreviousDay` — Internal command
- `OpenNextDay` — Internal command
- `JumpToJournalDate { date }` — Internal command
- `ExtendStreamUpward` — Internal command
- `ExtendStreamDownward` — Internal command
- `OpenPageByName { query }` — Internal command
- `OpenPageAndJumpToBlock { page_key, block_id }` — Internal command
- `SwitchWorkspace` — Internal command
- `ClickToPosition { block_id, char_offset }` — Mouse command

These commands do not need translation keys unless they are added to the keymap in the future.

## Usage in Code

The `action_label()` function in `src/ui/tui.rs` will be updated to use these translation keys:

```rust
use rust_i18n::t;

fn action_label(action: &KeyAction) -> String {
    match action {
        KeyAction::Command(command) => match command {
            Command::MoveUp => t!("commands.short.move_up"),
            Command::Undo => t!("commands.short.undo"),
            // ... etc.
        },
        KeyAction::OpenQuickOpen => t!("commands.short.open_quick_open"),
        // ... etc.
    }
}
```

For the command list dialog (`?`), use `commands.long.*` keys instead of `commands.short.*`.
