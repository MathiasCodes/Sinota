use std::cell::RefCell;
use std::io;
use std::path::Path;
use std::rc::Rc;

mod overlay_primitives;
mod overlays;
mod statusbar;
mod task_dialogs;
mod viewport;

use ratatui::prelude::*;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph};

pub(crate) use self::overlays::code_copy_chooser_viewport_height as chooser_viewport_height;
use self::overlays::{
    OverlayRenderContext, RuntimeOverlayRectContext, collect_runtime_overlay_rects,
    render_code_copy_chooser, render_runtime_overlays, render_task_due_dialog,
    render_template_picker,
};
use self::statusbar::{StatusBarRenderContext, render_status_and_info_overlays};
use self::task_dialogs::render_task_priority_dialog;
use self::viewport::{ViewportRenderContext, render_viewport_content};
use crate::app::entry_helpers::effective_wrap_width;
use crate::app::main_loop_helpers::detect_link_for_statusbar;
use crate::app::runtime::state::AppRuntimeState;
use crate::core::autocomplete::{
    page_link_suggestions_with_meta_with_index_limited, property_key_suggestions,
    property_value_suggestions, visible_tag_suggestions,
};
use crate::core::commands::{CommandExecutor, PropertyAutocompleteKind};
use crate::core::config::AppConfig;
use crate::core::git::GitWorker;
use crate::core::index::LinkIndex;
#[cfg(feature = "perf")]
use crate::core::perf::RenderFrameTimer;
use crate::ui::autocomplete::{
    AutocompletePopupRowKind, PageLinkAutocompleteUiState, build_page_link_popup_rows,
    build_simple_popup_rows, build_tag_popup_rows, compute_popup_layout,
};
use crate::ui::command_list::CommandListState;
use crate::ui::inline_images::{
    InlineImageBgLoader, InlineImageProtocolCache, InlineImageRenderCommand,
    InlineImageRenderMachine, inline_image_identity_changed, prune_inline_image_protocol_cache,
};
use crate::ui::page_lifecycle_dialog::{
    DeletePageDialogState, MovePageToWorkspaceDialogState, RenamePageDialogState,
};
use crate::ui::quick_open::QuickOpenState;
use crate::ui::table_editor::TableEditorState;
use crate::ui::tui::Keymap;
use crate::ui::workspace_switcher::WorkspaceSwitcherState;

#[cfg(test)]
pub(crate) use self::statusbar::{
    StatusBarRenderContext as TestStatusBarRenderContext,
    render_status_and_info_overlays as test_render_status_and_info_overlays,
};
#[cfg(test)]
pub(crate) use self::viewport::{
    ViewportRenderContext as TestViewportRenderContext,
    render_viewport_content as test_render_viewport_content,
};

pub(crate) struct RenderCycleContext<'a> {
    pub(crate) config: &'a AppConfig,
    pub(crate) workspace_dir: &'a Path,
    pub(crate) current_wrap_width: usize,
    pub(crate) inline_image_machine: &'a InlineImageRenderMachine,
    pub(crate) inline_image_protocol_cache: &'a mut InlineImageProtocolCache,
    pub(crate) inline_image_bg_loader: &'a mut InlineImageBgLoader,
    pub(crate) last_inline_image_commands: &'a mut Vec<InlineImageRenderCommand>,
    pub(crate) link_index: &'a Rc<RefCell<LinkIndex>>,
    pub(crate) executor: &'a mut CommandExecutor,
    pub(crate) runtime_state: &'a mut AppRuntimeState,
    pub(crate) keymap: &'a Keymap,
    pub(crate) quick_open: &'a mut QuickOpenState,
    pub(crate) command_list: &'a mut CommandListState,
    pub(crate) table_editor: Option<TableEditorState>,
    pub(crate) workspace_switcher: &'a WorkspaceSwitcherState,
    pub(crate) rename_page_dialog: &'a RenamePageDialogState,
    pub(crate) delete_page_dialog: &'a DeletePageDialogState,
    pub(crate) move_page_dialog: &'a MovePageToWorkspaceDialogState,
    pub(crate) autocomplete_ui: &'a PageLinkAutocompleteUiState,
    pub(crate) git_worker: Option<&'a GitWorker>,
}

