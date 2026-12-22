use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use crate::app::runtime::state::AppRuntimeState;
use crate::core::autocomplete::{
    page_link_suggestions_with_meta_with_index_limited, property_key_suggestions,
    property_value_suggestions, visible_tag_suggestions,
};
use crate::core::commands::{
    Command, CommandExecutor, CommandResult, EditorMode, Invalidation, InvalidationSet,
    PropertyAutocompleteKind,
};
use crate::core::cursor::Cursor;
use crate::core::index::LinkIndex;
use crate::core::view_mode::parse_journal_date;
use crate::core::workspace_ui_state::{RecentTarget, WorkspaceUiState};
use crate::ui::autocomplete::{PageLinkAutocompleteUiState, move_selection_wrapping};
use crate::ui::input::{NormalizedKey, NormalizedKeyCode, is_printable_char};
use crate::ui::quick_open::{QuickOpenResult, QuickOpenState};

pub(crate) fn dispatch_quick_open_key_event(
    normalized: &NormalizedKey,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    link_index: &Rc<RefCell<LinkIndex>>,
    quick_open: &mut QuickOpenState,
    workspace_dir: &std::path::Path,
) -> bool {
    if !quick_open.is_open() {
        return false;
    }

    match (&normalized.code, &normalized.modifiers) {
        (NormalizedKeyCode::Escape, _) => {
            quick_open.close();
        }
        (NormalizedKeyCode::Char('k'), m) if m.ctrl && !m.alt => {
            quick_open.close();
        }
        (NormalizedKeyCode::Char('p'), m) if m.alt && !m.ctrl && !m.shift => {
            if let Some(page_key) = quick_open.selected_page_for_pinning().cloned()
                && quick_open.pin_page(page_key)
            {
                if let Err(error) = save_quick_open_ui_state(quick_open, workspace_dir) {
                    runtime_state.flash_message = Some(format!(
                        "Warning: Could not save Quick Open pins: {}",
                        error
                    ));
                    runtime_state.flash_pending_clear = true;
                } else {
                    let index_ref = link_index.borrow();
                    quick_open.refresh_with_index(&executor.document, Some(&index_ref));
                }
            }
        }
        (NormalizedKeyCode::Char('u'), m) if m.alt && !m.ctrl && !m.shift => {
            if let Some(page_key) = quick_open.selected_page_for_pinning().cloned()
                && quick_open.unpin_page(&page_key)
            {
                if let Err(error) = save_quick_open_ui_state(quick_open, workspace_dir) {
                    runtime_state.flash_message = Some(format!(
                        "Warning: Could not save Quick Open pins: {}",
                        error
                    ));
                    runtime_state.flash_pending_clear = true;
                } else {
                    let index_ref = link_index.borrow();
                    quick_open.refresh_with_index(&executor.document, Some(&index_ref));
                }
            }
        }
        (NormalizedKeyCode::Up, m) if m.alt && !m.ctrl && !m.shift => {
            if let Some(page_key) = quick_open.move_selected_pinned_page(-1) {
                if let Err(error) = save_quick_open_ui_state(quick_open, workspace_dir) {
                    runtime_state.flash_message = Some(format!(
                        "Warning: Could not save Quick Open pins: {}",
                        error
                    ));
                    runtime_state.flash_pending_clear = true;
                } else {
                    let index_ref = link_index.borrow();
                    quick_open.refresh_with_index(&executor.document, Some(&index_ref));
                    quick_open.select_page_result(&page_key);
                }
            }
        }
        (NormalizedKeyCode::Down, m) if m.alt && !m.ctrl && !m.shift => {
            if let Some(page_key) = quick_open.move_selected_pinned_page(1) {
                if let Err(error) = save_quick_open_ui_state(quick_open, workspace_dir) {
                    runtime_state.flash_message = Some(format!(
                        "Warning: Could not save Quick Open pins: {}",
                        error
                    ));
                    runtime_state.flash_pending_clear = true;
                } else {
                    let index_ref = link_index.borrow();
                    quick_open.refresh_with_index(&executor.document, Some(&index_ref));
                    quick_open.select_page_result(&page_key);
                }
            }
        }
        (NormalizedKeyCode::Enter, m) if !m.ctrl && !m.alt => {
            // Shift+Enter is the explicit Quick Open reference-open action.
            let open_in_reference = m.shift;
            // The picker already identifies existing pages and virtual results.
            // Core commands conservatively classify these opens as mutating,
            // even when they only navigate. Keep that classification for any
            // unknown/missing destination; override it only for known no-ops.
            let known_no_document_mutation = match quick_open.selected_result() {
                Some(
                    QuickOpenResult::Tag { .. }
                    | QuickOpenResult::PropertyKey { .. }
                    | QuickOpenResult::PropertyValue { .. }
                    | QuickOpenResult::PageTagValue { .. },
                ) => true,
                Some(
                    QuickOpenResult::Page { page_key, .. }
                    | QuickOpenResult::PinnedPage { page_key, .. },
                )
                | Some(QuickOpenResult::RecentTarget {
                    target: RecentTarget::Page { page_key },
                    ..
                }) => executor
                    .document
                    .get_page(page_key)
                    .is_some_and(|page| !executor.document.displayed_root_blocks(page).is_empty()),
                Some(QuickOpenResult::Block {
                    page_key, block_id, ..
                }) => {
                    if page_key.is_journal() {
                        executor.document.get_page(page_key).is_some_and(|page| {
                            !executor.document.displayed_root_blocks(page).is_empty()
                        })
                    } else {
                        let mut parent = executor
                            .document
                            .get_block(block_id)
                            .and_then(|block| block.parent);
                        let mut collapsed = false;
                        while let Some(parent_id) = parent {
                            let Some(block) = executor.document.get_block(&parent_id) else {
                                break;
                            };
                            collapsed |= block.collapsed;
                            parent = block.parent;
                        }
                        !collapsed
                            && executor
                                .document
                                .get_page(page_key)
                                .is_some_and(|page| !page.root_blocks.is_empty())
                    }
                }
                _ => false,
            };
            let mut command_handled = false;
            macro_rules! run_command {
                ($command:expr) => {{
                    command_handled = true;
                    run_quick_open_command(
                        $command,
                        known_no_document_mutation,
                        executor,
                        runtime_state,
                    )
                }};
            }
            let result = if let Some(selected) = quick_open.selected_result() {
                match selected {
                    QuickOpenResult::PinnedPage { page_key, .. } if open_in_reference => {
                        run_command!(Command::OpenPageByNameInReferencePane {
                            query: page_key.as_str().to_string(),
                            mount_alias: None,
                        })
                    }
                    QuickOpenResult::PinnedPage { page_key, .. } => {
                        let query = page_key.as_str().to_string();
                        run_command!(Command::OpenPageByName { query })
                    }
                    QuickOpenResult::RecentTarget {
                        target: RecentTarget::Page { page_key },
                        ..
                    } if open_in_reference => {
                        run_command!(Command::OpenPageByNameInReferencePane {
                            query: page_key.as_str().to_string(),
                            mount_alias: None,
                        })
                    }
                    // Virtual/source-backed targets remain deferred to SVR-6.
                    QuickOpenResult::RecentTarget { .. }
                    | QuickOpenResult::Tag { .. }
                    | QuickOpenResult::PropertyKey { .. }
                    | QuickOpenResult::PropertyValue { .. }
                    | QuickOpenResult::PageTagValue { .. }
                    | QuickOpenResult::Block { .. }
                        if open_in_reference =>
                    {
                        CommandResult::success(InvalidationSet::new())
                    }
                    QuickOpenResult::RecentTarget { target, .. } => {
                        executor.save_current_view_state(runtime_state.viewport.scroll_offset());
                        executor.activate_view_target(&target.to_view_target())
                    }
                    QuickOpenResult::Page { page_key, .. }
                        if open_in_reference && page_key.is_journal() =>
                    {
                        parse_journal_date(page_key.as_str())
                            .map(|date| {
                                let needs_materialization =
                                    executor.document.get_page(page_key).is_none_or(|page| {
                                        executor.document.displayed_root_blocks(page).is_empty()
                                    });
                                let mut result =
                                    executor.execute_open_journal_at_date_in_reference_pane(date);
                                if result.success {
                                    result.shared_document_mutation = Some(needs_materialization);
                                }
                                result
                            })
                            .unwrap_or_else(|| {
                                run_command!(Command::OpenPageByNameInReferencePane {
                                    query: quick_open.selected_query(),
                                    mount_alias: None,
                                })
                            })
                    }
                    QuickOpenResult::Page { .. } if open_in_reference => {
                        run_command!(Command::OpenPageByNameInReferencePane {
                            query: quick_open.selected_query(),
                            mount_alias: None,
                        })
                    }
                    QuickOpenResult::Page { page_key, .. } => {
                        if page_key.is_journal() {
                            if let Some(date) = parse_journal_date(page_key.as_str()) {
                                run_command!(Command::OpenJournalAtDate { date })
                            } else {
                                let query = quick_open.selected_query();
                                run_command!(Command::OpenPageByName { query })
                            }
                        } else {
                            let query = quick_open.selected_query();
                            run_command!(Command::OpenPageByName { query })
                        }
                    }
                    QuickOpenResult::Tag { display_name, .. } => {
                        run_command!(Command::OpenPageByName {
                            query: display_name.clone(),
                        })
                    }
                    QuickOpenResult::PropertyKey { property_key, .. } => {
                        run_command!(Command::OpenPageByName {
                            query: format!("property:{property_key}"),
                        })
                    }
                    QuickOpenResult::PropertyValue {
                        property_key,
                        property_value,
                        ..
                    } => run_command!(Command::OpenPageByName {
                        query: format!("property:{property_key}/{property_value}"),
                    }),
                    QuickOpenResult::PageTagValue {
                        canonical_value, ..
                    } => run_command!(Command::OpenPageByName {
                        query: format!("property:tags/{canonical_value}"),
                    }),
                    QuickOpenResult::CreateNewPage { title } if open_in_reference => {
                        run_command!(Command::OpenPageByNameInReferencePane {
                            query: title.clone(),
                            mount_alias: None,
                        })
                    }
                    QuickOpenResult::CreateNewPage { title } => {
                        run_command!(Command::OpenPageByName {
                            query: title.clone(),
                        })
                    }
                    QuickOpenResult::Block {
                        page_key, block_id, ..
                    } => {
                        if page_key.is_journal() {
                            if let Some(date) = parse_journal_date(page_key.as_str()) {
                                let result = run_command!(Command::JumpToJournalDate { date });

                                if result.success {
                                    if executor.expand_collapsed_ancestors_for_block(*block_id) {
                                        // The expansion happens after the command boundary;
                                        // refresh both panes only when it changed the document.
                                        runtime_state
                                            .invalidate_pane_viewports_after_document_mutation();
                                        runtime_state
                                            .refresh_pane_searches_after_document_mutation(
                                                executor,
                                            );
                                    }
                                    executor.set_editor_mode(EditorMode::Edit {
                                        cursor: Cursor::new(*block_id, 0),
                                        char_selection: None,
                                    });
                                    executor.leave_hidden_frontmatter();
                                }

                                result
                            } else {
                                run_command!(Command::OpenPageAndJumpToBlock {
                                    page_key: page_key.clone(),
                                    block_id: *block_id,
                                })
                            }
                        } else {
                            run_command!(Command::OpenPageAndJumpToBlock {
                                page_key: page_key.clone(),
                                block_id: *block_id,
                            })
                        }
                    }
                }
            } else {
                let query = quick_open.selected_query();
                run_command!(Command::OpenPageByName { query })
            };

            if !command_handled {
                runtime_state
                    .wrap_cache
                    .apply_invalidations(&result.invalidations);
                runtime_state
                    .highlight_cache
                    .apply_invalidations(&result.invalidations);
                runtime_state
                    .stream_cache
                    .apply_invalidations(&result.invalidations, &executor.document);
                // The journal reference helper is not a Command. Only a newly
                // materialized day changes the shared document.
                if result.success && result.shared_document_mutation == Some(true) {
                    runtime_state.invalidate_pane_viewports_after_document_mutation();
                    runtime_state.refresh_pane_searches_after_document_mutation(executor);
                }
                if result
                    .invalidations
                    .invalidations
                    .iter()
                    .any(|inv| matches!(inv, Invalidation::Viewport))
                {
                    runtime_state.viewport.invalidate_cache();
                }
                if result.success {
                    if let Some(scroll_top) = result.restored_scroll_top {
                        runtime_state.viewport.set_scroll_offset(scroll_top);
                    }
                    runtime_state.page_search.sync_view(executor);
                }
                if result.success
                    && result
                        .invalidations
                        .invalidations
                        .iter()
                        .any(|inv| matches!(inv, Invalidation::Block(_) | Invalidation::Viewport))
                {
                    runtime_state.last_change_time = Some(Instant::now());
                }
                std::mem::swap(&mut executor.wrap_cache, &mut runtime_state.wrap_cache);
            }
            if result.success
                && let Err(error) =
                    record_recent_target_if_eligible(executor, quick_open, workspace_dir)
            {
                runtime_state.flash_message = Some(format!(
                    "Warning: Could not save Quick Open history: {}",
                    error
                ));
                runtime_state.flash_pending_clear = true;
            }
            quick_open.close();
        }
        (NormalizedKeyCode::Up, _) => {
            quick_open.move_selection(-1);
        }
        (NormalizedKeyCode::Down, _) => {
            quick_open.move_selection(1);
        }
        (NormalizedKeyCode::Left, m) if !m.ctrl && !m.alt && !m.shift => {
            quick_open.move_input_left();
        }
        (NormalizedKeyCode::Right, m) if !m.ctrl && !m.alt && !m.shift => {
            quick_open.move_input_right();
        }
        (NormalizedKeyCode::Home, m) if !m.ctrl && !m.alt => {
            quick_open.move_input_home();
        }
        (NormalizedKeyCode::End, m) if !m.ctrl && !m.alt => {
            quick_open.move_input_end();
        }
        (NormalizedKeyCode::Delete, _) => {
            let index_ref = link_index.borrow();
            quick_open.delete_with_index(&executor.document, Some(&index_ref));
        }
        (NormalizedKeyCode::Backspace, _) => {
            let index_ref = link_index.borrow();
            quick_open.backspace_with_index(&executor.document, Some(&index_ref));
        }
        (NormalizedKeyCode::Char(c), m) => {
            let is_normal_typing = !m.ctrl && !m.alt;
            let is_shift_only = m.shift && !m.ctrl && !m.alt;
            let is_altgr = m.ctrl && m.alt;

            if (is_normal_typing || is_shift_only || is_altgr) && is_printable_char(*c) {
                let index_ref = link_index.borrow();
                quick_open.insert_char_with_index(*c, &executor.document, Some(&index_ref));
            }
        }
        _ => {}
    }

    true
}

