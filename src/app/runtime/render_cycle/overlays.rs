use ratatui::prelude::*;
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap};

use crate::app::entry_helpers::{build_command_list_scrollbar_lines, centered_rect};
use crate::app::runtime::render_cycle::overlay_primitives::{
    overlay_border_set, overlay_border_style, overlay_error_style, overlay_focus_style,
    overlay_focused_selection_style, overlay_help_border_style, overlay_help_text_style,
    overlay_meta_text_style, overlay_placeholder_style, overlay_section_header_style,
    overlay_selection_style, overlay_text_style, overlay_title_line,
    overlay_unfocused_selection_style, render_single_line_overlay_input,
};
use crate::core::config::AppConfig;
use crate::ui::command_list::{CommandListEntryKind, CommandListState};
use crate::ui::page_lifecycle_dialog::{
    DeletePageDialogState, MovePageToWorkspaceDialogFocus, MovePageToWorkspaceDialogHint,
    MovePageToWorkspaceDialogState, RenameDialogHint, RenamePageDialogState,
};
use crate::ui::quick_open::{
    QuickOpenResult, QuickOpenSection, QuickOpenState, QuickOpenVisualRow, block_list_preview,
    build_visual_rows, selected_block_detail,
};
use crate::ui::table_editor::{
    TableEditorState, render_table_editor_overlay, table_editor_overlay_area,
};
use crate::ui::workspace_switcher::{
    WorkspaceConfirmation, WorkspaceSwitcherFocus, WorkspaceSwitcherState,
};

const MOVE_PAGE_DIALOG_WIDTH_PERCENT: u16 = 60;
const MOVE_PAGE_DIALOG_HEIGHT_PERCENT: u16 = 60;

pub(crate) struct OverlayRenderContext<'a> {
    pub(crate) config: &'a AppConfig,
    pub(crate) quick_open: &'a mut QuickOpenState,
    pub(crate) command_list: &'a mut CommandListState,
    pub(crate) table_editor: Option<&'a TableEditorState>,
    pub(crate) workspace_switcher: &'a WorkspaceSwitcherState,
    pub(crate) rename_page_dialog: &'a RenamePageDialogState,
    pub(crate) delete_page_dialog: &'a DeletePageDialogState,
    pub(crate) move_page_dialog: &'a MovePageToWorkspaceDialogState,
}

pub(crate) struct RuntimeOverlayRectContext<'a> {
    pub(crate) quick_open: &'a QuickOpenState,
    pub(crate) command_list: &'a CommandListState,
    pub(crate) table_editor: Option<&'a TableEditorState>,
    pub(crate) workspace_switcher: &'a WorkspaceSwitcherState,
    pub(crate) rename_page_dialog: &'a RenamePageDialogState,
    pub(crate) delete_page_dialog: &'a DeletePageDialogState,
    pub(crate) move_page_dialog: &'a MovePageToWorkspaceDialogState,
}

pub(crate) fn collect_runtime_overlay_rects(
    area: Rect,
    ctx: RuntimeOverlayRectContext<'_>,
) -> Vec<Rect> {
    let RuntimeOverlayRectContext {
        quick_open,
        command_list,
        table_editor,
        workspace_switcher,
        rename_page_dialog,
        delete_page_dialog,
        move_page_dialog,
    } = ctx;

    let mut overlay_rects = Vec::new();

    if workspace_switcher.is_open() {
        overlay_rects.push(workspace_switcher_overlay_area(area, workspace_switcher));
    }
    if let Some(table_editor) = table_editor
        && table_editor.is_open()
    {
        overlay_rects.push(table_editor_overlay_area(area, table_editor));
    }
    if quick_open.is_open() {
        overlay_rects.push(centered_rect(80, 80, area));
    }
    if rename_page_dialog.is_open() {
        overlay_rects.push(centered_rect(60, 30, area));
    }
    if delete_page_dialog.is_open() {
        overlay_rects.push(delete_page_dialog_overlay_area(area, delete_page_dialog));
    }
    if move_page_dialog.is_open() {
        overlay_rects.push(move_page_dialog_overlay_area(area, move_page_dialog));
    }
    if command_list.is_open() {
        let filter_title = rust_i18n::t!("dialogs.command_list.filter").to_string();
        let filter_width =
            filter_title.chars().count() + 2 + command_list.filter_query().chars().count();
        let content_width = command_list.dialog_content_width().max(filter_width);
        let content_height = command_list.dialog_content_height() as u16;
        let min_width = 40usize;
        let max_width = ((area.width as f32) * 0.8) as usize;
        let max_width = max_width.max(20).min(area.width as usize);
        let dialog_width = (content_width + 2).max(min_width).min(max_width.min(120));

        let min_height = 10u16;
        let max_height = ((area.height as f32) * 0.8) as u16;
        let max_height = max_height.max(6).min(area.height);
        let dialog_height = (content_height + 5).max(min_height).min(max_height);

        overlay_rects.push(Rect {
            x: (area.width.saturating_sub(dialog_width as u16)) / 2,
            y: (area.height.saturating_sub(dialog_height)) / 2,
            width: dialog_width as u16,
            height: dialog_height,
        });
    }

    overlay_rects
}

