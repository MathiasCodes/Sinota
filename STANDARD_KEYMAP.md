# Sinota Standard Keymap

Generated from Sinota's compiled command registry. This is a reference, not a product specification.

## Standard sequences

| Sequence | Command ID | Applicability | Classification |
| --- | --- | --- | --- |
| `?` | `open_help` | mode:select | Permanent alias |
| `Alt+0` | `open_link_10` | mode:select | Permanent alias |
| `Alt+1` | `open_link_1` | mode:select | Permanent alias |
| `Alt+2` | `open_link_2` | mode:select | Permanent alias |
| `Alt+3` | `open_link_3` | mode:select | Permanent alias |
| `Alt+4` | `open_link_4` | mode:select | Permanent alias |
| `Alt+5` | `open_link_5` | mode:select | Permanent alias |
| `Alt+6` | `open_link_6` | mode:select | Permanent alias |
| `Alt+7` | `open_link_7` | mode:select | Permanent alias |
| `Alt+8` | `open_link_8` | mode:select | Permanent alias |
| `Alt+9` | `open_link_9` | mode:select | Permanent alias |
| `Alt+Backspace` | `delete_word_backward` | mode:edit | Permanent alias |
| `Alt+C` | `copy_block_selection` | mode:select | Permanent alias |
| `Alt+C` | `copy_selection` | mode:edit, requires:character_selection | Permanent alias |
| `Alt+Down` | `move_selection_down` | mode:select | Standard binding |
| `Alt+Down` | `table_move_row_down` | table_editor:active_navigation | Standard binding |
| `Alt+Left` | `navigate_back` | surface:ordinary | Permanent alias |
| `Alt+Left` | `table_move_col_left` | table_editor:active_navigation | Standard binding |
| `Alt+Right` | `navigate_forward` | surface:ordinary | Permanent alias |
| `Alt+Right` | `table_move_col_right` | table_editor:active_navigation | Standard binding |
| `Alt+Up` | `move_selection_up` | mode:select | Standard binding |
| `Alt+Up` | `table_move_row_up` | table_editor:active_navigation | Standard binding |
| `Alt+V` | `paste_blocks_from_clipboard` | mode:select | Permanent alias |
| `Alt+V` | `paste_from_clipboard` | mode:edit | Permanent alias |
| `Alt+X` | `cut_block_selection` | mode:select | Permanent alias |
| `Alt+X` | `cut_selection` | mode:edit, requires:character_selection | Permanent alias |
| `Alt+a` | `table_cycle_alignment` | table_editor:active_navigation | Standard binding |
| `Backspace` | `delete_backward` | mode:edit, selection:none | Standard binding |
| `Backspace` | `delete_selection` | mode:edit, selection:character | Standard binding |
| `C` | `table_insert_col_left` | table_editor:active_navigation | Standard binding |
| `Ctrl+Backspace` | `delete_word_backward` | mode:edit | Standard binding |
| `Ctrl+C` | `copy_block_selection` | mode:select | Standard binding |
| `Ctrl+C` | `copy_selection` | mode:edit, requires:character_selection | Standard binding |
| `Ctrl+Delete` | `delete_word_forward` | mode:edit | Standard binding |
| `Ctrl+Down` | `jump_to_next_day` | view:journal | Standard binding |
| `Ctrl+End` | `document_end` | surface:ordinary | Standard binding |
| `Ctrl+F` | `open_page_search` | view:single, view:block_excerpt, view:journal | Standard binding |
| `Ctrl+Home` | `document_home` | surface:ordinary | Standard binding |
| `Ctrl+Insert` | `copy_block_selection` | mode:select | Permanent alias |
| `Ctrl+Insert` | `copy_selection` | mode:edit, requires:character_selection | Permanent alias |
| `Ctrl+J` | `insert_newline` | mode:edit | Standard binding |
| `Ctrl+K 0` | `open_link_10` | mode:select | Standard binding |
| `Ctrl+K 1` | `open_link_1` | mode:select | Standard binding |
| `Ctrl+K 2` | `open_link_2` | mode:select | Standard binding |
| `Ctrl+K 3` | `open_link_3` | mode:select | Standard binding |
| `Ctrl+K 4` | `open_link_4` | mode:select | Standard binding |
| `Ctrl+K 5` | `open_link_5` | mode:select | Standard binding |
| `Ctrl+K 6` | `open_link_6` | mode:select | Standard binding |
| `Ctrl+K 7` | `open_link_7` | mode:select | Standard binding |
| `Ctrl+K 8` | `open_link_8` | mode:select | Standard binding |
| `Ctrl+K 9` | `open_link_9` | mode:select | Standard binding |
| `Ctrl+K Down` | `scroll_reference_pane_down` | surface:ordinary | Standard binding |
| `Ctrl+K Enter` | `open_actionable_target_in_reference_pane` | mode:edit, mode:select | Standard binding |
| `Ctrl+K Left` | `navigate_back` | surface:ordinary | Standard binding |
| `Ctrl+K Right` | `navigate_forward` | surface:ordinary | Standard binding |
| `Ctrl+K Tab` | `focus_other_pane` | surface:ordinary | Standard binding |
| `Ctrl+K Up` | `scroll_reference_pane_up` | surface:ordinary | Standard binding |
| `Ctrl+K a` | `dismiss_alerts` | surface:ordinary | Standard binding |
| `Ctrl+K b` | `copy_block_reference` | mode:select | Standard binding |
| `Ctrl+K c` | `close_reference_pane` | surface:ordinary | Standard binding |
| `Ctrl+K d` | `open_delete_page_dialog` | page_kind:normal, page_kind:journal | Standard binding |
| `Ctrl+K e` | `open_block_excerpt` | surface:ordinary | Standard binding |
| `Ctrl+K g c` | `git_commit` | surface:ordinary | Standard binding |
| `Ctrl+K g f` | `git_fetch` | surface:ordinary | Standard binding |
| `Ctrl+K g p` | `git_pull_rebase` | surface:ordinary | Standard binding |
| `Ctrl+K i` | `insert_template` | mode:edit, mode:select | Standard binding |
| `Ctrl+K j` | `jump_to_today_and_edit` | surface:ordinary, view:journal | Standard binding |
| `Ctrl+K j` | `open_journal_stream` | surface:ordinary, view:not_journal | Standard binding |
| `Ctrl+K k` | `copy_code_block_to_clipboard` | requires:fenced_code_block | Standard binding |
| `Ctrl+K m` | `open_move_page_to_workspace_dialog` | page_kind:normal | Standard binding |
| `Ctrl+K o` | `open_current_target_in_reference_pane` | surface:ordinary | Standard binding |
| `Ctrl+K p` | `goto_page_property` | surface:ordinary | Standard binding |
| `Ctrl+K r` | `open_rename_page_dialog` | page_kind:normal | Standard binding |
| `Ctrl+K s` | `open_table_editor` | mode:select, table_editor:inactive | Standard binding |
| `Ctrl+K t` | `open_tasks_overview` | surface:ordinary | Standard binding |
| `Ctrl+K w` | `open_workspace_switcher` | surface:ordinary | Standard binding |
| `Ctrl+K z e` | `finish_task_tracking` | mode:edit, mode:select, view:single, view:journal, view:tasks_overview | Standard binding |
| `Ctrl+K z p` | `pause_task_tracking` | mode:edit, mode:select, view:single, view:journal, view:tasks_overview | Standard binding |
| `Ctrl+K z s` | `start_task_tracking` | mode:edit, mode:select, view:single, view:journal, view:tasks_overview | Standard binding |
| `Ctrl+Left` | `move_word_left` | mode:edit | Standard binding |
| `Ctrl+O` | `open_actionable_target` | mode:edit, mode:select | Standard binding |
| `Ctrl+P` | `open_quick_open` | surface:ordinary | Standard binding |
| `Ctrl+Q` | `quit` | surface:ordinary | Standard binding |
| `Ctrl+Right` | `move_word_right` | mode:edit | Standard binding |
| `Ctrl+Shift+Left` | `extend_selection_word_left` | mode:edit | Standard binding |
| `Ctrl+Shift+Right` | `extend_selection_word_right` | mode:edit | Standard binding |
| `Ctrl+T` | `cycle_task_status` | mode:edit, mode:select | Standard binding |
| `Ctrl+Up` | `jump_to_previous_day` | view:journal | Standard binding |
| `Ctrl+V` | `paste_blocks_from_clipboard` | mode:select | Standard binding |
| `Ctrl+V` | `paste_from_clipboard` | mode:edit | Standard binding |
| `Ctrl+X` | `cut_block_selection` | mode:select | Standard binding |
| `Ctrl+X` | `cut_selection` | mode:edit, requires:character_selection | Standard binding |
| `Ctrl+Y` | `redo` | surface:ordinary | Standard binding |
| `Ctrl+Z` | `undo` | surface:ordinary | Standard binding |
| `Delete` | `delete_forward` | mode:edit, selection:none | Standard binding |
| `Delete` | `delete_multi_block_selection` | mode:select, requires:multi_block_selection | Standard binding |
| `Delete` | `delete_selection` | mode:edit, selection:character | Standard binding |
| `Delete` | `delete_selection_subtree` | mode:select, selection:single | Standard binding |
| `Down` | `move_down` | mode:edit | Standard binding |
| `Down` | `select_next_block` | mode:select | Standard binding |
| `Down` | `table_move_cursor_down` | table_editor:active_navigation | Standard binding |
| `End` | `end` | mode:edit, mode:select | Standard binding |
| `Enter` | `confirm_delete_page` | dialog:delete_confirmation | Standard binding |
| `Enter` | `enter_edit_from_selection` | mode:select, view:single, view:journal | Standard binding |
| `Enter` | `open_task_source_from_selection` | mode:select, view:tasks_overview | Standard binding |
| `Enter` | `split_block` | mode:edit | Standard binding |
| `Enter` | `table_enter_cell_edit` | table_editor:active_navigation | Standard binding |
| `Esc` | `clear_selection` | mode:select | Standard binding |
| `Esc` | `enter_selection_mode` | mode:edit | Standard binding |
| `Esc` | `table_close_editor` | table_editor:active_navigation | Standard binding |
| `F1` | `open_help` | surface:ordinary | Standard binding |
| `F3` | `find_next_match` | input_owner:view_search | Standard binding |
| `Home` | `home` | mode:edit, mode:select | Standard binding |
| `Left` | `collapse_block` | mode:select, view:single, view:journal, view:tasks_overview | Standard binding |
| `Left` | `move_left` | mode:edit | Standard binding |
| `Left` | `table_move_cursor_left` | table_editor:active_navigation | Standard binding |
| `PageDown` | `select_page_down` | mode:select | Standard binding |
| `PageUp` | `select_page_up` | mode:select | Standard binding |
| `R` | `table_insert_row_above` | table_editor:active_navigation | Standard binding |
| `Right` | `expand_block` | mode:select, view:single, view:journal, view:tasks_overview | Standard binding |
| `Right` | `move_right` | mode:edit | Standard binding |
| `Right` | `table_move_cursor_right` | table_editor:active_navigation | Standard binding |
| `Shift+Down` | `extend_block_selection_down` | mode:select | Standard binding |
| `Shift+Down` | `extend_selection_down` | mode:edit | Standard binding |
| `Shift+Enter` | `insert_newline` | mode:edit, best_effort | Permanent alias |
| `Shift+F3` | `find_previous_match` | input_owner:view_search | Standard binding |
| `Shift+Left` | `extend_selection_left` | mode:edit | Standard binding |
| `Shift+Right` | `extend_selection_right` | mode:edit | Standard binding |
| `Shift+Tab` | `outdent_block` | mode:edit, mode:select, selection:single | Standard binding |
| `Shift+Tab` | `outdent_multi_block_selection` | mode:select, requires:multi_block_selection | Standard binding |
| `Shift+Tab` | `table_prev_cell` | table_editor:active_navigation | Standard binding |
| `Shift+Up` | `extend_block_selection_up` | mode:select | Standard binding |
| `Shift+Up` | `extend_selection_up` | mode:edit | Standard binding |
| `Tab` | `indent_block` | mode:edit, mode:select, selection:single | Standard binding |
| `Tab` | `indent_multi_block_selection` | mode:select, requires:multi_block_selection | Standard binding |
| `Tab` | `table_next_cell` | table_editor:active_navigation | Standard binding |
| `Up` | `move_up` | mode:edit | Standard binding |
| `Up` | `select_prev_block` | mode:select | Standard binding |
| `Up` | `table_move_cursor_up` | table_editor:active_navigation | Standard binding |
| `X` | `table_delete_col` | table_editor:active_navigation | Standard binding |
| `c` | `table_insert_col_right` | table_editor:active_navigation | Standard binding |
| `c` | `toggle_task_completed` | surface:ordinary, mode:select, view:tasks_overview | Standard binding |
| `d` | `open_task_due_dialog` | surface:ordinary, mode:select, view:tasks_overview | Standard binding |
| `g` | `toggle_task_grouping` | surface:ordinary, mode:select, view:tasks_overview | Standard binding |
| `p` | `open_task_priority_dialog` | surface:ordinary, mode:select, view:tasks_overview | Standard binding |
| `r` | `table_insert_row_below` | table_editor:active_navigation | Standard binding |
| `x` | `table_delete_row` | table_editor:active_navigation | Standard binding |

## Input-normalization identities

These identities normalize terminal input before matching. They do not create hidden standard bindings.

| Input identity | Canonical key | Notes |
| --- | --- | --- |
| Native Backspace | `Backspace` | Preserves distinguishable modifiers. |
| U+0008 Backspace form | `Backspace` | Only when delivered as a Backspace form; explicit Ctrl+h stays Ctrl+h. |
| U+007F Backspace form | `Backspace` | Only when delivered as a Backspace form; Ctrl+Delete remains distinct. |
| Esc configuration spelling | `Escape` | Esc and Escape name one configurable key. |