/// Use the same execution and integration stages as ordinary command dispatch;
/// Quick Open retains ownership of its own recent list and overlay lifecycle.
fn run_quick_open_command(
    command: Command,
    known_no_document_mutation: bool,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) -> CommandResult {
    use crate::app::runtime::command_execution as boundary;
    let mut execution = boundary::execute_command(&command, executor, runtime_state);
    if execution.result.success && known_no_document_mutation {
        execution.result.shared_document_mutation = Some(false);
    }
    boundary::log_command_end(&execution);
    boundary::integrate_command_result(&command, &execution, executor, runtime_state);
    let mut should_render = false;
    boundary::complete_command(&execution, executor, runtime_state, &mut should_render);
    boundary::log_slow_command(&execution);
    execution.result
}

pub(crate) fn record_recent_target_if_eligible(
    executor: &CommandExecutor,
    quick_open: &mut QuickOpenState,
    workspace_dir: &std::path::Path,
) -> std::io::Result<()> {
    let Some(target) = RecentTarget::from_view_target(&executor.current_view_target()) else {
        return Ok(());
    };

    quick_open.record_recent_target(target);
    save_quick_open_ui_state(quick_open, workspace_dir)
}

pub(crate) fn save_quick_open_ui_state(
    quick_open: &QuickOpenState,
    workspace_dir: &std::path::Path,
) -> std::io::Result<()> {
    let ui_state = WorkspaceUiState {
        quick_open_pinned_pages: quick_open.pinned_pages().to_vec(),
        quick_open_recent_targets: quick_open.recent_targets().to_vec(),
        ..Default::default()
    };
    ui_state.save(workspace_dir)
}