pub(crate) fn render_runtime_overlays(
    frame: &mut Frame<'_>,
    area: Rect,
    ctx: OverlayRenderContext<'_>,
) {
    let OverlayRenderContext {
        config,
        quick_open,
        command_list,
        table_editor,
        workspace_switcher,
        rename_page_dialog,
        delete_page_dialog,
        move_page_dialog,
    } = ctx;

    if let Some(table_editor) = table_editor
        && table_editor.is_open()
    {
        render_table_editor_overlay(frame, area, config, table_editor);
    }

    if workspace_switcher.is_open() {
        let overlay_area = workspace_switcher_overlay_area(area, workspace_switcher);
        frame.render_widget(Clear, overlay_area);

        let info_text = workspace_switcher_info_text(workspace_switcher);
        let info_title = workspace_switcher_info_title(workspace_switcher);
        let info_height =
            workspace_switcher_info_height(overlay_area.width, &info_title, &info_text);
        let error_height = if workspace_switcher.error.is_some() {
            2
        } else {
            0
        };

        let sections = Layout::default()
            .direction(Direction::Vertical)
            .constraints(
                [
                    Constraint::Min(6),
                    Constraint::Length(3),
                    Constraint::Length(info_height),
                    Constraint::Length(error_height),
                ]
                .as_ref(),
            )
            .split(overlay_area);

        let list_items: Vec<ListItem> = if workspace_switcher.recent.is_empty() {
            vec![
                ListItem::new(rust_i18n::t!("dialogs.workspace_switcher.no_recent").to_string())
                    .style(overlay_placeholder_style(config)),
            ]
        } else {
            workspace_switcher
                .recent
                .iter()
                .map(|path| ListItem::new(path.display().to_string()))
                .collect()
        };

        let mut list_state = ListState::default();
        if !workspace_switcher.recent.is_empty() {
            list_state.select(Some(
                workspace_switcher
                    .selected
                    .min(workspace_switcher.recent.len() - 1),
            ));
        }

        let list_highlight =
            if matches!(workspace_switcher.focus, WorkspaceSwitcherFocus::RecentList) {
                overlay_focused_selection_style(config)
            } else {
                overlay_unfocused_selection_style(config)
            };

        let list_block = Block::default()
            .borders(Borders::ALL)
            .border_set(overlay_border_set(config))
            .border_style(overlay_border_style(config))
            .title(overlay_title_line(
                config,
                rust_i18n::t!("dialogs.workspace_switcher.title_recent").to_string(),
            ))
            .style(overlay_text_style(config));
        let list = List::new(list_items)
            .block(list_block)
            .style(overlay_text_style(config))
            .highlight_style(list_highlight);
        frame.render_stateful_widget(list, sections[0], &mut list_state);

        render_single_line_overlay_input(
            frame,
            sections[1],
            config,
            rust_i18n::t!("dialogs.workspace_switcher.title_path").to_string(),
            workspace_switcher.input_state(),
            matches!(workspace_switcher.focus, WorkspaceSwitcherFocus::PathInput),
        );

        let mut info_block = Block::default()
            .borders(Borders::ALL)
            .border_set(overlay_border_set(config))
            .border_style(overlay_help_border_style(
                config,
                workspace_switcher.is_confirmation_open(),
            ));
        if !info_title.is_empty() {
            info_block = info_block.title(overlay_title_line(config, info_title));
        }

        let help_box = Paragraph::new(info_text)
            .wrap(Wrap { trim: true })
            .block(info_block)
            .style(overlay_help_text_style(
                config,
                workspace_switcher.is_confirmation_open(),
            ));
        frame.render_widget(help_box, sections[2]);

        if let Some(error) = &workspace_switcher.error {
            let error_line = Paragraph::new(error.clone()).style(overlay_error_style(config));
            frame.render_widget(error_line, sections[3]);
        }
    }

    if quick_open.is_open() {
        // Fixed dialog size: 80% × 80% (v1.1)
        let overlay_area = centered_rect(80, 80, area);
        frame.render_widget(Clear, overlay_area);

        // Partition results for section headers (still needed for rendering)
        let num_recent = quick_open
            .results
            .iter()
            .filter(|r| matches!(r, QuickOpenResult::RecentTarget { .. }))
            .count();
        let num_pinned = quick_open
            .results
            .iter()
            .filter(|r| matches!(r, QuickOpenResult::PinnedPage { .. }))
            .count();
        let num_pages = quick_open
            .results
            .iter()
            .filter(|r| matches!(r, QuickOpenResult::Page { .. }))
            .count();
        let num_properties = quick_open
            .results
            .iter()
            .filter(|r| {
                matches!(
                    r,
                    QuickOpenResult::PropertyKey { .. } | QuickOpenResult::PropertyValue { .. }
                )
            })
            .count();
        let num_tags = quick_open
            .results
            .iter()
            .filter(|r| matches!(r, QuickOpenResult::Tag { .. }))
            .count();
        let num_page_tags = quick_open
            .results
            .iter()
            .filter(|r| matches!(r, QuickOpenResult::PageTagValue { .. }))
            .count();
        let num_blocks = quick_open
            .results
            .iter()
            .filter(|r| matches!(r, QuickOpenResult::Block { .. }))
            .count();

        let show_block_detail = selected_block_detail(
            &quick_open.results,
            quick_open.selected,
            quick_open.input().trim(),
        )
        .is_some();
        let detail_height = 10u16.min(overlay_area.height.saturating_sub(8)).max(5);
        let constraints = if show_block_detail {
            vec![
                Constraint::Length(3),
                Constraint::Min(5),
                Constraint::Length(detail_height),
            ]
        } else {
            vec![Constraint::Length(3), Constraint::Min(5)]
        };
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints(constraints)
            .split(overlay_area);

        render_single_line_overlay_input(
            frame,
            chunks[0],
            config,
            rust_i18n::t!("dialogs.quick_open.search").to_string(),
            quick_open.input_state(),
            true,
        );

        let inner_height = chunks[1].height.saturating_sub(2) as usize;
        quick_open.set_viewport_height(inner_height.max(1));
        let scroll_offset = quick_open.scroll_offset();
        let visual_rows =
            build_visual_rows(&quick_open.results, quick_open.input().trim().is_empty());
        let visible_end = (scroll_offset + inner_height.max(1)).min(visual_rows.len());
        let mut items: Vec<ListItem> = Vec::new();
        let mut selected_row = None;

        for row in visual_rows
            .iter()
            .skip(scroll_offset)
            .take(visible_end.saturating_sub(scroll_offset))
        {
            match row {
                QuickOpenVisualRow::SectionHeader(section) => {
                    let label = match section {
                        QuickOpenSection::Pinned => {
                            rust_i18n::t!("dialogs.quick_open.section_pinned", count => num_pinned)
                                .to_string()
                        }
                        QuickOpenSection::Recent => {
                            rust_i18n::t!("dialogs.quick_open.section_recent", count => num_recent)
                                .to_string()
                        }
                        QuickOpenSection::Pages => {
                            rust_i18n::t!("dialogs.quick_open.section_pages", count => num_pages)
                                .to_string()
                        }
                        QuickOpenSection::Properties => rust_i18n::t!(
                            "dialogs.quick_open.section_properties",
                            count => num_properties
                        )
                        .to_string(),
                        QuickOpenSection::Tags => {
                            rust_i18n::t!("dialogs.quick_open.section_tags", count => num_tags)
                                .to_string()
                        }
                        QuickOpenSection::PageTags => rust_i18n::t!(
                            "dialogs.quick_open.section_page_tags",
                            count => num_page_tags
                        )
                        .to_string(),
                        QuickOpenSection::Blocks => {
                            rust_i18n::t!("dialogs.quick_open.section_blocks", count => num_blocks)
                                .to_string()
                        }
                    };
                    items.push(ListItem::new(label).style(overlay_section_header_style(config)));
                }
                QuickOpenVisualRow::Spacer => items.push(ListItem::new("")),
                QuickOpenVisualRow::BlockPageHeader(page_name) => items
                    .push(ListItem::new(page_name.clone()).style(overlay_meta_text_style(config))),
                QuickOpenVisualRow::Placeholder => items.push(
                    ListItem::new(rust_i18n::t!("dialogs.quick_open.placeholder").to_string())
                        .style(overlay_placeholder_style(config)),
                ),
                QuickOpenVisualRow::Result(result_index) => {
                    if quick_open.selected == *result_index {
                        selected_row = Some(items.len());
                    }
                    let result = &quick_open.results[*result_index];
                    let item = match result {
                        QuickOpenResult::PinnedPage {
                            display_name,
                            origin_label,
                            ..
                        } => {
                            ListItem::new(format_quick_open_result_line(display_name, origin_label))
                        }
                        QuickOpenResult::RecentTarget {
                            display_name,
                            origin_label,
                            ..
                        } => {
                            ListItem::new(format_quick_open_result_line(display_name, origin_label))
                        }
                        QuickOpenResult::Page {
                            display_name,
                            origin_label,
                            ..
                        } => {
                            ListItem::new(format_quick_open_result_line(display_name, origin_label))
                        }
                        QuickOpenResult::Tag { display_name, .. }
                        | QuickOpenResult::PageTagValue { display_name, .. }
                        | QuickOpenResult::PropertyKey { display_name, .. }
                        | QuickOpenResult::PropertyValue { display_name, .. } => {
                            ListItem::new(format!("  {}", display_name))
                        }
                        QuickOpenResult::CreateNewPage { title } => ListItem::new(
                            rust_i18n::t!("dialogs.quick_open.create_new", name => title)
                                .to_string(),
                        ),
                        QuickOpenResult::Block { text, .. } => ListItem::new(format!(
                            "• {}",
                            block_list_preview(text, quick_open.input().trim())
                        )),
                    };
                    items.push(item);
                }
            }
        }

        let mut state = ListState::default();
        if let Some(selected_row) = selected_row {
            state.select(Some(selected_row.min(items.len().saturating_sub(1))));
        }

        let list = List::new(items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_set(overlay_border_set(config))
                    .border_style(overlay_border_style(config))
                    .title(overlay_title_line(
                        config,
                        rust_i18n::t!("dialogs.quick_open.results_title").to_string(),
                    )),
            )
            .style(overlay_text_style(config))
            .highlight_style(overlay_selection_style(config));

        frame.render_stateful_widget(list, chunks[1], &mut state);

        // Render scrollbar (v1.1)
        if !visual_rows.is_empty() && visual_rows.len() > inner_height.max(1) {
            let scrollbar_area = Rect {
                x: chunks[1].x + chunks[1].width.saturating_sub(1),
                y: chunks[1].y + 1,
                width: 1,
                height: chunks[1].height.saturating_sub(2),
            };
            let scrollbar_lines = build_command_list_scrollbar_lines(
                visual_rows.len(),
                inner_height.max(1),
                scroll_offset,
                scrollbar_area.height as usize,
            );
            frame.render_widget(Paragraph::new(scrollbar_lines), scrollbar_area);
        }

        if show_block_detail {
            let detail_text = selected_block_detail(
                &quick_open.results,
                quick_open.selected,
                quick_open.input().trim(),
            )
            .unwrap_or_default();
            let detail = Paragraph::new(detail_text)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_set(overlay_border_set(config))
                        .border_style(overlay_border_style(config))
                        .title(overlay_title_line(
                            config,
                            rust_i18n::t!("dialogs.quick_open.details_title").to_string(),
                        )),
                )
                .style(overlay_text_style(config))
                .wrap(Wrap { trim: true });
            frame.render_widget(detail, chunks[2]);
        }
    }

    if rename_page_dialog.is_open() {
        let overlay_area = centered_rect(60, 30, area);
        frame.render_widget(Clear, overlay_area);

        let frame_block = Block::default()
            .borders(Borders::ALL)
            .border_set(overlay_border_set(config))
            .border_style(overlay_border_style(config))
            .title(overlay_title_line(
                config,
                rust_i18n::t!("dialogs.rename_page.title").to_string(),
            ));
        let inner_area = frame_block.inner(overlay_area);
        frame.render_widget(frame_block, overlay_area);

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(3), Constraint::Length(2)].as_ref())
            .split(inner_area);

        render_single_line_overlay_input(
            frame,
            chunks[0],
            config,
            rust_i18n::t!("dialogs.rename_page.input_title").to_string(),
            rename_page_dialog.input_state(),
            true,
        );

        let hint_line = match rename_page_dialog.hint.as_ref() {
            Some(RenameDialogHint::EmptyName) => {
                rust_i18n::t!("dialogs.rename_page.hint_empty").to_string()
            }
            Some(RenameDialogHint::ForbiddenCharacter { character }) => rust_i18n::t!(
                "dialogs.rename_page.hint_forbidden_character",
                character => character.to_string()
            )
            .to_string(),
            Some(RenameDialogHint::ReservedName { name }) => {
                rust_i18n::t!("dialogs.rename_page.hint_reserved", name => name.clone()).to_string()
            }
            Some(RenameDialogHint::KeyCollision) => {
                rust_i18n::t!("dialogs.rename_page.hint_collision").to_string()
            }
            Some(RenameDialogHint::RenameFailed) => {
                rust_i18n::t!("dialogs.rename_page.hint_failed").to_string()
            }
            None => String::new(),
        };
        let hint_widget = Paragraph::new(hint_line).style(if rename_page_dialog.hint.is_some() {
            overlay_error_style(config)
        } else {
            overlay_help_text_style(config, false)
        });
        frame.render_widget(hint_widget, chunks[1]);
    }

    if delete_page_dialog.is_open() {
        let overlay_area = delete_page_dialog_overlay_area(area, delete_page_dialog);
        frame.render_widget(Clear, overlay_area);

        let frame_block = Block::default()
            .borders(Borders::ALL)
            .border_set(overlay_border_set(config))
            .border_style(overlay_border_style(config))
            .title(overlay_title_line(
                config,
                rust_i18n::t!("dialogs.delete_page.title").to_string(),
            ));
        let inner_area = frame_block.inner(overlay_area);
        frame.render_widget(frame_block, overlay_area);

        let text = if delete_page_dialog.is_journal_page {
            rust_i18n::t!(
                "dialogs.delete_page.confirm_message_journal",
                name => delete_page_dialog.page_display_name.clone()
            )
            .to_string()
        } else {
            rust_i18n::t!(
                "dialogs.delete_page.confirm_message",
                name => delete_page_dialog.page_display_name.clone()
            )
            .to_string()
        };

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(3), Constraint::Min(1)].as_ref())
            .split(inner_area);

        let message = Paragraph::new(text)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_set(overlay_border_set(config))
                    .border_style(overlay_help_border_style(config, false)),
            )
            .style(overlay_help_text_style(config, false))
            .wrap(Wrap { trim: true });
        frame.render_widget(message, chunks[0]);

        if delete_page_dialog.error {
            let mut lines = vec![rust_i18n::t!("dialogs.delete_page.error_failed").to_string()];
            if delete_page_dialog.error_trash_failed {
                lines.push(rust_i18n::t!("dialogs.delete_page.error_trash_hint").to_string());
            }
            if let Some(cause) = delete_page_dialog.error_cause.as_ref() {
                lines.push(
                    rust_i18n::t!("dialogs.delete_page.error_cause", cause => cause.clone())
                        .to_string(),
                );
            }
            let error = Paragraph::new(lines.join("\n"))
                .style(overlay_error_style(config))
                .wrap(Wrap { trim: true });
            frame.render_widget(error, chunks[1]);
        }
    }

    if move_page_dialog.is_open() {
        let overlay_area = move_page_dialog_overlay_area(area, move_page_dialog);
        frame.render_widget(Clear, overlay_area);

        let frame_block = Block::default()
            .borders(Borders::ALL)
            .border_set(overlay_border_set(config))
            .border_style(overlay_border_style(config))
            .title(overlay_title_line(
                config,
                rust_i18n::t!("dialogs.move_page_to_workspace.title").to_string(),
            ));
        let inner_area = frame_block.inner(overlay_area);
        frame.render_widget(frame_block, overlay_area);

        let hint_line = move_page_dialog_hint_text(move_page_dialog);
        let hint_height = move_page_dialog_hint_height(area, move_page_dialog);
        let chunks = move_page_dialog_sections(inner_area, hint_height);

        let name_line = Paragraph::new(
            rust_i18n::t!(
                "dialogs.move_page_to_workspace.page_name",
                name => move_page_dialog.page_display_name.clone()
            )
            .to_string(),
        )
        .style(overlay_meta_text_style(config));
        frame.render_widget(name_line, chunks[0]);

        render_single_line_overlay_input(
            frame,
            chunks[1],
            config,
            rust_i18n::t!("dialogs.move_page_to_workspace.input_title").to_string(),
            move_page_dialog.input_state(),
            matches!(
                move_page_dialog.focus,
                MovePageToWorkspaceDialogFocus::PathInput
            ),
        );

        let checkbox_prefix = if move_page_dialog.keep_placeholder_page {
            "[x]"
        } else {
            "[ ]"
        };
        let checkbox_line = format!(
            "{} {}",
            checkbox_prefix,
            rust_i18n::t!("dialogs.move_page_to_workspace.keep_placeholder_label")
        );
        let checkbox_widget = Paragraph::new(checkbox_line).style(
            if matches!(
                move_page_dialog.focus,
                MovePageToWorkspaceDialogFocus::KeepPlaceholderToggle
            ) {
                overlay_focused_selection_style(config)
            } else {
                overlay_text_style(config)
            },
        );
        frame.render_widget(checkbox_widget, chunks[2]);

        let linked_pages_info = Paragraph::new(
            rust_i18n::t!("dialogs.move_page_to_workspace.linked_pages_info").to_string(),
        )
        .wrap(Wrap { trim: true })
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_set(overlay_border_set(config))
                .border_style(overlay_help_border_style(config, false)),
        )
        .style(overlay_help_text_style(config, false));
        frame.render_widget(linked_pages_info, chunks[4]);

        let tree_border_style = if matches!(
            move_page_dialog.focus,
            MovePageToWorkspaceDialogFocus::LinkedPageTree
        ) {
            overlay_focus_style(config)
        } else {
            overlay_border_style(config)
        };
        let tree_highlight_style = if matches!(
            move_page_dialog.focus,
            MovePageToWorkspaceDialogFocus::LinkedPageTree
        ) {
            overlay_focused_selection_style(config)
        } else {
            overlay_unfocused_selection_style(config)
        };
        let tree_area = chunks[5];
        let tree_viewport_rows = tree_area.height.saturating_sub(2) as usize;
        let tree_scroll_offset =
            move_page_dialog.effective_linked_page_scroll_offset(tree_viewport_rows);
        let linked_page_items: Vec<ListItem> = if move_page_dialog.linked_page_rows().is_empty() {
            vec![ListItem::new(Line::styled(
                rust_i18n::t!("dialogs.move_page_to_workspace.linked_pages_empty").to_string(),
                overlay_placeholder_style(config),
            ))]
        } else {
            move_page_dialog
                .linked_page_rows()
                .iter()
                .skip(tree_scroll_offset)
                .take(tree_viewport_rows.max(1))
                .map(|row| {
                    let checkbox = if row.selected { "[x]" } else { "[ ]" };
                    let indent = "  ".repeat(row.depth);
                    let mut text = format!("{}{} {}", indent, checkbox, row.display_name);
                    if row.destination_collision {
                        text.push_str(" — ");
                        text.push_str(
                            rust_i18n::t!(
                                "dialogs.move_page_to_workspace.linked_page_collision_hint"
                            )
                            .as_ref(),
                        );
                    }
                    ListItem::new(Line::from(text))
                })
                .collect()
        };
        let mut tree_state = ListState::default();
        if !move_page_dialog.linked_page_rows().is_empty() {
            tree_state.select(
                move_page_dialog
                    .active_linked_page_row()
                    .map(|index| index.saturating_sub(tree_scroll_offset))
                    .filter(|index| *index < linked_page_items.len()),
            );
        }
        let tree_list = List::new(linked_page_items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_set(overlay_border_set(config))
                    .border_style(tree_border_style)
                    .title(overlay_title_line(
                        config,
                        rust_i18n::t!("dialogs.move_page_to_workspace.linked_pages_title")
                            .to_string(),
                    )),
            )
            .style(overlay_text_style(config))
            .highlight_style(tree_highlight_style);
        frame.render_stateful_widget(tree_list, tree_area, &mut tree_state);

        if move_page_dialog.linked_page_rows().len() > tree_viewport_rows.max(1) {
            let scrollbar_area = Rect {
                x: tree_area.x + tree_area.width.saturating_sub(1),
                y: tree_area.y + 1,
                width: 1,
                height: tree_area.height.saturating_sub(2),
            };
            let scrollbar_lines = build_command_list_scrollbar_lines(
                move_page_dialog.linked_page_rows().len(),
                tree_viewport_rows.max(1),
                tree_scroll_offset,
                scrollbar_area.height as usize,
            );
            frame.render_widget(Paragraph::new(scrollbar_lines), scrollbar_area);
        }

        if let Some(hint_line) = hint_line {
            let hint_widget = Paragraph::new(hint_line)
                .style(overlay_error_style(config))
                .wrap(Wrap { trim: true });
            frame.render_widget(hint_widget, chunks[6]);
        }
    }

    if command_list.is_open() {
        let max_key_len = command_list.max_key_len();
        let filter_title = rust_i18n::t!("dialogs.command_list.filter").to_string();
        let dialog_title = rust_i18n::t!("dialogs.command_list.title").to_string();
        let no_results_label = rust_i18n::t!("dialogs.command_list.no_results").to_string();
        let filter_width =
            filter_title.chars().count() + 2 + command_list.filter_query().chars().count();
        let content_width = command_list.dialog_content_width().max(filter_width);
        let content_height = command_list.dialog_content_height() as u16;
        let min_width = 40usize;
        let max_width = ((area.width as f32) * 0.8) as usize;
        let max_width = max_width.max(20).min(area.width as usize);
        let dialog_width = (content_width + 2).max(min_width).min(max_width.min(120));

        let min_height = 10u16;
        let max_height = ((area.height as f32) * 0.8) as u16;
        let max_height = max_height.max(6).min(area.height);
        let dialog_height = (content_height + 5).max(min_height).min(max_height);

        let overlay_area = Rect {
            x: (area.width.saturating_sub(dialog_width as u16)) / 2,
            y: (area.height.saturating_sub(dialog_height)) / 2,
            width: dialog_width as u16,
            height: dialog_height,
        };
        frame.render_widget(Clear, overlay_area);

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(3), Constraint::Min(5)].as_ref())
            .split(overlay_area);

        render_single_line_overlay_input(
            frame,
            chunks[0],
            config,
            filter_title,
            command_list.filter_input_state(),
            true,
        );

        let inner_height = chunks[1].height.saturating_sub(2) as usize;
        command_list.set_viewport_height(inner_height.max(1));
        let scroll_offset = command_list.scroll_offset();
        let entries = command_list.visible_entries();
        let showing_no_results = command_list.showing_no_results();
        let display_len = entries.len() + usize::from(showing_no_results);

        let mut items = Vec::<ListItem>::new();
        let visible_end = (scroll_offset + inner_height.max(1)).min(display_len);
        for display_index in scroll_offset..visible_end {
            if let Some(entry) = entries.get(display_index) {
                let item = match entry.kind {
                    CommandListEntryKind::Spacer => ListItem::new(Line::from("")),
                    CommandListEntryKind::SectionHeader => ListItem::new(Line::styled(
                        entry.label.clone(),
                        overlay_section_header_style(config),
                    )),
                    CommandListEntryKind::EmptySectionHint => ListItem::new(Line::styled(
                        format!("  {}", entry.label),
                        overlay_placeholder_style(config),
                    )),
                    CommandListEntryKind::Binding => {
                        let key = format!("{:width$}", entry.keys, width = max_key_len);
                        let text = format!("{}  {}", key, entry.label);
                        ListItem::new(Line::from(text))
                    }
                };
                items.push(item);
            } else {
                items.push(ListItem::new(Line::styled(
                    format!("  {}", no_results_label),
                    overlay_placeholder_style(config),
                )));
            }
        }

        let mut state = ListState::default();
        state.select(
            command_list
                .selected_index()
                .map(|index| index.saturating_sub(scroll_offset))
                .filter(|index| *index < items.len()),
        );

        let list = List::new(items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_set(overlay_border_set(config))
                    .border_style(overlay_border_style(config))
                    .title(dialog_title),
            )
            .style(overlay_text_style(config))
            .highlight_style(overlay_selection_style(config));
        frame.render_stateful_widget(list, chunks[1], &mut state);

        if display_len > inner_height {
            let scrollbar_area = Rect {
                x: chunks[1].x + chunks[1].width.saturating_sub(1),
                y: chunks[1].y + 1,
                width: 1,
                height: chunks[1].height.saturating_sub(2),
            };
            let scrollbar_lines = build_command_list_scrollbar_lines(
                display_len,
                inner_height.max(1),
                scroll_offset,
                scrollbar_area.height as usize,
            );
            frame.render_widget(Paragraph::new(scrollbar_lines), scrollbar_area);
        }
    }
}