struct RenderPassResult {
    inline_image_commands: Vec<InlineImageRenderCommand>,
    inline_image_command_state_deferred: bool,
    inline_image_needs_followup_render: bool,
}

enum AutocompleteOverlayRender {
    Placeholder {
        layout: Rect,
        text: String,
    },
    List {
        layout: Rect,
        items: Vec<ListItem<'static>>,
        selected_row: Option<usize>,
    },
}

/// Minimum content width retained for each Split View viewport. Each pane also
/// reserves one column for chrome, and panes share a one-column separator.
pub(crate) const MIN_SPLIT_PANE_CONTENT_WIDTH: u16 = 20;
const SPLIT_PANE_CHROME_WIDTH: u16 = 1;
const SPLIT_SEPARATOR_WIDTH: u16 = 1;

pub(crate) fn split_view_layout(viewport_area: Rect) -> Option<(Rect, Rect, Rect)> {
    let minimum_width = MIN_SPLIT_PANE_CONTENT_WIDTH
        .saturating_add(SPLIT_PANE_CHROME_WIDTH)
        .saturating_mul(2)
        .saturating_add(SPLIT_SEPARATOR_WIDTH);
    if viewport_area.width < minimum_width {
        return None;
    }

    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(50),
            Constraint::Length(SPLIT_SEPARATOR_WIDTH),
            Constraint::Percentage(50),
        ])
        .split(viewport_area);
    let primary_area = Rect::new(
        panes[0].x.saturating_add(SPLIT_PANE_CHROME_WIDTH),
        panes[0].y,
        panes[0].width.saturating_sub(SPLIT_PANE_CHROME_WIDTH),
        panes[0].height,
    );
    let reference_area = Rect::new(
        panes[2].x.saturating_add(SPLIT_PANE_CHROME_WIDTH),
        panes[2].y,
        panes[2].width.saturating_sub(SPLIT_PANE_CHROME_WIDTH),
        panes[2].height,
    );
    Some((primary_area, panes[1], reference_area))
}

pub(crate) fn process_render_cycle<B: Backend>(
    terminal: &mut Terminal<B>,
    ctx: RenderCycleContext<'_>,
) -> io::Result<()> {
    #[cfg(feature = "perf")]
    let _frame_timer = RenderFrameTimer::new();

    let RenderCycleContext {
        config,
        workspace_dir,
        current_wrap_width,
        inline_image_machine,
        inline_image_protocol_cache,
        inline_image_bg_loader,
        last_inline_image_commands,
        link_index,
        executor,
        runtime_state,
        keymap,
        quick_open,
        command_list,
        table_editor,
        workspace_switcher,
        rename_page_dialog,
        delete_page_dialog,
        move_page_dialog,
        autocomplete_ui,
        git_worker,
    } = ctx;

    let table_editor_editing = runtime_state
        .table_editor
        .as_ref()
        .is_some_and(|editor| editor.editing);
    let mut keymap_context = crate::ui::tui::KeymapContext::from_executor(
        executor,
        detect_link_for_statusbar(executor).is_some(),
        runtime_state.table_editor.is_some(),
        table_editor_editing,
    );
    if runtime_state.page_search.is_open() {
        keymap_context.input_owner = crate::ui::tui::KeymapInputOwner::ViewSearch;
    }
    if delete_page_dialog.is_open() {
        keymap_context.dialog = crate::ui::tui::KeymapDialog::DeleteConfirmation;
    }
    keymap.reevaluate_pending_with_full_context(&keymap_context);

    let render_result = draw_render_pass(
        terminal,
        RenderCycleContext {
            config,
            workspace_dir,
            current_wrap_width,
            inline_image_machine,
            inline_image_protocol_cache,
            inline_image_bg_loader,
            last_inline_image_commands,
            link_index,
            executor,
            runtime_state,
            keymap,
            quick_open,
            command_list,
            table_editor,
            workspace_switcher,
            rename_page_dialog,
            delete_page_dialog,
            move_page_dialog,
            autocomplete_ui,
            git_worker,
        },
    )?;

    // Only prune the protocol cache when the *identity set* of visible
    // images has changed (new/removed images or different natural_cells).
    // Purely positional changes (y, height, clip_top during scrolling)
    // do not require pruning and would waste CPU on PathBuf cloning.
    if !render_result.inline_image_command_state_deferred {
        if inline_image_machine.is_active()
            && inline_image_identity_changed(
                last_inline_image_commands,
                &render_result.inline_image_commands,
            )
        {
            prune_inline_image_protocol_cache(
                inline_image_protocol_cache,
                &render_result.inline_image_commands,
            );
        }
        *last_inline_image_commands = render_result.inline_image_commands;
    }
    runtime_state.inline_image_followup_render_pending =
        render_result.inline_image_needs_followup_render;

    Ok(())
}