pub(crate) fn dispatch_page_link_autocomplete_key_event(
    normalized: &NormalizedKey,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    link_index: &Rc<RefCell<LinkIndex>>,
    autocomplete_ui: &mut PageLinkAutocompleteUiState,
    should_render: &mut bool,
) -> bool {
    executor.refresh_page_link_autocomplete();
    executor.refresh_property_autocomplete();
    executor.refresh_tag_autocomplete();
    executor.refresh_content_block_key_autocomplete(false);
    if executor.page_link_autocomplete.is_some() {
        autocomplete_ui.sync(&executor.page_link_autocomplete);
    } else if executor.property_autocomplete.is_some() {
        autocomplete_ui.sync_property(&executor.property_autocomplete);
    } else if let Some(state) = executor.content_block_key_autocomplete.as_ref() {
        autocomplete_ui.sync(&Some(crate::core::commands::PageLinkAutocompleteState {
            block_id: state.block_id,
            start_offset: state.line_start,
            query: state.query.clone(),
        }));
    } else if executor.tag_autocomplete.is_some() {
        autocomplete_ui.sync_tag(&executor.tag_autocomplete);
    } else {
        autocomplete_ui.sync(&None);
    }

    let mut handled_autocomplete = false;
    if let Some(state) = executor.page_link_autocomplete.clone()
        && matches!(executor.editor_mode(), EditorMode::Edit { .. })
    {
        match normalized.code {
            NormalizedKeyCode::Escape => {
                executor.disable_page_link_autocomplete();
                handled_autocomplete = true;
                *should_render = true;
            }
            NormalizedKeyCode::Up | NormalizedKeyCode::Down => {
                let mut suggestions = Vec::new();
                if !state.query.is_empty() {
                    let result = page_link_suggestions_with_meta_with_index_limited(
                        &executor.document,
                        &link_index.borrow(),
                        &state.query,
                        state.block_id,
                        10,
                    );
                    suggestions = result.suggestions;
                }
                if !suggestions.is_empty() {
                    let direction = if matches!(normalized.code, NormalizedKeyCode::Up) {
                        -1
                    } else {
                        1
                    };
                    autocomplete_ui.selected = move_selection_wrapping(
                        autocomplete_ui.selected,
                        direction,
                        suggestions.len(),
                    );
                }
                handled_autocomplete = true;
                *should_render = true;
            }
            NormalizedKeyCode::Enter
                if !normalized.modifiers.shift
                    && !normalized.modifiers.ctrl
                    && !normalized.modifiers.alt =>
            {
                // Only handle plain Enter in autocomplete.
                if state.query.is_empty() {
                    executor.disable_page_link_autocomplete();
                } else {
                    let result = page_link_suggestions_with_meta_with_index_limited(
                        &executor.document,
                        &link_index.borrow(),
                        &state.query,
                        state.block_id,
                        10,
                    );
                    let suggestions = result.suggestions;
                    let title = if suggestions.is_empty() {
                        state.query.clone()
                    } else {
                        let index = autocomplete_ui.selected.min(suggestions.len() - 1);
                        let selected = &suggestions[index];
                        match selected.kind {
                            crate::core::autocomplete::PageLinkSuggestionKind::CreateNew => {
                                state.query.clone()
                            }
                            crate::core::autocomplete::PageLinkSuggestionKind::Existing
                            | crate::core::autocomplete::PageLinkSuggestionKind::Alias => {
                                selected.title.clone()
                            }
                        }
                    };
                    apply_autocomplete_command(
                        executor,
                        runtime_state,
                        Command::InsertPageLink { title },
                    );
                    handled_autocomplete = true;
                    *should_render = true;
                }
            }
            NormalizedKeyCode::Char(']') => {
                executor.disable_page_link_autocomplete();
                handled_autocomplete = true;
                *should_render = true;
            }
            _ => {}
        }
    }

    if handled_autocomplete {
        return true;
    }

    if let Some(state) = executor.property_autocomplete.clone()
        && matches!(executor.editor_mode(), EditorMode::Edit { .. })
    {
        match normalized.code {
            NormalizedKeyCode::Escape => {
                executor.disable_property_autocomplete();
                handled_autocomplete = true;
                *should_render = true;
            }
            NormalizedKeyCode::Up | NormalizedKeyCode::Down => {
                let suggestions = property_suggestions(executor, link_index, &state);
                if !suggestions.is_empty() {
                    let direction = if matches!(normalized.code, NormalizedKeyCode::Up) {
                        -1
                    } else {
                        1
                    };
                    autocomplete_ui.selected = move_selection_wrapping(
                        autocomplete_ui.selected,
                        direction,
                        suggestions.len(),
                    );
                }
                handled_autocomplete = true;
                *should_render = true;
            }
            NormalizedKeyCode::Enter
                if !normalized.modifiers.shift
                    && !normalized.modifiers.ctrl
                    && !normalized.modifiers.alt =>
            {
                let suggestions = property_suggestions(executor, link_index, &state);
                if suggestions.is_empty() {
                    executor.disable_property_autocomplete();
                } else {
                    let index = autocomplete_ui.selected.min(suggestions.len() - 1);
                    let replacement = match state.kind {
                        PropertyAutocompleteKind::Key => {
                            let has_delimiter = executor
                                .document
                                .get_block(&state.block_id)
                                .map(|block| block.text_content().contains("::"))
                                .unwrap_or(false);
                            if state.prefix {
                                format!("{}:: ", suggestions[index])
                            } else if has_delimiter {
                                suggestions[index].clone()
                            } else {
                                format!("{}:: ", suggestions[index])
                            }
                        }
                        PropertyAutocompleteKind::Value => suggestions[index].clone(),
                    };
                    apply_autocomplete_command(
                        executor,
                        runtime_state,
                        Command::InsertPropertyAutocomplete { replacement },
                    );
                }
                handled_autocomplete = true;
                *should_render = true;
            }
            _ => {}
        }
    }

    if handled_autocomplete {
        return true;
    }

    if let Some(state) = executor.content_block_key_autocomplete.clone()
        && matches!(executor.editor_mode(), EditorMode::Edit { .. })
    {
        let suggestions = content_block_key_suggestions_for_state(executor, &state);
        match normalized.code {
            NormalizedKeyCode::Escape => {
                executor.disable_content_block_key_autocomplete();
                *should_render = true;
                return true;
            }
            NormalizedKeyCode::Up | NormalizedKeyCode::Down => {
                if !suggestions.is_empty() {
                    let direction = if matches!(normalized.code, NormalizedKeyCode::Up) {
                        -1
                    } else {
                        1
                    };
                    autocomplete_ui.selected = move_selection_wrapping(
                        autocomplete_ui.selected,
                        direction,
                        suggestions.len(),
                    );
                }
                *should_render = true;
                return true;
            }
            NormalizedKeyCode::Enter
                if !normalized.modifiers.shift
                    && !normalized.modifiers.ctrl
                    && !normalized.modifiers.alt =>
            {
                if let Some(selected) = suggestions.get(
                    autocomplete_ui
                        .selected
                        .min(suggestions.len().saturating_sub(1)),
                ) {
                    apply_autocomplete_command(
                        executor,
                        runtime_state,
                        Command::InsertContentBlockKeyAutocomplete {
                            replacement: selected.clone(),
                        },
                    );
                } else {
                    executor.disable_content_block_key_autocomplete();
                }
                *should_render = true;
                return true;
            }
            _ => {}
        }
    }

    if let Some(state) = executor.tag_autocomplete.clone()
        && matches!(executor.editor_mode(), EditorMode::Edit { .. })
    {
        match normalized.code {
            NormalizedKeyCode::Escape => {
                executor.disable_tag_autocomplete();
                handled_autocomplete = true;
                *should_render = true;
            }
            NormalizedKeyCode::Up | NormalizedKeyCode::Down => {
                let suggestions = visible_tag_suggestions(
                    &executor.document,
                    &link_index.borrow(),
                    state.block_id,
                    state.start_offset,
                    &state.query,
                );
                let suggestion_count = if suggestions.is_empty() && !state.query.is_empty() {
                    1
                } else {
                    suggestions.len()
                };
                if suggestion_count > 0 {
                    let direction = if matches!(normalized.code, NormalizedKeyCode::Up) {
                        -1
                    } else {
                        1
                    };
                    autocomplete_ui.selected = move_selection_wrapping(
                        autocomplete_ui.selected,
                        direction,
                        suggestion_count,
                    );
                }
                handled_autocomplete = true;
                *should_render = true;
            }
            NormalizedKeyCode::Enter
                if !normalized.modifiers.shift
                    && !normalized.modifiers.ctrl
                    && !normalized.modifiers.alt =>
            {
                let suggestions = visible_tag_suggestions(
                    &executor.document,
                    &link_index.borrow(),
                    state.block_id,
                    state.start_offset,
                    &state.query,
                );
                if state.query.is_empty() && suggestions.is_empty() {
                    executor.disable_tag_autocomplete();
                } else {
                    let tag = if suggestions.is_empty() {
                        state.query.clone()
                    } else {
                        let index = autocomplete_ui.selected.min(suggestions.len() - 1);
                        suggestions[index].tag.clone()
                    };
                    apply_autocomplete_command(
                        executor,
                        runtime_state,
                        Command::InsertTagAutocomplete { tag },
                    );
                    executor.disable_tag_autocomplete();
                }
                handled_autocomplete = true;
                *should_render = true;
            }
            NormalizedKeyCode::Char(' ') | NormalizedKeyCode::Backspace => {}
            NormalizedKeyCode::Char('#') => {
                executor.disable_tag_autocomplete();
                handled_autocomplete = false;
            }
            _ => {}
        }
    }

    handled_autocomplete
}