pub(crate) fn render_code_copy_chooser(
    frame: &mut Frame<'_>,
    area: Rect,
    config: &AppConfig,
    chooser: &crate::ui::code_copy_chooser::CodeCopyChooserState,
) {
    let overlay_area = centered_rect(70, 60, area);
    frame.render_widget(Clear, overlay_area);
    let title = rust_i18n::t!("dialogs.code_copy.title").to_string();
    let help = rust_i18n::t!("dialogs.code_copy.help").to_string();
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(3), Constraint::Length(2)])
        .split(overlay_area);
    let list_area = layout[0];
    let frame_block = Block::default()
        .borders(Borders::ALL)
        .border_set(overlay_border_set(config))
        .border_style(overlay_border_style(config))
        .title(overlay_title_line(config, title));
    let inner = frame_block.inner(list_area);
    let visible = chooser.visible_range(inner.height.max(1) as usize);
    let start = visible.start;
    let end = visible.end;
    let items = chooser
        .entries()
        .iter()
        .enumerate()
        .skip(start)
        .take(end.saturating_sub(start))
        .map(|(index, entry)| {
            let label = if entry.label.starts_with("Inline code") {
                rust_i18n::t!("dialogs.code_copy.inline_code").to_string()
            } else {
                rust_i18n::t!("dialogs.code_copy.fenced_code").to_string()
            };
            let language = entry
                .label
                .split_once('(')
                .and_then(|(_, suffix)| suffix.strip_suffix(')'))
                .map(|language| format!(" ({language})"))
                .unwrap_or_default();
            let line = format!("{:>3}. {}{}  {}", index + 1, label, language, entry.preview);
            ListItem::new(line).style(overlay_text_style(config))
        })
        .collect::<Vec<_>>();
    let mut list_state = ListState::default();
    list_state.select(Some(chooser.selected().saturating_sub(start)));
    let list = List::new(items)
        .block(frame_block)
        .style(overlay_text_style(config))
        .highlight_style(overlay_focused_selection_style(config));
    frame.render_stateful_widget(list, list_area, &mut list_state);
    frame.render_widget(
        Paragraph::new(help)
            .style(overlay_help_text_style(config, true))
            .wrap(Wrap { trim: true }),
        layout[1],
    );
    if chooser.entries().len() > inner.height as usize {
        let scrollbar_area = Rect {
            x: list_area.x + list_area.width.saturating_sub(1),
            y: list_area.y + 1,
            width: 1,
            height: list_area.height.saturating_sub(2),
        };
        let lines = build_command_list_scrollbar_lines(
            chooser.entries().len(),
            inner.height.max(1) as usize,
            start,
            scrollbar_area.height as usize,
        );
        frame.render_widget(Paragraph::new(lines), scrollbar_area);
    }
}

pub(crate) fn render_template_picker(
    frame: &mut Frame<'_>,
    area: Rect,
    config: &AppConfig,
    picker: &crate::ui::template_picker::TemplatePickerState,
) {
    let overlay_area = centered_rect(70, 65, area);
    frame.render_widget(Clear, overlay_area);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(3),
            Constraint::Length(2),
        ])
        .split(overlay_area);
    let title = rust_i18n::t!("dialogs.template_picker.title").to_string();

    render_single_line_overlay_input(
        frame,
        chunks[0],
        config,
        rust_i18n::t!("dialogs.template_picker.filter").to_string(),
        picker.filter_input(),
        true,
    );
    let visible = picker.filtered_entries().collect::<Vec<_>>();
    let items = if visible.is_empty() {
        let hint = if picker.entries().is_empty() {
            rust_i18n::t!("dialogs.template_picker.empty").to_string()
        } else {
            rust_i18n::t!("dialogs.template_picker.no_match").to_string()
        };
        vec![ListItem::new(hint).style(overlay_placeholder_style(config))]
    } else {
        visible
            .iter()
            .map(|entry| {
                let alias = entry
                    .reference
                    .mount_alias
                    .as_ref()
                    .map_or_else(String::new, |alias| format!(" [{alias}]"));
                let duplicate = if entry.duplicate_name {
                    format!(" {}", rust_i18n::t!("dialogs.template_picker.duplicate"))
                } else {
                    String::new()
                };
                ListItem::new(format!(
                    "{} — {}{}{}",
                    entry.reference.name, entry.source_display_name, alias, duplicate
                ))
                .style(overlay_text_style(config))
            })
            .collect()
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(overlay_border_set(config))
        .border_style(overlay_border_style(config))
        .title(overlay_title_line(config, title));
    let mut state = ListState::default();
    if !visible.is_empty() {
        state.select(Some(picker.selected().min(visible.len() - 1)));
    }
    frame.render_stateful_widget(
        List::new(items)
            .block(block)
            .highlight_style(overlay_focused_selection_style(config)),
        chunks[1],
        &mut state,
    );
    frame.render_widget(
        Paragraph::new(rust_i18n::t!("dialogs.template_picker.help").to_string())
            .style(overlay_help_text_style(config, true))
            .wrap(Wrap { trim: true }),
        chunks[2],
    );
}