fn draw_render_pass<B: Backend>(
    terminal: &mut Terminal<B>,
    ctx: RenderCycleContext<'_>,
) -> io::Result<RenderPassResult> {
    let RenderCycleContext {
        config,
        workspace_dir,
        current_wrap_width,
        inline_image_machine,
        inline_image_protocol_cache,
        inline_image_bg_loader,
        last_inline_image_commands,
        link_index,
        executor,
        runtime_state,
        keymap,
        quick_open,
        command_list,
        table_editor,
        workspace_switcher,
        rename_page_dialog,
        delete_page_dialog,
        move_page_dialog,
        autocomplete_ui,
        git_worker,
    } = ctx;
    let mut inline_image_commands = Vec::new();
    let mut inline_image_command_state_deferred = false;
    let mut inline_image_needs_followup_render = false;
    let mut encountered_error = false;

    terminal.draw(|frame| {
        let area = frame.area();
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(1), Constraint::Length(3)].as_ref())
            .split(area);
        let viewport_area = chunks[0];
        let footer_area = chunks[1];
        let wrap_width = current_wrap_width;
        let active_scroll_offset = runtime_state.viewport.scroll_offset();
        let active_viewport_area = if let (
            Some(reference),
            Some((primary_area, separator_area, reference_area)),
        ) = (
            executor.pane_state.reference().cloned(),
            split_view_layout(viewport_area),
        ) {
            runtime_state.reference_pane_visible = true;
            let active_pane = executor.pane_state.active_pane();
            let (inactive, inactive_area, active_area) = match active_pane {
                crate::core::view_state::PaneId::Primary => {
                    (reference, reference_area, primary_area)
                }
                crate::core::view_state::PaneId::Reference => (
                    executor.pane_state.primary().clone(),
                    primary_area,
                    reference_area,
                ),
            };

            let inactive_pane = match active_pane {
                crate::core::view_state::PaneId::Primary => {
                    crate::core::view_state::PaneId::Reference
                }
                crate::core::view_state::PaneId::Reference => {
                    crate::core::view_state::PaneId::Primary
                }
            };
            let inactive_result =
                runtime_state.with_pane_render_state(inactive_pane, |runtime_state| {
                    runtime_state
                        .viewport
                        .set_scroll_offset(inactive.state.scroll_top);
                    if let Some(source_block) = inactive.state.source_reveal_block {
                        runtime_state.viewport.set_focus(source_block);
                    }
                    executor.with_render_pane_state(&inactive.target, &inactive.state, |executor| {
                        render_viewport_content(
                            frame,
                            inactive_area,
                            ViewportRenderContext {
                                config,
                                workspace_dir,
                                current_wrap_width: effective_wrap_width(
                                    inactive_area.width,
                                    &config.editor,
                                ),
                                allow_prepared_rows_reuse: true,
                                source_reveal_block: inactive.state.source_reveal_block,
                                inline_image_machine,
                                link_index,
                                executor,
                                runtime_state,
                            },
                        )
                    })
                });
            compose_inline_image_commands(
                &mut inline_image_commands,
                inactive_result.inline_image_commands,
            );
            runtime_state
                .viewport
                .set_scroll_offset(active_scroll_offset);
            render_split_chrome(
                frame,
                &config.visual,
                viewport_area,
                Rect::new(
                    primary_area.x.saturating_sub(SPLIT_PANE_CHROME_WIDTH),
                    primary_area.y,
                    primary_area.width.saturating_add(SPLIT_PANE_CHROME_WIDTH),
                    primary_area.height,
                ),
                separator_area,
                Rect::new(
                    reference_area.x.saturating_sub(SPLIT_PANE_CHROME_WIDTH),
                    reference_area.y,
                    reference_area.width.saturating_add(SPLIT_PANE_CHROME_WIDTH),
                    reference_area.height,
                ),
                active_pane,
            );
            active_area
        } else {
            runtime_state.reference_pane_visible = false;
            viewport_area
        };

        // Command-side visual navigation uses the executor's wrap cache between
        // frames. Keep that mapping width aligned with the active pane rather
        // than the whole terminal while Split View is visible.
        let active_wrap_width = if active_viewport_area == viewport_area {
            wrap_width
        } else {
            effective_wrap_width(active_viewport_area.width, &config.editor)
        };
        executor.set_wrap_width(active_wrap_width);
        let viewport_result = render_viewport_content(
            frame,
            active_viewport_area,
            ViewportRenderContext {
                config,
                workspace_dir,
                current_wrap_width: active_wrap_width,
                allow_prepared_rows_reuse: false,
                source_reveal_block: executor
                    .pane_state
                    .pane(executor.pane_state.active_pane())
                    .and_then(|pane| pane.state.source_reveal_block),
                inline_image_machine,
                link_index,
                executor,
                runtime_state,
            },
        );
        encountered_error = viewport_result.encountered_error;
        let cursor_screen_pos = viewport_result.cursor_screen_pos;
        inline_image_commands.extend(viewport_result.inline_image_commands);
        runtime_state.snapshot_pane_render_state(executor.pane_state.active_pane());
        let mut current_overlay_rects = collect_runtime_overlay_rects(
            area,
            RuntimeOverlayRectContext {
                quick_open,
                command_list,
                table_editor: table_editor.as_ref(),
                workspace_switcher,
                rename_page_dialog,
                delete_page_dialog,
                move_page_dialog,
            },
        );
        let mut autocomplete_overlay: Option<AutocompleteOverlayRender> = None;

        if !quick_open.is_open()
            && table_editor.is_none()
            && !workspace_switcher.is_open()
            && !command_list.is_open()
            && !rename_page_dialog.is_open()
            && !delete_page_dialog.is_open()
            && !move_page_dialog.is_open()
        {
            if let (Some(cursor_pos), Some(state)) =
                (cursor_screen_pos, &executor.page_link_autocomplete)
            {
                let (items, selected_row, content_lines) = if state.query.is_empty() {
                    (Vec::new(), None, 1usize)
                } else {
                    let result = page_link_suggestions_with_meta_with_index_limited(
                        &executor.document,
                        &link_index.borrow(),
                        &state.query,
                        state.block_id,
                        10,
                    );
                    let suggestions = result.suggestions;
                    let create_new_label =
                        rust_i18n::t!("dialogs.autocomplete.create_new_page").to_string();
                    let rows = build_page_link_popup_rows(
                        &suggestions,
                        autocomplete_ui.selected,
                        &create_new_label,
                    );
                    let entries: Vec<ListItem> = rows
                        .rows
                        .into_iter()
                        .map(|row| match row.kind {
                            AutocompletePopupRowKind::AliasSuggestion => ListItem::new(row.text)
                                .style(Style::default().add_modifier(Modifier::ITALIC)),
                            AutocompletePopupRowKind::Separator => {
                                ListItem::new(row.text).style(Style::default().fg(Color::DarkGray))
                            }
                            _ => ListItem::new(row.text),
                        })
                        .collect();
                    (entries, rows.selected_row, rows.content_lines)
                };

                if let Some(layout) =
                    compute_popup_layout(cursor_pos, viewport_area, footer_area, content_lines)
                {
                    if state.query.is_empty() {
                        current_overlay_rects.push(layout.area);
                        autocomplete_overlay = Some(AutocompleteOverlayRender::Placeholder {
                            layout: layout.area,
                            text: rust_i18n::t!("dialogs.autocomplete.placeholder").to_string(),
                        });
                    } else if !items.is_empty() {
                        current_overlay_rects.push(layout.area);
                        autocomplete_overlay = Some(AutocompleteOverlayRender::List {
                            layout: layout.area,
                            items,
                            selected_row,
                        });
                    }
                }
            } else if let (Some(cursor_pos), Some(state)) =
                (cursor_screen_pos, &executor.content_block_key_autocomplete)
            {
                let text = executor
                    .document
                    .get_block(&state.block_id)
                    .map(|block| block.text_content())
                    .unwrap_or_default();
                let first_line = state.line_start == 0;
                let first = text.lines().next().unwrap_or_default();
                let task = ["TODO ", "DOING ", "DONE "]
                    .iter()
                    .any(|prefix| first.starts_with(prefix));
                let suggestions = if state.invalidated
                    || state.workspace_generation != executor.document.workspace_generation()
                {
                    Vec::new()
                } else {
                    crate::core::autocomplete::content_block_key_suggestions_from_pool(
                        &state.key_pool,
                        &state.query,
                        first_line,
                        task,
                    )
                    .into_iter()
                    .take(10)
                    .collect::<Vec<_>>()
                };
                let rows = build_simple_popup_rows(&suggestions, autocomplete_ui.selected);
                let items: Vec<ListItem> = rows
                    .rows
                    .iter()
                    .cloned()
                    .map(|row| ListItem::new(row.text))
                    .collect();
                if let Some(layout) =
                    compute_popup_layout(cursor_pos, viewport_area, footer_area, rows.content_lines)
                    && !items.is_empty()
                {
                    current_overlay_rects.push(layout.area);
                    autocomplete_overlay = Some(AutocompleteOverlayRender::List {
                        layout: layout.area,
                        items,
                        selected_row: rows.selected_row,
                    });
                }
            } else if let (Some(cursor_pos), Some(state)) =
                (cursor_screen_pos, &executor.property_autocomplete)
            {
                let suggestions = match state.kind {
                    PropertyAutocompleteKind::Key => {
                        property_key_suggestions(&executor.document, &state.query)
                    }
                    PropertyAutocompleteKind::Value => property_value_suggestions(
                        &executor.document,
                        &link_index.borrow(),
                        state.property_key.as_deref().unwrap_or_default(),
                        &state.query,
                    ),
                };
                let mut suggestions = suggestions;
                if suggestions.len() > 10 {
                    suggestions.truncate(10);
                }
                let rows = build_simple_popup_rows(&suggestions, autocomplete_ui.selected);
                let items: Vec<ListItem> = rows
                    .rows
                    .iter()
                    .cloned()
                    .map(|row| ListItem::new(row.text))
                    .collect();

                if let Some(layout) =
                    compute_popup_layout(cursor_pos, viewport_area, footer_area, rows.content_lines)
                    && !items.is_empty()
                {
                    current_overlay_rects.push(layout.area);
                    autocomplete_overlay = Some(AutocompleteOverlayRender::List {
                        layout: layout.area,
                        items,
                        selected_row: rows.selected_row,
                    });
                }
            } else if let (Some(cursor_pos), Some(state)) =
                (cursor_screen_pos, &executor.tag_autocomplete)
            {
                let mut suggestions = visible_tag_suggestions(
                    &executor.document,
                    &link_index.borrow(),
                    state.block_id,
                    state.start_offset,
                    &state.query,
                );
                if suggestions.len() > 10 {
                    suggestions.truncate(10);
                }
                let new_tag_label = rust_i18n::t!("dialogs.autocomplete.new_tag").to_string();
                let rows = build_tag_popup_rows(
                    &suggestions,
                    autocomplete_ui.selected,
                    &state.query,
                    &new_tag_label,
                );
                let items: Vec<ListItem> = rows
                    .rows
                    .iter()
                    .cloned()
                    .map(|row| match row.kind {
                        AutocompletePopupRowKind::Separator => {
                            ListItem::new(row.text).style(Style::default().fg(Color::DarkGray))
                        }
                        _ => ListItem::new(row.text),
                    })
                    .collect();

                if let Some(layout) =
                    compute_popup_layout(cursor_pos, viewport_area, footer_area, rows.content_lines)
                    && !items.is_empty()
                {
                    current_overlay_rects.push(layout.area);
                    autocomplete_overlay = Some(AutocompleteOverlayRender::List {
                        layout: layout.area,
                        items,
                        selected_row: rows.selected_row,
                    });
                }
            }
        }

        let suppressed_inline_image_commands = suppress_intersecting_inline_image_commands(
            &inline_image_commands,
            &current_overlay_rects,
        );
        let inline_image_commands_to_render = suppressed_inline_image_commands
            .as_deref()
            .unwrap_or(&inline_image_commands);
        let scroll_suppressed =
            inline_image_machine.is_scroll_suppressed(runtime_state.last_scroll_at);
        let identity_changed = inline_image_identity_changed(
            last_inline_image_commands,
            inline_image_commands_to_render,
        );
        let inline_image_render_outcome = inline_image_machine.render(
            frame,
            inline_image_commands_to_render,
            inline_image_protocol_cache,
            inline_image_bg_loader,
            identity_changed,
            scroll_suppressed,
        );
        inline_image_command_state_deferred = inline_image_render_outcome.defer_command_state;
        inline_image_needs_followup_render = inline_image_render_outcome.needs_followup_render;

        if let Some(autocomplete_overlay) = autocomplete_overlay {
            match autocomplete_overlay {
                AutocompleteOverlayRender::Placeholder { layout, text } => {
                    frame.render_widget(Clear, layout);
                    let placeholder =
                        Paragraph::new(text).block(Block::default().borders(Borders::ALL));
                    frame.render_widget(placeholder, layout);
                }
                AutocompleteOverlayRender::List {
                    layout,
                    items,
                    selected_row,
                } => {
                    frame.render_widget(Clear, layout);
                    let mut list_state = ListState::default();
                    list_state.select(selected_row);
                    let list = List::new(items)
                        .block(Block::default().borders(Borders::ALL))
                        .highlight_style(Style::default().fg(Color::Black).bg(Color::Cyan));
                    frame.render_stateful_widget(list, layout, &mut list_state);
                }
            }
        }

        // --- [SEAM-RENDER-OVERLAY] dialog/overlay rendering ---
        render_runtime_overlays(
            frame,
            area,
            OverlayRenderContext {
                config,
                quick_open,
                command_list,
                table_editor: table_editor.as_ref(),
                workspace_switcher,
                rename_page_dialog,
                delete_page_dialog,
                move_page_dialog,
            },
        );
        if let Some(dialog) = runtime_state.task_due_dialog.as_ref() {
            render_task_due_dialog(frame, area, config, dialog);
        }
        if let Some(chooser) = runtime_state.code_copy_chooser.as_ref() {
            render_code_copy_chooser(frame, area, config, chooser);
        }
        if let Some(picker) = runtime_state.template_picker.as_ref() {
            render_template_picker(frame, area, config, picker);
        }
        if let Some(dialog) = runtime_state.task_priority_dialog.as_ref() {
            render_task_priority_dialog(frame, area, config, dialog);
        }

        if encountered_error {
            runtime_state.flash_message = Some("Render issue logged; block hidden".to_string());
            runtime_state.flash_pending_clear = true;
        }

        // --- [SEAM-RENDER-VIEW] status + info overlay composition ---
        render_status_and_info_overlays(
            frame,
            footer_area,
            viewport_area,
            StatusBarRenderContext {
                config,
                workspace_dir,
                link_index,
                executor,
                runtime_state,
                keymap,
                quick_open,
                command_list,
                workspace_switcher,
                rename_page_dialog,
                delete_page_dialog,
                move_page_dialog,
                git_worker,
            },
        );

        // A pending flash must stay visible for the frame that draws it; it is
        // only dropped once the status bar has been composed.
        if runtime_state.flash_pending_clear {
            runtime_state.flash_message = None;
            runtime_state.flash_pending_clear = false;
        }
    })?;

    Ok(RenderPassResult {
        inline_image_commands,
        inline_image_command_state_deferred,
        inline_image_needs_followup_render,
    })
}