fn content_block_key_suggestions_for_state(
    executor: &CommandExecutor,
    state: &crate::core::commands::ContentBlockKeyAutocompleteState,
) -> Vec<String> {
    if state.invalidated || state.workspace_generation != executor.document.workspace_generation() {
        return Vec::new();
    }
    let Some(block) = executor.document.get_block(&state.block_id) else {
        return Vec::new();
    };
    let text = block.text_content();
    let first_line = state.line_start == 0;
    let first = text.lines().next().unwrap_or_default();
    let task = ["TODO ", "DOING ", "DONE "]
        .iter()
        .any(|prefix| first.starts_with(prefix));
    crate::core::autocomplete::content_block_key_suggestions_from_pool(
        &state.key_pool,
        &state.query,
        first_line,
        task,
    )
    .into_iter()
    .take(10)
    .collect()
}

fn property_suggestions(
    executor: &CommandExecutor,
    link_index: &Rc<RefCell<LinkIndex>>,
    state: &crate::core::commands::PropertyAutocompleteState,
) -> Vec<String> {
    let mut suggestions = match state.kind {
        PropertyAutocompleteKind::Key => property_key_suggestions(&executor.document, &state.query),
        PropertyAutocompleteKind::Value => property_value_suggestions(
            &executor.document,
            &link_index.borrow(),
            state.property_key.as_deref().unwrap_or_default(),
            &state.query,
        ),
    };
    if suggestions.len() > 10 {
        suggestions.truncate(10);
    }
    suggestions
}

fn apply_autocomplete_command(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    cmd: Command,
) {
    use crate::app::runtime::command_execution as boundary;

    let execution = boundary::execute_command(&cmd, executor, runtime_state);
    boundary::log_command_end(&execution);
    boundary::log_slow_command(&execution);
    boundary::integrate_command_result(&cmd, &execution, executor, runtime_state);
    let mut should_render = false;
    boundary::complete_command(&execution, executor, runtime_state, &mut should_render);
}

#[cfg(test)]
#[path = "autocomplete_tests.rs"]
pub(crate) mod autocomplete_tests;