pub(crate) fn code_copy_chooser_viewport_height(area: Rect) -> usize {
    centered_rect(70, 60, area).height.saturating_sub(4).max(1) as usize
}

fn format_quick_open_result_line(display_name: &str, origin_label: &Option<String>) -> String {
    match origin_label.as_deref() {
        Some(origin) if !origin.is_empty() => format!("  {}  [{}]", display_name, origin),
        _ => format!("  {}", display_name),
    }
}

/// The failure message (reason, hint, cause) wraps over several rows, so the
/// dialog grows once a delete has failed.
fn delete_page_dialog_overlay_area(area: Rect, delete_page_dialog: &DeletePageDialogState) -> Rect {
    let height_percent = if delete_page_dialog.error { 60 } else { 25 };
    centered_rect(60, height_percent, area)
}

fn move_page_dialog_base_overlay_area(area: Rect) -> Rect {
    centered_rect(
        MOVE_PAGE_DIALOG_WIDTH_PERCENT,
        MOVE_PAGE_DIALOG_HEIGHT_PERCENT,
        area,
    )
}

fn move_page_dialog_overlay_area(
    area: Rect,
    move_page_dialog: &MovePageToWorkspaceDialogState,
) -> Rect {
    let base_area = move_page_dialog_base_overlay_area(area);
    let hint_height = move_page_dialog_hint_height(area, move_page_dialog);
    let extra_height = hint_height.saturating_sub(1);
    Rect {
        x: base_area.x,
        y: base_area.y,
        width: base_area.width,
        height: base_area.height.saturating_add(extra_height),
    }
}

fn move_page_dialog_hint_height(
    area: Rect,
    move_page_dialog: &MovePageToWorkspaceDialogState,
) -> u16 {
    let Some(hint_text) = move_page_dialog_hint_text(move_page_dialog) else {
        return 0;
    };

    let base_area = move_page_dialog_base_overlay_area(area);
    let inner_width = base_area.width.saturating_sub(2) as usize;
    let desired_height = wrapped_line_count(&hint_text, inner_width) as u16;
    let base_bottom = base_area.y.saturating_add(base_area.height);
    let area_bottom = area.y.saturating_add(area.height);
    let extra_capacity = area_bottom.saturating_sub(base_bottom);
    1u16.saturating_add(desired_height.saturating_sub(1).min(extra_capacity))
}

fn move_page_dialog_hint_text(move_page_dialog: &MovePageToWorkspaceDialogState) -> Option<String> {
    match move_page_dialog.hint.as_ref()? {
        MovePageToWorkspaceDialogHint::EmptyPath => {
            Some(rust_i18n::t!("dialogs.move_page_to_workspace.hint_empty").to_string())
        }
        MovePageToWorkspaceDialogHint::SameWorkspace => {
            Some(rust_i18n::t!("dialogs.move_page_to_workspace.hint_same_workspace").to_string())
        }
        MovePageToWorkspaceDialogHint::DestinationExists => Some(
            rust_i18n::t!("dialogs.move_page_to_workspace.hint_destination_exists").to_string(),
        ),
        MovePageToWorkspaceDialogHint::NewTargetNeedsCreationConfirmation => Some(
            rust_i18n::t!(
                "dialogs.move_page_to_workspace.hint_new_target_needs_creation_confirmation"
            )
            .to_string(),
        ),
        MovePageToWorkspaceDialogHint::NewTargetCreationConfirmed => Some(
            rust_i18n::t!("dialogs.move_page_to_workspace.hint_new_target_creation_confirmed")
                .to_string(),
        ),
        MovePageToWorkspaceDialogHint::MoveFailed => {
            Some(rust_i18n::t!("dialogs.move_page_to_workspace.hint_failed").to_string())
        }
        MovePageToWorkspaceDialogHint::SourceChanged(page) => Some(
            rust_i18n::t!(
                "dialogs.move_page_to_workspace.hint_source_changed",
                page = page.as_str()
            )
            .to_string(),
        ),
        MovePageToWorkspaceDialogHint::TargetDisconnected(folder) => Some(
            rust_i18n::t!(
                "dialogs.move_page_to_workspace.hint_target_disconnected",
                folder = folder.as_str()
            )
            .to_string(),
        ),
    }
}

fn move_page_dialog_sections(inner_area: Rect, hint_height: u16) -> std::rc::Rc<[Rect]> {
    Layout::default()
        .direction(Direction::Vertical)
        .constraints(
            [
                Constraint::Length(2),
                Constraint::Length(3),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(3),
                Constraint::Min(3),
                Constraint::Length(hint_height),
            ]
            .as_ref(),
        )
        .split(inner_area)
}

fn workspace_switcher_overlay_area(
    area: Rect,
    workspace_switcher: &WorkspaceSwitcherState,
) -> Rect {
    let base_area = centered_rect(70, 60, area);
    let info_text = workspace_switcher_info_text(workspace_switcher);
    let info_title = workspace_switcher_info_title(workspace_switcher);
    let info_height = workspace_switcher_info_height(base_area.width, &info_title, &info_text);
    let error_height = if workspace_switcher.error.is_some() {
        2
    } else {
        0
    };
    let desired_height = 6 + 3 + info_height + error_height;
    let max_height = area.height.saturating_sub(2).max(1);
    let actual_height = desired_height.min(max_height);

    Rect {
        x: base_area.x,
        y: area.y + area.height.saturating_sub(actual_height) / 2,
        width: base_area.width,
        height: actual_height,
    }
}

fn workspace_switcher_info_title(workspace_switcher: &WorkspaceSwitcherState) -> String {
    match workspace_switcher.confirmation() {
        Some(WorkspaceConfirmation::NonEmptyDirectory) => {
            rust_i18n::t!("dialogs.workspace_switcher.confirm_non_empty_title").to_string()
        }
        Some(WorkspaceConfirmation::MissingWorkspace) => {
            rust_i18n::t!("dialogs.workspace_switcher.confirm_missing_title").to_string()
        }
        None => String::new(),
    }
}

fn workspace_switcher_info_text(workspace_switcher: &WorkspaceSwitcherState) -> String {
    match workspace_switcher.confirmation() {
        Some(WorkspaceConfirmation::NonEmptyDirectory) => {
            rust_i18n::t!("dialogs.workspace_switcher.confirm_non_empty_message").to_string()
        }
        Some(WorkspaceConfirmation::MissingWorkspace) => rust_i18n::t!(
            "dialogs.workspace_switcher.confirm_missing_message",
            path = workspace_switcher
                .confirmation_path()
                .map(|path| path.display().to_string())
                .unwrap_or_default()
        )
        .to_string(),
        None => workspace_switcher_help_text(workspace_switcher),
    }
}

fn workspace_switcher_help_text(workspace_switcher: &WorkspaceSwitcherState) -> String {
    if matches!(workspace_switcher.focus, WorkspaceSwitcherFocus::RecentList) {
        if workspace_switcher.is_startup_selection() {
            rust_i18n::t!("dialogs.workspace_switcher.help_recent_startup").to_string()
        } else {
            rust_i18n::t!("dialogs.workspace_switcher.help_recent").to_string()
        }
    } else if workspace_switcher.is_startup_selection() {
        rust_i18n::t!("dialogs.workspace_switcher.help_path_startup").to_string()
    } else {
        rust_i18n::t!("dialogs.workspace_switcher.help_path").to_string()
    }
}

fn workspace_switcher_info_height(overlay_width: u16, title: &str, help_text: &str) -> u16 {
    let inner_width = overlay_width.saturating_sub(2) as usize;
    // A word wider than the box, such as a path, is split over further lines.
    let split_lines: usize = help_text
        .split_whitespace()
        .map(|word| word.chars().count().saturating_sub(1) / inner_width.max(1))
        .sum();
    let wrapped_lines = wrapped_line_count(help_text, inner_width) + split_lines;
    let title_lines = usize::from(!title.is_empty());
    ((wrapped_lines + title_lines) as u16)
        .saturating_add(2)
        .max(3)
}

pub(super) fn wrapped_line_count(text: &str, width: usize) -> usize {
    if width == 0 {
        return text.lines().count().max(1);
    }

    let mut total = 0usize;
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            total += 1;
            continue;
        }

        let mut current_width = 0usize;
        let mut line_count = 1usize;
        for word in line.split_whitespace() {
            let word_width = word.chars().count();
            if current_width == 0 {
                current_width = word_width;
                continue;
            }

            if current_width + 1 + word_width <= width {
                current_width += 1 + word_width;
            } else {
                line_count += 1;
                current_width = word_width;
            }
        }

        total += line_count;
    }

    total.max(1)
}

pub(super) fn task_due_dialog_overlay_rect(area: Rect, min_height: u16) -> Rect {
    crate::app::runtime::render_cycle::overlay_primitives::responsive_overlay_rect(
        area, 96, 85, 34, min_height,
    )
}