fn compose_inline_image_commands(
    prior: &mut Vec<InlineImageRenderCommand>,
    pane_commands: Vec<InlineImageRenderCommand>,
) {
    prior.extend(pane_commands);
}

pub(crate) fn render_split_chrome(
    frame: &mut Frame<'_>,
    visual: &crate::core::config::VisualConfig,
    viewport_area: Rect,
    primary_area: Rect,
    separator_area: Rect,
    reference_area: Rect,
    active_pane: crate::core::view_state::PaneId,
) {
    frame.render_widget(
        Paragraph::new(vec![Line::from("│"); viewport_area.height as usize])
            .style(Style::default().fg(Color::DarkGray)),
        separator_area,
    );
    let indicator_x = match active_pane {
        crate::core::view_state::PaneId::Primary => primary_area.x,
        crate::core::view_state::PaneId::Reference => reference_area.x,
    };
    let indicator_style = match visual.effective_split_view_focus_indicator_color() {
        Some(color) => Style::default().fg(color),
        None => Style::default(),
    };
    frame.render_widget(
        Paragraph::new(vec![Line::from("▏"); viewport_area.height as usize]).style(indicator_style),
        Rect::new(indicator_x, viewport_area.y, 1, viewport_area.height),
    );
}

fn suppress_intersecting_inline_image_commands(
    inline_image_commands: &[InlineImageRenderCommand],
    current_overlay_rects: &[Rect],
) -> Option<Vec<InlineImageRenderCommand>> {
    if inline_image_commands.is_empty() || current_overlay_rects.is_empty() {
        return None;
    }

    let filtered: Vec<InlineImageRenderCommand> = inline_image_commands
        .iter()
        .filter(|command| {
            let image_rect = Rect::new(command.x, command.y, command.width, command.height);
            !current_overlay_rects
                .iter()
                .copied()
                .any(|overlay_rect| rects_intersect(image_rect, overlay_rect))
        })
        .cloned()
        .collect();

    if filtered.len() == inline_image_commands.len() {
        None
    } else {
        Some(filtered)
    }
}

fn rects_intersect(a: Rect, b: Rect) -> bool {
    if a.width == 0 || a.height == 0 || b.width == 0 || b.height == 0 {
        return false;
    }

    let a_right = a.x.saturating_add(a.width);
    let a_bottom = a.y.saturating_add(a.height);
    let b_right = b.x.saturating_add(b.width);
    let b_bottom = b.y.saturating_add(b.height);

    a.x < b_right && b.x < a_right && a.y < b_bottom && b.y < a_bottom
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn image_command(x: u16, y: u16, width: u16, height: u16) -> InlineImageRenderCommand {
        InlineImageRenderCommand {
            path: std::path::PathBuf::from("/tmp/test.png"),
            x,
            y,
            width,
            height,
            natural_cells: (width, height),
            clip_top: false,
        }
    }

    #[test]
    fn split_layout_requires_two_usable_panes_plus_chrome_and_separator() {
        let threshold = MIN_SPLIT_PANE_CONTENT_WIDTH
            .saturating_add(SPLIT_PANE_CHROME_WIDTH)
            .saturating_mul(2)
            .saturating_add(SPLIT_SEPARATOR_WIDTH);
        assert!(split_view_layout(Rect::new(0, 0, threshold.saturating_sub(1), 4)).is_none());

        let (primary, separator, reference) =
            split_view_layout(Rect::new(0, 0, threshold, 4)).expect("threshold layout is usable");
        assert_eq!(primary.width, MIN_SPLIT_PANE_CONTENT_WIDTH);
        assert_eq!(reference.width, MIN_SPLIT_PANE_CONTENT_WIDTH);
        assert_eq!(separator.width, SPLIT_SEPARATOR_WIDTH);
    }

    #[test]
    fn split_render_composes_protocol_commands_from_both_panes() {
        let backend = TestBackend::new(11, 3);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        terminal
            .draw(|frame| {
                render_split_chrome(
                    frame,
                    &crate::core::config::VisualConfig::default(),
                    Rect::new(0, 0, 11, 3),
                    Rect::new(0, 0, 5, 3),
                    Rect::new(5, 0, 1, 3),
                    Rect::new(6, 0, 5, 3),
                    crate::core::view_state::PaneId::Primary,
                );
            })
            .expect("split chrome should render");

        let mut commands = vec![image_command(1, 0, 2, 1)];
        compose_inline_image_commands(&mut commands, vec![image_command(7, 1, 3, 2)]);
        assert_eq!(commands.len(), 2);
        assert_eq!(commands[0], image_command(1, 0, 2, 1));
        assert_eq!(commands[1], image_command(7, 1, 3, 2));
        assert_eq!(terminal.backend().buffer()[(5, 0)].symbol(), "│");
    }

    #[test]
    fn suppression_skips_intersecting_image_commands() {
        let current_overlay = [Rect::new(8, 4, 12, 5)];
        let inline_images = [image_command(10, 5, 8, 4)];
        let filtered =
            suppress_intersecting_inline_image_commands(&inline_images, &current_overlay)
                .expect("intersecting image should be filtered");

        assert!(filtered.is_empty());
    }

    #[test]
    fn suppression_keeps_non_intersecting_image_commands() {
        let current_overlay = [Rect::new(20, 10, 8, 4)];
        let inline_images = [image_command(10, 5, 6, 3)];

        assert!(
            suppress_intersecting_inline_image_commands(&inline_images, &current_overlay).is_none()
        );
    }

    #[test]
    fn suppression_filters_only_the_intersecting_subset() {
        let current_overlay = [Rect::new(8, 4, 12, 5)];
        let inline_images = [image_command(10, 5, 6, 3), image_command(30, 12, 4, 2)];
        let filtered =
            suppress_intersecting_inline_image_commands(&inline_images, &current_overlay)
                .expect("one image should remain");

        assert_eq!(filtered, vec![image_command(30, 12, 4, 2)]);
    }

    #[test]
    fn suppression_fast_exits_without_overlay_geometry() {
        let inline_images = [image_command(10, 5, 8, 4)];

        assert!(suppress_intersecting_inline_image_commands(&inline_images, &[]).is_none());
    }
}