pub(crate) fn render_task_due_dialog(
    frame: &mut Frame<'_>,
    area: Rect,
    config: &AppConfig,
    dialog: &crate::ui::task_due_dialog::TaskDueDialogState,
) {
    let measuring_rect = task_due_dialog_overlay_rect(area, 1);
    let inner_width = measuring_rect.width.saturating_sub(2).max(1) as usize;
    let validation = rust_i18n::t!(dialog.validation_message_key()).to_string();
    let remove_label = if dialog.has_due {
        rust_i18n::t!("dialogs.task_due.remove").to_string()
    } else {
        rust_i18n::t!("dialogs.task_due.remove_disabled").to_string()
    };
    let footer = if dialog.linked {
        format!(
            "{}\n{}",
            rust_i18n::t!("dialogs.task_due.linked_hint"),
            rust_i18n::t!("dialogs.task_due.confirm_hint")
        )
    } else {
        rust_i18n::t!("dialogs.task_due.confirm_hint").to_string()
    };
    let heights = [
        wrapped_line_count(&dialog.task_label, inner_width),
        3,
        wrapped_line_count(&validation, inner_width),
        wrapped_line_count(&format!("  {remove_label}"), inner_width),
        wrapped_line_count(&footer, inner_width),
    ];
    let min_height = heights
        .iter()
        .sum::<usize>()
        .saturating_add(2)
        .min(u16::MAX as usize) as u16;
    let overlay = task_due_dialog_overlay_rect(area, min_height.max(10));
    frame.render_widget(Clear, overlay);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(overlay_border_set(config))
        .border_style(overlay_border_style(config))
        .title(overlay_title_line(
            config,
            rust_i18n::t!("dialogs.task_due.title").to_string(),
        ));
    let inner = block.inner(overlay);
    frame.render_widget(block, overlay);
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints(heights.map(|height| Constraint::Length(height.min(u16::MAX as usize) as u16)))
        .split(inner);
    frame.render_widget(
        Paragraph::new(dialog.task_label.clone())
            .wrap(Wrap { trim: true })
            .style(overlay_meta_text_style(config)),
        rows[0],
    );
    let date_border_style = if dialog.remove_focused {
        overlay_border_style(config)
    } else {
        overlay_selection_style(config)
    };
    frame.render_widget(
        Paragraph::new(dialog.input.clone())
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(date_border_style)
                    .title(rust_i18n::t!("dialogs.task_due.date").to_string()),
            )
            .style(overlay_text_style(config)),
        rows[1],
    );
    frame.render_widget(
        Paragraph::new(validation)
            .wrap(Wrap { trim: true })
            .style(overlay_help_text_style(
                config,
                dialog.valid_date().is_none(),
            )),
        rows[2],
    );
    let remove_style = if dialog.has_due && dialog.remove_focused {
        overlay_selection_style(config)
    } else if dialog.has_due {
        overlay_text_style(config)
    } else {
        overlay_help_text_style(config, false)
    };
    frame.render_widget(
        Paragraph::new(if dialog.remove_focused {
            format!("> {remove_label}")
        } else {
            format!("  {remove_label}")
        })
        .wrap(Wrap { trim: true })
        .style(remove_style),
        rows[3],
    );
    frame.render_widget(
        Paragraph::new(footer)
            .wrap(Wrap { trim: true })
            .style(overlay_help_text_style(config, false)),
        rows[4],
    );
    if !dialog.remove_focused {
        let cursor_x = rows[1]
            .x
            .saturating_add(1)
            .saturating_add(dialog.cursor.min(u16::MAX as usize) as u16)
            .min(rows[1].right().saturating_sub(2));
        frame.set_cursor_position((cursor_x, rows[1].y.saturating_add(1)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::style::{Color, Modifier};

    use crate::app::main_loop_helpers::{CommandListSection, command_list_section_title};
    use crate::core::commands::table_editor::{TableAlignment, TableEditorData};
    use crate::core::document::{BlockId, PageKey};
    use crate::ui::page_lifecycle_dialog::{
        DeletePageDialogState, MovePageToWorkspaceDialogState, RenamePageDialogState,
    };
    use crate::ui::table_editor::TableEditorState;

    #[test]
    fn pck13_command_list_renders_four_english_sections_in_fixed_order() {
        let locales = [
            (
                "en",
                include_str!("../../../../locales/en.yml"),
                ["Global", "Selection mode", "Edit mode", "Visual mode"],
            ),
            (
                "de",
                include_str!("../../../../locales/de.yml"),
                ["Global", "Selektionsmodus", "Editiermodus", "Visualmodus"],
            ),
        ];

        for (locale_name, source, expected_titles) in locales {
            let locale: serde_yaml::Value =
                serde_yaml::from_str(source).expect("embedded locale is valid YAML");
            let command_list_locale = locale
                .get("dialogs")
                .and_then(|dialogs| dialogs.get("command_list"))
                .expect("dialogs.command_list exists");
            for (key, expected) in [
                ("section_global", expected_titles[0]),
                ("section_selection_mode", expected_titles[1]),
                ("section_edit_mode", expected_titles[2]),
                ("section_visual_mode", expected_titles[3]),
            ] {
                assert_eq!(
                    command_list_locale
                        .get(key)
                        .and_then(serde_yaml::Value::as_str),
                    Some(expected),
                    "{locale_name}: locale value differs"
                );
            }

            if locale_name != "en" {
                continue;
            }
            let mut entries = Vec::new();
            for (index, section) in [
                CommandListSection::Global,
                CommandListSection::SelectionMode,
                CommandListSection::EditMode,
                CommandListSection::VisualMode,
            ]
            .into_iter()
            .enumerate()
            {
                if index > 0 {
                    entries.push(crate::ui::command_list::CommandListEntry::spacer());
                }
                entries.push(crate::ui::command_list::CommandListEntry::section_header(
                    command_list_section_title(section),
                ));
            }

            let config = AppConfig::default();
            let backend = TestBackend::new(80, 24);
            let mut terminal = Terminal::new(backend).expect("terminal should initialize");
            let mut quick_open = QuickOpenState::default();
            let mut command_list = CommandListState::new();
            command_list.open(entries);
            let workspace_switcher = WorkspaceSwitcherState::new();
            let rename_page_dialog = RenamePageDialogState::new();
            let delete_page_dialog = DeletePageDialogState::new();
            let move_page_dialog = MovePageToWorkspaceDialogState::new();

            terminal
                .draw(|frame| {
                    render_runtime_overlays(
                        frame,
                        Rect::new(0, 0, 80, 24),
                        OverlayRenderContext {
                            config: &config,
                            quick_open: &mut quick_open,
                            command_list: &mut command_list,
                            table_editor: None,
                            workspace_switcher: &workspace_switcher,
                            rename_page_dialog: &rename_page_dialog,
                            delete_page_dialog: &delete_page_dialog,
                            move_page_dialog: &move_page_dialog,
                        },
                    );
                })
                .expect("draw should succeed");

            let rendered = buffer_text(&terminal);
            let positions = expected_titles.map(|title| {
                rendered
                    .find(title)
                    .unwrap_or_else(|| panic!("{locale_name}: missing rendered title {title}"))
            });
            assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
        }
    }

    fn render_delete_dialog_text(delete_page_dialog: &DeletePageDialogState) -> String {
        let config = AppConfig::default();
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 80, 24),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");
        (0..24)
            .map(|y| buffer_line(&terminal, y))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn delete_dialog_failure_shows_cause_and_hard_delete_hint_on_80_columns() {
        let mut dialog = DeletePageDialogState::new();
        dialog.open("Delete Me".to_string(), false);
        dialog.mark_delete_failed(Some("simulated trash failure".to_string()), true);

        let rendered = render_delete_dialog_text(&dialog);

        assert!(rendered.contains("hard_delete"), "{rendered}");
        assert!(rendered.contains("simulated trash failure"), "{rendered}");
    }

    #[test]
    fn delete_dialog_hard_delete_failure_omits_hard_delete_hint() {
        let mut dialog = DeletePageDialogState::new();
        dialog.open("Delete Me".to_string(), false);
        dialog.mark_delete_failed(Some("permission denied".to_string()), false);

        let rendered = render_delete_dialog_text(&dialog);

        assert!(rendered.contains("permission denied"), "{rendered}");
        assert!(!rendered.contains("hard_delete"), "{rendered}");
    }

    #[test]
    fn workspace_switcher_renders_path_help_below_path_box_on_startup() {
        let config = AppConfig::default();
        let backend = TestBackend::new(120, 40);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        workspace_switcher.open_for_startup(vec![PathBuf::from("/tmp/workspace")]);

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 120, 40),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let rendered =
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .fold(String::new(), |mut acc, cell| {
                    acc.push_str(cell.symbol());
                    acc
                });

        assert!(rendered.contains("existing workspace"));
        assert!(rendered.contains("new directory"));
        assert!(!rendered.contains("Esc to quit Sinota."));
        assert!(!rendered.contains("Select a workspace."));
    }

    #[test]
    fn workspace_switcher_renders_recent_help_when_recent_list_has_focus() {
        let config = AppConfig::default();
        let backend = TestBackend::new(120, 40);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        workspace_switcher.open(vec![PathBuf::from("/tmp/workspace")]);

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 120, 40),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let rendered =
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .fold(String::new(), |mut acc, cell| {
                    acc.push_str(cell.symbol());
                    acc
                });

        assert!(rendered.contains("Select a workspace from the recent list."));
        assert!(!rendered.contains("press Delete to remove it from the list."));
        assert!(!rendered.contains("quit Sinota"));
    }

    #[test]
    fn workspace_switcher_renders_recent_startup_help_without_shortcut_prose() {
        let config = AppConfig::default();
        let backend = TestBackend::new(120, 40);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        workspace_switcher.open_for_startup(vec![PathBuf::from("/tmp/workspace")]);
        workspace_switcher.set_focus(WorkspaceSwitcherFocus::RecentList);

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 120, 40),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let rendered =
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .fold(String::new(), |mut acc, cell| {
                    acc.push_str(cell.symbol());
                    acc
                });

        assert!(rendered.contains("Select a workspace from the recent list."));
        assert!(!rendered.contains("press Delete to remove it from the list"));
        assert!(!rendered.contains("quit Sinota"));
    }

    #[test]
    fn workspace_switcher_grows_help_box_for_wrapped_startup_help_text() {
        let config = AppConfig::default();
        let backend = TestBackend::new(70, 20);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        workspace_switcher.open_for_startup(vec![PathBuf::from("/tmp/workspace")]);

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 70, 20),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let rendered =
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .fold(String::new(), |mut acc, cell| {
                    acc.push_str(cell.symbol());
                    acc
                });

        assert!(rendered.contains("existing workspace"));
        assert!(rendered.contains("new directory"));
        assert!(!rendered.contains("quit Sinota."));
    }

    #[test]
    fn workspace_switcher_renders_non_empty_confirmation_message() {
        let config = AppConfig::default();
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(temp_dir.path().join("foreign.txt"), "hello").unwrap();

        let backend = TestBackend::new(90, 24);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        workspace_switcher.open(Vec::new());
        workspace_switcher.set_input(temp_dir.path().display().to_string());
        let _ = workspace_switcher.submit(&config, None);

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 90, 24),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let rendered =
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .fold(String::new(), |mut acc, cell| {
                    acc.push_str(cell.symbol());
                    acc
                });

        assert!(rendered.contains("Use directory as workspace?"));
        assert!(rendered.contains("The selected directory is not empty"));
        assert!(rendered.contains("Sinota workspace."));
        assert!(!rendered.contains("Enter the path to an existing workspace"));
    }

    #[test]
    fn workspace_switcher_confirmation_grows_to_fit_wrapped_message() {
        let config = AppConfig::default();
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(temp_dir.path().join("foreign.txt"), "hello").unwrap();

        let backend = TestBackend::new(70, 22);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        workspace_switcher.open_for_startup(Vec::new());
        workspace_switcher.set_input(temp_dir.path().display().to_string());
        let _ = workspace_switcher.submit(&config, None);

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 70, 22),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let rendered =
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .fold(String::new(), |mut acc, cell| {
                    acc.push_str(cell.symbol());
                    acc
                });

        assert!(rendered.contains("The selected directory is not empty"));
        assert!(rendered.contains("appear"));
        assert!(rendered.contains("Sinota workspace."));
    }

    #[test]
    fn workspace_switcher_confirmation_for_a_missing_workspace_names_path_and_drive() {
        let config = AppConfig::default();
        let area = Rect::new(0, 0, 70, 24);
        let backend = TestBackend::new(area.width, area.height);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        workspace_switcher.open_for_startup(Vec::new());
        // Longer than the box, so it wraps within the word.
        workspace_switcher.ask_for_missing_workspace(PathBuf::from(format!(
            "/media/{}/notes-end",
            "x".repeat(90)
        )));

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    area,
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let rendered = buffer_text(&terminal);
        assert!(rendered.contains("Create a new workspace?"));
        assert!(rendered.contains("/media/xxx"));
        assert!(rendered.contains("notes-end"));
        assert!(rendered.contains("disconnected"));
        assert!(rendered.contains("created there."));
    }

    #[test]
    fn code_copy_chooser_overlay_renders_source_order_and_scroll_selection() {
        let config = AppConfig::default();
        let area = Rect::new(0, 0, 80, 24);
        let backend = TestBackend::new(area.width, area.height);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let source = "`first`\n```rust\nsecond\n```\n`third`";
        let mut chooser =
            crate::ui::code_copy_chooser::CodeCopyChooserState::new(BlockId::new(), source)
                .expect("multiple candidates should open chooser");
        chooser.move_selection(1);

        terminal
            .draw(|frame| render_code_copy_chooser(frame, area, &config, &chooser))
            .expect("draw should succeed");

        let rendered = buffer_text(&terminal);
        assert!(rendered.contains("Choose code to copy"));
        assert!(rendered.contains("second"));
        assert!(rendered.contains("Enter to copy"));
        assert_eq!(chooser.selected(), 1);

        let selected = chooser.selected();
        let scroll = chooser.scroll();
        terminal
            .resize(Rect::new(0, 0, 40, 12))
            .expect("terminal should resize");
        terminal
            .draw(|frame| {
                render_code_copy_chooser(frame, Rect::new(0, 0, 40, 12), &config, &chooser)
            })
            .expect("resized draw should succeed");
        assert_eq!(chooser.selected(), selected);
        assert_eq!(chooser.scroll(), scroll);
        assert!(buffer_text(&terminal).contains("second"));
    }

    fn sample_table_editor_state() -> TableEditorState {
        TableEditorState::open(
            TableEditorData {
                block_id: BlockId::new(),
                table_segment_byte_range: 0..32,
                original_block_text:
                    "| Name | Role |\n| --- | --- |\n| Alice Wonderland | Maintainer |\n| Bob | Developer |"
                        .to_string(),
                headers: vec!["Name".to_string(), "Role".to_string()],
                alignments: vec![TableAlignment::Left, TableAlignment::Right],
                rows: vec![
                    vec!["Alice Wonderland".to_string(), "Maintainer".to_string()],
                    vec!["Bob".to_string(), "Developer".to_string()],
                ],
                available_width: 20,
            },
            crate::core::config::TableConfig::default(),
        )
    }

    fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .fold(String::new(), |mut acc, cell| {
                acc.push_str(cell.symbol());
                acc
            })
    }

    fn buffer_line(terminal: &Terminal<TestBackend>, y: u16) -> String {
        let buffer = terminal.backend().buffer();
        (0..buffer.area.width)
            .map(|x| buffer[(x, y)].symbol())
            .collect::<String>()
    }

    fn find_text_position(terminal: &Terminal<TestBackend>, needle: &str) -> Option<(u16, u16)> {
        let buffer = terminal.backend().buffer();
        for y in 0..buffer.area.height {
            let line = buffer_line(terminal, y);
            if let Some(x) = line.find(needle) {
                return Some((x as u16, y));
            }
        }
        None
    }

    #[test]
    fn command_list_overlay_clips_filter_input_to_keep_cursor_visible() {
        let config = AppConfig::default();
        let area = Rect::new(0, 0, 24, 14);
        let backend = TestBackend::new(area.width, area.height);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        command_list.open(vec![crate::ui::command_list::CommandListEntry::binding(
            "Open".to_string(),
            "Enter".to_string(),
        )]);
        command_list.set_filter_query("abcdefghijklmnopqrstuvwxyz".to_string());
        command_list.move_filter_left();
        command_list.move_filter_left();
        command_list.move_filter_left();
        command_list.move_filter_left();
        command_list.move_filter_left();

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    area,
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let (_, filter_y) = find_text_position(&terminal, "efghijklmnopqrstuv")
            .expect("clipped filter segment should be visible");
        let rendered = buffer_line(&terminal, filter_y);

        assert!(
            rendered.contains("efghijklmnopqrstuv"),
            "expected clipped middle segment, got: {rendered}"
        );
        assert!(
            !rendered.contains("abc"),
            "expected left side to be clipped away, got: {rendered}"
        );
        let cursor_cell = &terminal.backend().buffer()[(20, filter_y)];
        assert_eq!(cursor_cell.bg, Color::White);
        assert_eq!(cursor_cell.fg, Color::Black);
    }

    #[test]
    fn command_list_no_results_uses_overlay_muted_text_color() {
        let mut config = AppConfig::default();
        config.visual.overlays.muted_text_color = Some(Color::Cyan);

        let area = Rect::new(0, 0, 80, 24);
        let backend = TestBackend::new(area.width, area.height);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        command_list.open(vec![crate::ui::command_list::CommandListEntry::binding(
            "Open".to_string(),
            "Enter".to_string(),
        )]);
        command_list.set_filter_query("zzz".to_string());

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    area,
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let label = "No command matches the current filter";
        let needle = label
            .split_whitespace()
            .take(2)
            .collect::<Vec<_>>()
            .join(" ");
        let (x, y) =
            find_text_position(&terminal, &needle).expect("no-results label should be rendered");
        let cell = &terminal.backend().buffer()[(x, y)];
        assert_eq!(cell.fg, Color::Cyan);
    }

    #[test]
    fn command_list_selected_row_uses_overlay_selection_colors() {
        let mut config = AppConfig::default();
        config.visual.overlays.selection_background_color = Some(Color::Blue);
        config.visual.overlays.selection_foreground_color = Some(Color::Yellow);

        let area = Rect::new(0, 0, 80, 24);
        let backend = TestBackend::new(area.width, area.height);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        command_list.open(vec![
            crate::ui::command_list::CommandListEntry::section_header("Global".to_string()),
            crate::ui::command_list::CommandListEntry::binding(
                "Quick Open".to_string(),
                "Ctrl+P".to_string(),
            ),
        ]);

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    area,
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let (x, y) =
            find_text_position(&terminal, "Quick Open").expect("selected row should be rendered");
        let cell = &terminal.backend().buffer()[(x, y)];
        assert_eq!(cell.fg, Color::Yellow);
        assert_eq!(cell.bg, Color::Blue);
    }

    #[test]
    fn quick_open_overlay_uses_overlay_title_color_for_results_and_details() {
        let mut config = AppConfig::default();
        config.visual.overlays.title_color = Some(Color::LightMagenta);

        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut document = crate::core::document::Document::new();
        let page = document.get_or_create_page("Alpha".to_string());
        let page_key = page.key.clone();
        let block_id = document.create_block_with_text("alpha block detail");
        document.add_root_block_to_page(&page_key, block_id);
        quick_open.open(&document);
        quick_open.set_input("alpha".to_string(), &document);
        quick_open.selected = quick_open.results.len().saturating_sub(1);

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 100, 30),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let results_title = "Results";
        let (results_x, results_y) =
            find_text_position(&terminal, results_title).expect("results title should render");
        let results_cell = &terminal.backend().buffer()[(results_x, results_y)];
        assert_eq!(results_cell.fg, Color::LightMagenta);

        let details_title = "Details";
        let (details_x, details_y) =
            find_text_position(&terminal, details_title).expect("details title should render");
        let details_cell = &terminal.backend().buffer()[(details_x, details_y)];
        assert_eq!(details_cell.fg, Color::LightMagenta);
    }

    #[test]
    fn quick_open_overlay_uses_muted_and_selection_overlay_styles() {
        let mut config = AppConfig::default();
        config.visual.overlays.muted_text_color = Some(Color::Cyan);
        config.visual.overlays.selection_background_color = Some(Color::Blue);
        config.visual.overlays.selection_foreground_color = Some(Color::Yellow);

        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        let document = crate::core::document::Document::new();
        quick_open.open(&document);
        quick_open.results = vec![
            QuickOpenResult::PinnedPage {
                display_name: "Alpha".to_string(),
                page_key: PageKey::from_name("Alpha"),
                origin_label: None,
            },
            QuickOpenResult::Block {
                page_name: "Beta".to_string(),
                page_key: PageKey::from_name("Beta"),
                block_id: BlockId::new(),
                text: "beta block".to_string(),
                tier: 4,
            },
        ];
        quick_open.selected = 1;

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 100, 30),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let section_label = "PINNED (1)";
        let (section_x, section_y) =
            find_text_position(&terminal, section_label).expect("section header should render");
        let section_cell = &terminal.backend().buffer()[(section_x, section_y)];
        assert_eq!(section_cell.fg, Color::Cyan);
        assert!(section_cell.modifier.contains(Modifier::BOLD));

        let (header_x, header_y) =
            find_text_position(&terminal, "Beta").expect("block page header should render");
        let header_cell = &terminal.backend().buffer()[(header_x, header_y)];
        assert_eq!(header_cell.fg, Color::Cyan);
        assert!(header_cell.modifier.contains(Modifier::ITALIC));

        let block_row = format!(
            "• {}",
            crate::ui::quick_open::block_list_preview("beta block", "")
        );
        let (row_x, row_y) =
            find_text_position(&terminal, &block_row).expect("selected block row should render");
        let row_cell = &terminal.backend().buffer()[(row_x, row_y)];
        assert_eq!(row_cell.fg, Color::Yellow);
        assert_eq!(row_cell.bg, Color::Blue);
    }

    #[test]
    fn quick_open_overlay_renders_page_tags_section_label() {
        let config = AppConfig::default();
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        let document = crate::core::document::Document::new();
        quick_open.open(&document);
        quick_open.results = vec![QuickOpenResult::PageTagValue {
            display_name: "Meeting".to_string(),
            canonical_value: "meeting".to_string(),
            tier: 0,
        }];

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 100, 30),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let section_label = "PAGE TAGS (1)";
        find_text_position(&terminal, section_label).expect("page tags section should render");
    }

    #[test]
    fn workspace_switcher_help_uses_overlay_muted_text_color() {
        let mut config = AppConfig::default();
        config.visual.overlays.muted_text_color = Some(Color::Yellow);

        let backend = TestBackend::new(120, 40);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        workspace_switcher.open(vec![PathBuf::from("/tmp/workspace")]);

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 120, 40),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let help_text = "Select a workspace from the recent list.";
        let (x, y) =
            find_text_position(&terminal, help_text).expect("help text should be rendered");
        let cell = &terminal.backend().buffer()[(x, y)];
        assert_eq!(cell.fg, Color::Yellow);
    }

    #[test]
    fn workspace_switcher_empty_recent_placeholder_uses_overlay_muted_text_color() {
        let mut config = AppConfig::default();
        config.visual.overlays.muted_text_color = Some(Color::Yellow);

        let backend = TestBackend::new(120, 40);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        workspace_switcher.open(Vec::new());

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 120, 40),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let placeholder = "No recent workspaces";
        let (x, y) =
            find_text_position(&terminal, placeholder).expect("placeholder should be rendered");
        let cell = &terminal.backend().buffer()[(x, y)];
        assert_eq!(cell.fg, Color::Yellow);
    }

    #[test]
    fn rename_dialog_uses_overlay_title_color_and_hides_inline_actions() {
        let mut config = AppConfig::default();
        config.visual.overlays.title_color = Some(Color::LightMagenta);

        let backend = TestBackend::new(100, 24);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let mut rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        let document = crate::core::document::Document::new();
        rename_page_dialog.open(PageKey::from_name("Alpha"), "Alpha".to_string(), &document);

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 100, 24),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let title = "Rename Page";
        let (x, y) = find_text_position(&terminal, title).expect("rename title should render");
        let cell = &terminal.backend().buffer()[(x, y)];
        assert_eq!(cell.fg, Color::LightMagenta);

        let rendered = buffer_text(&terminal);
        assert!(!rendered.contains("[Enter] Rename"));
        assert!(!rendered.contains("[Esc] Cancel"));
    }

    #[test]
    fn delete_dialog_confirmation_uses_help_style_and_hides_inline_actions() {
        let mut config = AppConfig::default();
        config.visual.overlays.muted_text_color = Some(Color::Yellow);

        let backend = TestBackend::new(100, 24);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        delete_page_dialog.open("Alpha".to_string(), false);

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 100, 24),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let message = "Delete page \"Alpha\"?";
        let (x, y) =
            find_text_position(&terminal, message).expect("delete confirmation should render");
        let cell = &terminal.backend().buffer()[(x, y)];
        assert_eq!(cell.fg, Color::Yellow);

        let rendered = buffer_text(&terminal);
        assert!(!rendered.contains("[Enter] Delete"));
        assert!(!rendered.contains("[Esc] Cancel"));
    }

    #[test]
    fn move_page_dialog_overlay_renders_linked_page_tree_title_and_rows() {
        let config = AppConfig::default();
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        move_page_dialog.open(
            "Root".to_string(),
            PathBuf::from("/tmp/workspace"),
            "pages",
            &[crate::core::move_to_workspace::RecursiveLinkedPageNode {
                page_key: PageKey::from_name("Alpha"),
                display_name: "Alpha".to_string(),
                children: vec![crate::core::move_to_workspace::RecursiveLinkedPageNode {
                    page_key: PageKey::from_name("Beta"),
                    display_name: "Beta".to_string(),
                    children: vec![],
                }],
            }],
        );

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 100, 30),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let rendered = buffer_text(&terminal);
        assert!(rendered.contains("Linked Pages"));
        assert!(rendered.contains("Checked linked pages will be moved too."));
        assert!(rendered.contains("[ ] Keep local placeholder page"));
        assert!(rendered.contains("[x] Alpha"));
        assert!(rendered.contains("[x] Beta"));
        assert!(!rendered.contains(": Yes"));
        assert!(!rendered.contains(": No"));
    }

    #[test]
    fn move_page_dialog_overlay_renders_linked_page_collision_hint() {
        let temp = tempfile::tempdir().unwrap();
        let current_workspace = temp.path().join("Privat");
        let target_workspace = temp.path().join("Sensibel");
        std::fs::create_dir_all(target_workspace.join("pages")).unwrap();
        std::fs::write(target_workspace.join("pages").join("Beta.md"), "- existing").unwrap();

        let config = AppConfig::default();
        let backend = TestBackend::new(120, 30);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        move_page_dialog.open(
            "Root".to_string(),
            current_workspace,
            "pages",
            &[crate::core::move_to_workspace::RecursiveLinkedPageNode {
                page_key: PageKey::from_name("Beta"),
                display_name: "Beta".to_string(),
                children: vec![],
            }],
        );
        move_page_dialog.set_input(
            target_workspace.to_string_lossy().into_owned(),
            "pages",
            "Root",
        );

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 120, 30),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let rendered = buffer_text(&terminal);
        assert!(rendered.contains("[ ] Beta"));
        assert!(rendered.contains("already exists in target; left in source"));
    }

    #[test]
    fn move_page_dialog_overlay_scrolls_tree_content() {
        let config = AppConfig::default();
        let area = Rect::new(0, 0, 80, 18);
        let backend = TestBackend::new(area.width, area.height);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        move_page_dialog.open(
            "Root".to_string(),
            PathBuf::from("/tmp/workspace"),
            "pages",
            &[
                crate::core::move_to_workspace::RecursiveLinkedPageNode {
                    page_key: PageKey::from_name("Alpha"),
                    display_name: "Alpha".to_string(),
                    children: vec![],
                },
                crate::core::move_to_workspace::RecursiveLinkedPageNode {
                    page_key: PageKey::from_name("Beta"),
                    display_name: "Beta".to_string(),
                    children: vec![],
                },
                crate::core::move_to_workspace::RecursiveLinkedPageNode {
                    page_key: PageKey::from_name("Gamma"),
                    display_name: "Gamma".to_string(),
                    children: vec![],
                },
                crate::core::move_to_workspace::RecursiveLinkedPageNode {
                    page_key: PageKey::from_name("Delta"),
                    display_name: "Delta".to_string(),
                    children: vec![],
                },
                crate::core::move_to_workspace::RecursiveLinkedPageNode {
                    page_key: PageKey::from_name("Epsilon"),
                    display_name: "Epsilon".to_string(),
                    children: vec![],
                },
                crate::core::move_to_workspace::RecursiveLinkedPageNode {
                    page_key: PageKey::from_name("Zeta"),
                    display_name: "Zeta".to_string(),
                    children: vec![],
                },
            ],
        );
        move_page_dialog.move_focus_down();
        move_page_dialog.move_focus_down();
        move_page_dialog.move_active_linked_page_selection(5);
        let tree_area = move_page_dialog_sections(
            Block::default()
                .borders(Borders::ALL)
                .inner(move_page_dialog_overlay_area(area, &move_page_dialog)),
            0,
        )[5];

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    area,
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let rendered = buffer_text(&terminal);
        assert!(rendered.contains("Zeta"));
        assert!(!rendered.contains("Alpha"));
        assert!(!rendered.contains("Switch Field"));

        assert!(tree_area.height > 0);
    }

    #[test]
    fn move_page_dialog_sections_add_checkbox_spacer_and_drop_empty_hint_row() {
        let inner_area = Rect::new(10, 5, 48, 14);

        let sections_without_hint = move_page_dialog_sections(inner_area, 0);
        assert_eq!(sections_without_hint[2].height, 1);
        assert_eq!(sections_without_hint[3].height, 1);
        assert_eq!(sections_without_hint[4].height, 3);
        assert_eq!(sections_without_hint[6].height, 0);
        assert_eq!(
            sections_without_hint[5].y + sections_without_hint[5].height,
            inner_area.y + inner_area.height
        );

        let sections_with_hint = move_page_dialog_sections(inner_area, 1);
        assert_eq!(sections_with_hint[6].height, 1);
        assert_eq!(
            sections_with_hint[5].y + sections_with_hint[5].height,
            sections_with_hint[6].y
        );
    }

    #[test]
    fn move_page_dialog_wrapped_hint_grows_downward_with_stable_top_edge() {
        let area = Rect::new(0, 0, 80, 40);
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        move_page_dialog.open(
            "Root".to_string(),
            PathBuf::from("/tmp/workspace"),
            "pages",
            &[],
        );
        move_page_dialog.hint =
            Some(MovePageToWorkspaceDialogHint::NewTargetNeedsCreationConfirmation);

        let base_area = move_page_dialog_base_overlay_area(area);
        let grown_area = move_page_dialog_overlay_area(area, &move_page_dialog);
        let hint_height = move_page_dialog_hint_height(area, &move_page_dialog);

        assert!(hint_height > 1);
        assert_eq!(grown_area.x, base_area.x);
        assert_eq!(grown_area.y, base_area.y);
        assert_eq!(grown_area.width, base_area.width);
        assert_eq!(grown_area.height, base_area.height + hint_height - 1);
        assert!(grown_area.y + grown_area.height <= area.y + area.height);

        let chunks = move_page_dialog_sections(
            Block::default().borders(Borders::ALL).inner(grown_area),
            hint_height,
        );
        assert_eq!(chunks[6].height, hint_height);
        assert!(chunks[5].height > 0);
    }

    #[test]
    fn move_page_dialog_names_the_page_whose_file_was_changed() {
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();

        move_page_dialog.mark_move_failed(Some("Plan".to_string()));
        let hint = move_page_dialog_hint_text(&move_page_dialog).unwrap();
        assert!(hint.contains("\"Plan\""), "{hint}");

        move_page_dialog.mark_move_failed(None);
        let hint = move_page_dialog_hint_text(&move_page_dialog).unwrap();
        assert!(!hint.contains("Plan"), "{hint}");

        move_page_dialog.mark_move_target_disconnected("/media/drive".to_string());
        let hint = move_page_dialog_hint_text(&move_page_dialog).unwrap();
        assert!(hint.contains("\"/media/drive\""), "{hint}");
    }

    #[test]
    fn move_page_dialog_one_line_hint_keeps_base_overlay_geometry() {
        let area = Rect::new(0, 0, 120, 40);
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        move_page_dialog.open(
            "Root".to_string(),
            PathBuf::from("/tmp/workspace"),
            "pages",
            &[],
        );
        move_page_dialog.hint = Some(MovePageToWorkspaceDialogHint::EmptyPath);

        assert_eq!(move_page_dialog_hint_height(area, &move_page_dialog), 1);
        assert_eq!(
            move_page_dialog_overlay_area(area, &move_page_dialog),
            move_page_dialog_base_overlay_area(area)
        );
    }

    #[test]
    fn move_page_dialog_hint_growth_is_capped_by_terminal_bottom() {
        let area = Rect::new(0, 0, 30, 12);
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        move_page_dialog.open(
            "Root".to_string(),
            PathBuf::from("/tmp/workspace"),
            "pages",
            &[],
        );
        move_page_dialog.hint =
            Some(MovePageToWorkspaceDialogHint::NewTargetNeedsCreationConfirmation);

        let base_area = move_page_dialog_base_overlay_area(area);
        let grown_area = move_page_dialog_overlay_area(area, &move_page_dialog);
        let desired_height = wrapped_line_count(
            &move_page_dialog_hint_text(&move_page_dialog).expect("hint text should exist"),
            base_area.width.saturating_sub(2) as usize,
        ) as u16;
        let hint_height = move_page_dialog_hint_height(area, &move_page_dialog);

        assert!(desired_height > hint_height);
        assert_eq!(grown_area.y, base_area.y);
        assert_eq!(grown_area.y + grown_area.height, area.y + area.height);

        let chunks = move_page_dialog_sections(
            Block::default().borders(Borders::ALL).inner(grown_area),
            hint_height,
        );
        assert!(chunks[5].height > 0);
    }

    #[test]
    fn move_page_dialog_renders_wrapped_bottom_hint_text() {
        let config = AppConfig::default();
        let area = Rect::new(0, 0, 80, 40);
        let backend = TestBackend::new(area.width, area.height);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        move_page_dialog.open(
            "Root".to_string(),
            PathBuf::from("/tmp/workspace"),
            "pages",
            &[],
        );
        move_page_dialog.hint =
            Some(MovePageToWorkspaceDialogHint::NewTargetNeedsCreationConfirmation);

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    area,
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let rendered = buffer_text(&terminal);
        assert!(rendered.contains("Target workspace does not exist."));
        assert!(rendered.contains("to confirm creating it."));
        let first_line_y = find_text_position(&terminal, "Target workspace does not exist.")
            .expect("first wrapped hint line should render")
            .1;
        let second_line_y = find_text_position(&terminal, "to confirm creating it.")
            .expect("second wrapped hint line should render")
            .1;
        assert!(second_line_y > first_line_y);
    }

    #[test]
    fn move_page_dialog_help_and_focus_use_shared_overlay_styles() {
        let mut config = AppConfig::default();
        config.visual.overlays.muted_text_color = Some(Color::Yellow);
        config.visual.overlays.selection_foreground_color = Some(Color::Black);
        config.visual.overlays.selection_background_color = Some(Color::Cyan);
        config.visual.overlays.title_color = Some(Color::Magenta);

        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        move_page_dialog.open(
            "Root".to_string(),
            PathBuf::from("/tmp/workspace"),
            "pages",
            &[],
        );
        move_page_dialog.move_focus_down();

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 100, 30),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let help_text = "Checked linked pages will be moved too.";
        let (help_x, help_y) =
            find_text_position(&terminal, help_text).expect("linked-pages help should render");
        let help_cell = &terminal.backend().buffer()[(help_x, help_y)];
        assert_eq!(help_cell.fg, Color::Yellow);

        let checkbox_text = "Keep local placeholder page";
        let (checkbox_x, checkbox_y) =
            find_text_position(&terminal, checkbox_text).expect("checkbox row should render");
        let checkbox_cell = &terminal.backend().buffer()[(checkbox_x, checkbox_y)];
        assert_eq!(checkbox_cell.fg, Color::Black);
        assert_eq!(checkbox_cell.bg, Color::Cyan);

        let title = "Linked Pages";
        let (title_x, title_y) =
            find_text_position(&terminal, title).expect("linked-pages title should render");
        let title_cell = &terminal.backend().buffer()[(title_x, title_y)];
        assert_eq!(title_cell.fg, Color::Magenta);
    }

    #[test]
    fn move_page_dialog_empty_linked_page_placeholder_uses_overlay_muted_text_color() {
        let mut config = AppConfig::default();
        config.visual.overlays.muted_text_color = Some(Color::Yellow);

        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        move_page_dialog.open(
            "Root".to_string(),
            PathBuf::from("/tmp/workspace"),
            "pages",
            &[],
        );

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 100, 30),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: None,
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let placeholder = "No linked pages discovered";
        let (x, y) =
            find_text_position(&terminal, placeholder).expect("placeholder should be rendered");
        let cell = &terminal.backend().buffer()[(x, y)];
        assert_eq!(cell.fg, Color::Yellow);
    }

    #[test]
    fn table_editor_overlay_renders_title_without_in_dialog_shortcut_footer() {
        let config = AppConfig::default();
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        let table_editor = sample_table_editor_state();

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 80, 24),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: Some(&table_editor),
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let rendered = buffer_text(&terminal);
        assert!(rendered.contains("Table Editor"));
        assert!(!rendered.contains("Enter=Edit"));
        assert!(!rendered.contains("Esc=Save"));
    }

    #[test]
    fn table_editor_overlay_uses_theme_selection_bg_for_active_body_cell() {
        let mut config = AppConfig::default();
        config.visual.selection_bg = Color::Rgb(12, 34, 56);

        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut table_editor = TableEditorState::open(
            TableEditorData {
                block_id: BlockId::new(),
                table_segment_byte_range: 0..0,
                original_block_text: String::new(),
                headers: vec!["Head".to_string()],
                alignments: vec![TableAlignment::Left],
                rows: vec![vec!["Body".to_string()]],
                available_width: 20,
            },
            crate::core::config::TableConfig::default(),
        );
        table_editor.cursor_row = 1;
        table_editor.cursor_col = 0;
        let overlay = table_editor_overlay_area(Rect::new(0, 0, 80, 24), &table_editor);

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 80, 24),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: Some(&table_editor),
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let active_cell = &terminal.backend().buffer()[(overlay.x + 2, overlay.y + 3)];
        assert_eq!(active_cell.symbol(), "B");
        assert_eq!(active_cell.bg, Color::Rgb(12, 34, 56));
    }

    #[test]
    fn table_editor_overlay_preserves_table_header_style_for_active_header_cell() {
        let mut config = AppConfig::default();
        config.visual.selection_bg = Color::Rgb(20, 30, 40);
        config.visual.table.header_foreground = Some(Color::Yellow);
        config.visual.table.header_background = Some(Color::Blue);
        config.visual.table.header_bold = true;
        config.visual.table.header_italic = true;

        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        let table_editor = TableEditorState::open(
            TableEditorData {
                block_id: BlockId::new(),
                table_segment_byte_range: 0..0,
                original_block_text: String::new(),
                headers: vec!["Head".to_string()],
                alignments: vec![TableAlignment::Left],
                rows: vec![vec!["Body".to_string()]],
                available_width: 20,
            },
            crate::core::config::TableConfig::default(),
        );
        let overlay = table_editor_overlay_area(Rect::new(0, 0, 80, 24), &table_editor);

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 80, 24),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: Some(&table_editor),
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let active_header = &terminal.backend().buffer()[(overlay.x + 2, overlay.y + 1)];
        assert_eq!(active_header.symbol(), "H");
        assert_eq!(active_header.fg, Color::Yellow);
        assert_eq!(active_header.bg, Color::Rgb(20, 30, 40));
        assert!(active_header.modifier.contains(Modifier::BOLD));
        assert!(active_header.modifier.contains(Modifier::ITALIC));
    }

    #[test]
    fn table_editor_overlay_clips_wide_cells_with_ellipsis() {
        let config = AppConfig::default();
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        let table_editor = sample_table_editor_state();

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 80, 24),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: Some(&table_editor),
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let rendered = buffer_text(&terminal);
        assert!(rendered.contains("…"));
        assert!(!rendered.contains("Alice Wonderland"));
    }

    #[test]
    fn table_editor_overlay_scrolls_body_to_keep_deep_active_row_visible() {
        let config = AppConfig::default();
        let backend = TestBackend::new(60, 7);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut table_editor = TableEditorState::open(
            TableEditorData {
                block_id: BlockId::new(),
                table_segment_byte_range: 0..0,
                original_block_text: String::new(),
                headers: vec!["Name".to_string(), "Role".to_string()],
                alignments: vec![TableAlignment::Left, TableAlignment::Left],
                rows: vec![
                    vec!["Person 1".to_string(), "Role 1".to_string()],
                    vec!["Person 2".to_string(), "Role 2".to_string()],
                    vec!["Person 3".to_string(), "Role 3".to_string()],
                    vec!["Person 4".to_string(), "Role 4".to_string()],
                    vec!["Person 5".to_string(), "Role 5".to_string()],
                ],
                available_width: 24,
            },
            crate::core::config::TableConfig::default(),
        );
        table_editor.cursor_row = 5;
        table_editor.cursor_col = 0;
        table_editor.editing = true;
        table_editor.edit_input =
            crate::ui::text_input::SingleLineTextInputState::with_value("Person 5".to_string());
        table_editor.edit_input.move_left();
        table_editor.edit_input.move_left();
        let expected_overlay = table_editor_overlay_area(Rect::new(0, 0, 60, 7), &table_editor);

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 60, 7),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: Some(&table_editor),
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let rendered = buffer_text(&terminal);
        assert!(rendered.contains("Table Editor"));
        assert!(rendered.contains("Person 5"));
        assert!(!rendered.contains("Person 1"));

        let cursor_cell =
            &terminal.backend().buffer()[(expected_overlay.x + 2 + 6, expected_overlay.y + 5)];
        assert_eq!(cursor_cell.bg, Color::White);
        assert_eq!(cursor_cell.fg, Color::Black);
    }

    #[test]
    fn table_editor_overlay_renders_steady_cursor_without_in_dialog_edit_footer() {
        let config = AppConfig::default();
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut table_editor = sample_table_editor_state();
        table_editor.cursor_row = 1;
        table_editor.cursor_col = 0;
        table_editor.editing = true;
        table_editor.edit_input =
            crate::ui::text_input::SingleLineTextInputState::with_value("Alice".to_string());
        table_editor.edit_input.move_left();
        table_editor.edit_input.move_left();
        let expected_overlay = table_editor_overlay_area(Rect::new(0, 0, 80, 24), &table_editor);

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 80, 24),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: Some(&table_editor),
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let rendered = buffer_text(&terminal);
        assert!(!rendered.contains("Enter=Confirm"));
        assert!(!rendered.contains("Esc=Cancel"));
        let cursor_cell =
            &terminal.backend().buffer()[(expected_overlay.x + 2 + 3, expected_overlay.y + 3)];
        assert_eq!(cursor_cell.bg, Color::White);
        assert_eq!(cursor_cell.fg, Color::Black);
    }

    #[test]
    fn table_editor_overlay_applies_column_alignment_in_navigation_mode() {
        let config = AppConfig::default();
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("terminal should initialize");
        let mut quick_open = QuickOpenState::default();
        let mut command_list = CommandListState::new();
        let workspace_switcher = WorkspaceSwitcherState::new();
        let rename_page_dialog = RenamePageDialogState::new();
        let delete_page_dialog = DeletePageDialogState::new();
        let move_page_dialog = MovePageToWorkspaceDialogState::new();
        let table_editor = TableEditorState::open(
            TableEditorData {
                block_id: BlockId::new(),
                table_segment_byte_range: 0..0,
                original_block_text: String::new(),
                headers: vec!["Left".to_string(), "Mid".to_string(), "Right".to_string()],
                alignments: vec![
                    TableAlignment::Left,
                    TableAlignment::Center,
                    TableAlignment::Right,
                ],
                rows: vec![vec!["A".to_string(), "B".to_string(), "C".to_string()]],
                available_width: 24,
            },
            crate::core::config::TableConfig::default(),
        );
        let overlay = table_editor_overlay_area(Rect::new(0, 0, 80, 24), &table_editor);

        terminal
            .draw(|frame| {
                render_runtime_overlays(
                    frame,
                    Rect::new(0, 0, 80, 24),
                    OverlayRenderContext {
                        config: &config,
                        quick_open: &mut quick_open,
                        command_list: &mut command_list,
                        table_editor: Some(&table_editor),
                        workspace_switcher: &workspace_switcher,
                        rename_page_dialog: &rename_page_dialog,
                        delete_page_dialog: &delete_page_dialog,
                        move_page_dialog: &move_page_dialog,
                    },
                );
            })
            .expect("draw should succeed");

        let row = buffer_line(&terminal, overlay.y + 3);
        let row = row
            .chars()
            .skip(overlay.x as usize + 1)
            .take(overlay.width.saturating_sub(2) as usize)
            .collect::<String>();

        assert!(
            row.contains(" A    │  B  │     C "),
            "unexpected row rendering: {row:?}"
        );
    }

    #[test]
    fn template_picker_overlay_renders_source_and_empty_filter_hint() {
        let config = AppConfig::default();
        let mut document = crate::core::document::Document::new();
        let source = PageKey::from_name("Template Source");
        document.insert_page(crate::core::document::Page::new(
            "Template Source".to_owned(),
        ));
        let block = document.create_block_with_text("template:: Greeting");
        document.add_root_block_to_page(&source, block);
        let mounted = PageKey::from_name("Mounted Template Source");
        let mut mounted_page =
            crate::core::document::Page::new("Mounted Template Source".to_owned());
        mounted_page.origin = crate::core::document::PageOrigin::Mounted {
            mount_alias: "notes".to_owned(),
            relative_path: PathBuf::from("templates.md"),
        };
        document.insert_page(mounted_page);
        let mounted_template = document.create_block_with_text("template:: Mounted");
        document.add_root_block_to_page(&mounted, mounted_template);
        let mut picker = crate::ui::template_picker::TemplatePickerState::new(&document);
        let mut terminal = Terminal::new(TestBackend::new(90, 30)).unwrap();
        terminal
            .draw(|frame| render_template_picker(frame, frame.area(), &config, &picker))
            .unwrap();
        let rendered =
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .fold(String::new(), |mut text, cell| {
                    text.push_str(cell.symbol());
                    text
                });
        assert!(rendered.contains("Greeting"));
        assert!(rendered.contains("Template Source"));
        assert!(rendered.contains("[notes]"));

        picker.set_filter("missing".to_owned());
        terminal
            .draw(|frame| render_template_picker(frame, frame.area(), &config, &picker))
            .unwrap();
        let rendered =
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .fold(String::new(), |mut text, cell| {
                    text.push_str(cell.symbol());
                    text
                });
        assert!(rendered.contains("No templates match this filter"));

        let choices = PageKey::from_name("Choices");
        document.insert_page(crate::core::document::Page::new("Choices".to_owned()));
        for index in 0..12 {
            let template =
                document.create_block_with_text(&format!("template:: Choice {index:02}"));
            document.add_root_block_to_page(&choices, template);
        }
        picker = crate::ui::template_picker::TemplatePickerState::new(&document);
        picker.select_page(1, 8);
        let selected_name = picker
            .selected_reference()
            .expect("Page Down selects a row")
            .name
            .clone();
        terminal
            .draw(|frame| render_template_picker(frame, frame.area(), &config, &picker))
            .unwrap();
        let rendered =
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .fold(String::new(), |mut text, cell| {
                    text.push_str(cell.symbol());
                    text
                });
        assert!(rendered.contains(&selected_name));
        terminal.backend_mut().resize(40, 12);
        terminal
            .draw(|frame| render_template_picker(frame, frame.area(), &config, &picker))
            .unwrap();
        let rendered =
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .fold(String::new(), |mut text, cell| {
                    text.push_str(cell.symbol());
                    text
                });
        assert!(rendered.contains(&selected_name));
    }

    #[test]
    fn task_due_dialog_paints_task_title_and_date() {
        let config = AppConfig::default();
        let dialog = crate::ui::task_due_dialog::TaskDueDialogState {
            source_page: PageKey::from_name("Due test"),
            source_block: BlockId::new(),
            original_text: "TODO source".to_string(),
            task_label: "TODO paint this task".to_string(),
            input: "2026-02-30".to_string(),
            cursor: 10,
            linked: true,
            has_due: true,
            remove_focused: true,
        };
        let area = Rect::new(0, 0, 48, 16);
        let backend = TestBackend::new(area.width, area.height);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| render_task_due_dialog(frame, area, &config, &dialog))
            .unwrap();
        let rendered =
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .fold(String::new(), |mut text, cell| {
                    text.push_str(cell.symbol());
                    text
                });
        assert!(rendered.contains("TODO paint this task"));
        assert!(rendered.contains("2026-02-30"), "rendered: {rendered:?}");
        assert!(rendered.contains("Enter a real date in YYYY-MM-DD format"));
        assert!(
            rendered.contains("Remove due date"),
            "rendered: {rendered:?}"
        );
        assert!(rendered.contains("Linked date style will be preserved"));
        assert!(rendered.contains("Enter: confirm"));
        assert!(rendered.contains("Tab: Remove"));
        assert!(rendered.contains("Esc: cancel"));
    }
}
