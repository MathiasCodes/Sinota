use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use ratatui::prelude::*;
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

use crate::app::main_loop_helpers::{
    StatusHintContext, build_status_bar_hints, detect_link_for_statusbar,
    format_link_target_overlay_message, hide_link_target_box_for_collision, info_box_rect,
    live_command_capabilities, registry_action_permitted, registry_command_available,
    wrap_info_box_lines,
};
use crate::app::runtime::render_cycle::overlay_primitives::{
    build_single_line_overlay_input_line, overlay_border_set, overlay_border_style,
    overlay_text_style,
};
use crate::app::runtime::save_alert::{ALERT_SEPARATOR, alert_frame_drawn, join_replacing_alert};
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::{Command, CommandExecutor};
use crate::core::config::AppConfig;
use crate::core::git::GitWorker;
use crate::core::index::LinkIndex;
use crate::core::view_mode::ViewMode;
use crate::ui::command_list::CommandListState;
use crate::ui::page_lifecycle_dialog::{
    DeletePageDialogState, MovePageToWorkspaceDialogFocus, MovePageToWorkspaceDialogState,
    RenamePageDialogState,
};
use crate::ui::quick_open::QuickOpenState;
use crate::ui::status_bar::{StatusBar, StatusBarData};
use crate::ui::tui::Keymap;
use crate::ui::which_key::WhichKeyOverlay;
use crate::ui::workspace_switcher::WorkspaceSwitcherState;

pub(crate) struct StatusBarRenderContext<'a> {
    pub(crate) config: &'a AppConfig,
    pub(crate) workspace_dir: &'a Path,
    pub(crate) link_index: &'a Rc<RefCell<LinkIndex>>,
    pub(crate) executor: &'a mut CommandExecutor,
    pub(crate) runtime_state: &'a mut AppRuntimeState,
    pub(crate) keymap: &'a Keymap,
    pub(crate) quick_open: &'a QuickOpenState,
    pub(crate) command_list: &'a CommandListState,
    pub(crate) workspace_switcher: &'a WorkspaceSwitcherState,
    pub(crate) rename_page_dialog: &'a RenamePageDialogState,
    pub(crate) delete_page_dialog: &'a DeletePageDialogState,
    pub(crate) move_page_dialog: &'a MovePageToWorkspaceDialogState,
    pub(crate) git_worker: Option<&'a GitWorker>,
}

pub(crate) fn render_status_and_info_overlays(
    frame: &mut Frame<'_>,
    footer_area: Rect,
    viewport_area: Rect,
    ctx: StatusBarRenderContext<'_>,
) {
    let StatusBarRenderContext {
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
    } = ctx;

    // Render separator line above status bar (1 line)
    let separator_area = Rect {
        x: footer_area.x,
        y: footer_area.y,
        width: footer_area.width,
        height: 1,
    };
    let separator_text = "─".repeat(footer_area.width as usize);
    let separator = Paragraph::new(separator_text).style(Style::default().fg(Color::DarkGray));
    frame.render_widget(separator, separator_area);

    // Render status bar (2 lines below separator)
    let status_bar_area = Rect {
        x: footer_area.x,
        y: footer_area.y + 1,
        width: footer_area.width,
        height: 2,
    };

    // Reset the relative-time refresh deadline on every render; the SinglePage
    // branch below re-arms it if the page has a `last_modified` timestamp.
    // This prevents a stale deadline from forcing renders when the status bar
    // is currently showing something else (dialog, workspace not ready, etc.).
    runtime_state.statusbar_time_refresh_deadline = None;
    join_replacing_alert(executor, runtime_state);
    runtime_state.info_overlays.link_target = detect_link_for_statusbar(executor);
    let capabilities = live_command_capabilities(
        executor,
        &runtime_state.info_overlays.link_target,
        runtime_state.table_editor.is_some(),
        &runtime_state.page_search,
    );

    let status_bar_data = if workspace_switcher.is_confirmation_open() {
        runtime_state.info_overlays.link_target = None;
        runtime_state.info_overlays.alert = executor.status_alert().cloned();
        StatusBarData {
            hints: vec![
                crate::ui::status_bar::StatusBarHint {
                    label: rust_i18n::t!("dialogs.workspace_switcher.confirm_accept_hint")
                        .to_string(),
                    key: "Enter".to_string(),
                },
                crate::ui::status_bar::StatusBarHint {
                    label: rust_i18n::t!("dialogs.workspace_switcher.confirm_cancel_hint")
                        .to_string(),
                    key: "Esc".to_string(),
                },
            ],
            ..StatusBarData::empty()
        }
    } else if workspace_switcher.is_open() {
        runtime_state.info_overlays.link_target = None;
        runtime_state.info_overlays.alert = executor.status_alert().cloned();
        StatusBarData {
            hints: workspace_switcher_status_hints(workspace_switcher),
            ..StatusBarData::empty()
        }
    } else if rename_page_dialog.is_open() {
        runtime_state.info_overlays.link_target = None;
        runtime_state.info_overlays.alert = executor.status_alert().cloned();
        StatusBarData {
            hints: rename_page_dialog_status_hints(),
            ..StatusBarData::empty()
        }
    } else if delete_page_dialog.is_open() {
        runtime_state.info_overlays.link_target = None;
        runtime_state.info_overlays.alert = executor.status_alert().cloned();
        StatusBarData {
            hints: delete_page_dialog_status_hints(),
            ..StatusBarData::empty()
        }
    } else if move_page_dialog.is_open() {
        runtime_state.info_overlays.link_target = None;
        runtime_state.info_overlays.alert = executor.status_alert().cloned();
        StatusBarData {
            hints: move_page_dialog_status_hints(move_page_dialog),
            ..StatusBarData::empty()
        }
    } else if !runtime_state.workspace_ready {
        runtime_state.info_overlays.link_target = None;
        runtime_state.info_overlays.alert = executor.status_alert().cloned();
        StatusBarData::empty()
    } else {
        let (page_name, char_count, backlink_count, last_modified) = match &executor.view_mode {
            ViewMode::SinglePage(page_key) => {
                // Get page display name
                let page_name = executor
                    .document
                    .get_page(page_key)
                    .map(|p| p.display_name.clone())
                    .unwrap_or_else(|| "Unknown".to_string());

                // Compute statistics if dirty or not yet computed
                if executor.page_stats_dirty
                    && let Some(stats) = crate::core::page_stats::PageStats::compute(
                        &executor.document,
                        &link_index.borrow(),
                        page_key,
                        workspace_dir,
                        &config.persistence,
                    )
                {
                    executor.page_stats = stats;
                    executor.page_stats_dirty = false;
                }

                // Format statistics for display
                let char_count = Some(crate::core::page_stats::PageStats::format_char_count(
                    executor.page_stats.char_count,
                ));
                let backlink_count =
                    Some(crate::core::page_stats::PageStats::format_backlink_count(
                        executor.page_stats.backlink_count,
                    ));
                let last_modified = executor
                    .page_stats
                    .last_modified
                    .map(crate::core::page_stats::PageStats::format_relative_time);

                // Arm the idle-loop deadline so the "Xm ago" label ticks
                // forward even when nothing else triggers a re-render.
                runtime_state.statusbar_time_refresh_deadline = executor
                    .page_stats
                    .last_modified
                    .and_then(crate::core::page_stats::PageStats::next_relative_time_change)
                    .map(|d| Instant::now() + d);

                (page_name, char_count, backlink_count, last_modified)
            }
            ViewMode::JournalStream { .. } => {
                // Journal Stream mode: show "Journal" with no statistics
                ("Journal".to_string(), None, None, None)
            }
            ViewMode::TasksOverview { page_title } => {
                let rows = executor.collect_tasks_overview_projection();
                let (todo_count, doing_count) =
                    rows.iter()
                        .fold((0, 0), |(todo, doing), row| match row.status() {
                            Some(crate::core::format::TaskStatus::Todo) => (todo + 1, doing),
                            Some(crate::core::format::TaskStatus::Doing) => (todo, doing + 1),
                            _ => (todo, doing),
                        });
                (
                    page_title.clone(),
                    Some(format!("{todo_count} TODO")),
                    Some(format!("{doing_count} DOING")),
                    None,
                )
            }
            ViewMode::NamespaceTarget { namespace_key } => {
                (namespace_key.as_str().to_string(), None, None, None)
            }
            ViewMode::TagTarget { tag_key } => (format!("tag:{tag_key}"), None, None, None),
            ViewMode::PropertyKeyTarget { property_key } => {
                (format!("property:{property_key}"), None, None, None)
            }
            ViewMode::PropertyValueTarget {
                property_key,
                property_value,
            } => (
                format!("property:{property_key}/{property_value}"),
                None,
                None,
                None,
            ),
            // BEV-6: "Page Name — Excerpt" with subtree char count (spec §6).
            ViewMode::BlockExcerpt {
                source_page,
                root_block_id,
            } => {
                let page_name = executor
                    .document
                    .get_page(source_page)
                    .map(|p| p.display_name.clone())
                    .unwrap_or_else(|| source_page.as_str().to_string());

                // Count bytes across the root block and all its descendants.
                let mut byte_count = 0usize;
                let mut stack = vec![*root_block_id];
                while let Some(block_id) = stack.pop() {
                    if let Some(block) = executor.document.get_block(&block_id) {
                        byte_count += block.text_len_bytes();
                        for &child_id in &block.children {
                            stack.push(child_id);
                        }
                    }
                }
                (
                    format!("{page_name} \u{2014} Excerpt"),
                    Some(byte_count.to_string()),
                    None,
                    None,
                )
            }
        };

        // Build overlay model state.
        runtime_state.info_overlays.alert = executor.status_alert().cloned();

        // Get pending key info from keymap
        let pending_key = keymap.get_pending_info(&executor.view_mode);
        let hint_context = StatusHintContext::from_executor(
            executor,
            runtime_state.info_overlays.link_target.clone(),
            runtime_state.info_overlays.alert.is_some(),
            runtime_state.table_editor.is_some(),
            runtime_state
                .table_editor
                .as_ref()
                .map(|table_editor| table_editor.editing)
                .unwrap_or(false),
        );
        let hints = build_status_bar_hints(keymap, &hint_context, &capabilities);

        // Check if Git worker is running and override status if needed
        let git_status = if let Some(worker) = git_worker {
            if worker.is_running() {
                Some(crate::ui::status_bar::GitStatusDisplay {
                    text: "Git: Running...".to_string(),
                    color: config.git.colors.running,
                })
            } else {
                runtime_state.last_git_status.clone()
            }
        } else {
            runtime_state.last_git_status.clone()
        };

        let split_view_active = executor.pane_state.reference().is_some();
        let page_name = if split_view_active {
            format!("Split · {page_name}")
        } else {
            page_name
        };
        let mut hints = quick_open_status_hints(quick_open).unwrap_or(hints);
        if split_view_active
            && let Some(hint) = focus_other_pane_hint(keymap, &hint_context, &capabilities)
        {
            hints.insert(0, hint);
        }

        StatusBarData {
            page_name,
            git_status,
            char_count,
            backlink_count,
            last_modified,
            editor_mode: executor.editor_mode().clone(),
            app_version: crate::ui::status_bar::VERSION.to_string(),
            pending_key,
            hints,
        }
    };

    let status_bar = StatusBar::new(&status_bar_data);
    frame.render_widget(status_bar, status_bar_area);

    let page_search_open = runtime_state.page_search.is_open();
    let which_key_suppressed = page_search_open
        || quick_open.is_open()
        || command_list.is_open()
        || runtime_state.table_editor.is_some()
        || workspace_switcher.is_open()
        || rename_page_dialog.is_open()
        || delete_page_dialog.is_open()
        || move_page_dialog.is_open();

    let mut drawn_alert = None;
    let mut complete_alerts = 0;
    if viewport_area.width >= 3 && viewport_area.height >= 3 {
        let alerts_pos = config.visual.info_boxes.alerts.position;
        let link_pos = config.visual.info_boxes.link_target.position;
        let hide_link_target = hide_link_target_box_for_collision(
            runtime_state.info_overlays.alert.is_some()
                && !(page_search_open
                    && alerts_pos == crate::core::config::InfoBoxPosition::TopRight),
            runtime_state.info_overlays.link_target.is_some(),
            alerts_pos,
            link_pos,
        );

        if let Some(alert) = &runtime_state.info_overlays.alert {
            if page_search_open && alerts_pos == crate::core::config::InfoBoxPosition::TopRight {
                // Search field takes priority over top-right alert overlays.
            } else {
                let max_content_width = (((viewport_area.width as usize) * 80) / 100)
                    .saturating_sub(2)
                    .max(1);
                // Alerts sharing the box take up to four lines each.
                let alerts: Vec<Vec<String>> = alert
                    .message
                    .split(ALERT_SEPARATOR)
                    .map(|part| wrap_info_box_lines(part, max_content_width, 4))
                    .collect();
                let lines = alerts.concat();
                let rect = info_box_rect(viewport_area, alerts_pos, &lines);
                let mut height = 2;
                complete_alerts = alerts
                    .iter()
                    .take_while(|alert| {
                        height += alert.len();
                        height <= usize::from(rect.height)
                    })
                    .count();
                let text_lines: Vec<Line> = lines.into_iter().map(Line::from).collect();
                let (title, color) = match alert.level {
                    crate::core::commands::StatusAlertLevel::Warning => (
                        rust_i18n::t!("overlays.alert.warning_title").to_string(),
                        Color::Yellow,
                    ),
                    crate::core::commands::StatusAlertLevel::Error => (
                        rust_i18n::t!("overlays.alert.error_title").to_string(),
                        Color::Red,
                    ),
                };
                let box_widget = Paragraph::new(text_lines)
                    .block(Block::default().borders(Borders::ALL).title(title));
                frame.render_widget(Clear, rect);
                frame.render_widget(box_widget.style(Style::default().fg(color)), rect);
                drawn_alert = Some(alert.message.clone());
            }
        }

        if !(hide_link_target
            || page_search_open && link_pos == crate::core::config::InfoBoxPosition::TopRight)
            && let Some(link_target) = &runtime_state.info_overlays.link_target
        {
            let message = format_link_target_overlay_message(link_target);
            let max_content_width = (((viewport_area.width as usize) * 80) / 100)
                .saturating_sub(2)
                .max(1);
            let lines = wrap_info_box_lines(&message, max_content_width, 4);
            let rect = info_box_rect(viewport_area, link_pos, &lines);
            let text_lines: Vec<Line> = lines.into_iter().map(Line::from).collect();
            let link_color = config.visual.info_boxes.link_target.color;
            let box_widget = Paragraph::new(text_lines)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title(rust_i18n::t!("overlays.link_target.title").to_string()),
                )
                .style(Style::default().fg(link_color));
            frame.render_widget(Clear, rect);
            frame.render_widget(box_widget, rect);
        }

        if page_search_open {
            let page_search = &runtime_state.page_search;
            let label = rust_i18n::t!("commands.short.open_page_search").to_string();
            let counter = build_page_search_counter(
                page_search.query(),
                page_search.active_match_display_index(),
                page_search.match_count(),
            );
            let query = page_search.query().to_string();
            let content_width = query.chars().count().max(1);
            let min_width = ((viewport_area.width as usize) * 40).div_ceil(100);
            let title_width = label.chars().count()
                + counter
                    .as_ref()
                    .map(|value| value.chars().count())
                    .unwrap_or(0)
                + 4;
            let width = content_width
                .max(title_width)
                .max(min_width)
                .min(((viewport_area.width as usize) * 80) / 100)
                .min(viewport_area.width.saturating_sub(1) as usize)
                .max(3);
            let width = width as u16;
            let rect = Rect {
                x: viewport_area.x + viewport_area.width.saturating_sub(width),
                y: viewport_area.y,
                width,
                height: 3,
            };
            let mut block = Block::default()
                .borders(Borders::ALL)
                .border_set(overlay_border_set(config))
                .border_style(overlay_border_style(config))
                .title(Line::from(label).left_aligned());
            if let Some(counter) = counter {
                block = block.title(Line::from(counter).right_aligned());
            }
            frame.render_widget(Clear, rect);
            let widget = Paragraph::new(build_single_line_overlay_input_line(
                runtime_state.page_search.input_state(),
                rect.width.saturating_sub(2) as usize,
                config,
            ))
            .block(block)
            .style(overlay_text_style(config));
            frame.render_widget(widget, rect);
        }

        // Which-Key is deliberately last: it remains passive, overlays alert and
        // link-target boxes, and never changes viewport geometry or input ownership.
        if !which_key_suppressed
            && keymap.has_pending()
            && let Some(snapshot) = keymap.effective_pending_snapshot(&|command_id| {
                registry_command_available(command_id, &capabilities)
            })
        {
            frame.render_widget(WhichKeyOverlay::new(&snapshot, config), viewport_area);
        }
    }

    alert_frame_drawn(runtime_state, drawn_alert.as_deref(), complete_alerts);

    // Non-command transient flashes still use status-bar line 1.
    if runtime_state.info_overlays.alert.is_none()
        && let Some(msg) = &runtime_state.flash_message
    {
        let flash_area = Rect {
            x: status_bar_area.x,
            y: status_bar_area.y,
            width: status_bar_area.width,
            height: 1,
        };
        frame.render_widget(Clear, flash_area);
        frame.render_widget(
            Paragraph::new(msg.as_str()).style(Style::default().fg(Color::Yellow)),
            flash_area,
        );
    }
}

fn focus_other_pane_hint(
    keymap: &Keymap,
    context: &StatusHintContext,
    capabilities: &crate::app::main_loop_helpers::CommandListCapabilities,
) -> Option<crate::ui::status_bar::StatusBarHint> {
    keymap
        .available_bindings_with_full_context(
            &context.keymap_context_with_capabilities(capabilities),
        )
        .into_iter()
        .find(|binding| {
            binding.action == crate::ui::tui::KeyAction::Command(Command::FocusOtherPane)
                && registry_action_permitted(&binding.action, capabilities)
        })
        .map(|binding| crate::ui::status_bar::StatusBarHint {
            label: binding.label,
            key: binding.keys,
        })
}

fn move_page_dialog_status_hints(
    move_page_dialog: &MovePageToWorkspaceDialogState,
) -> Vec<crate::ui::status_bar::StatusBarHint> {
    let mut hints = vec![
        crate::ui::status_bar::StatusBarHint {
            label: rust_i18n::t!("dialogs.move_page_to_workspace.hint_navigate").to_string(),
            key: "↑/↓".to_string(),
        },
        crate::ui::status_bar::StatusBarHint {
            label: rust_i18n::t!("dialogs.move_page_to_workspace.hint_confirm").to_string(),
            key: "Enter".to_string(),
        },
        crate::ui::status_bar::StatusBarHint {
            label: rust_i18n::t!("dialogs.move_page_to_workspace.hint_close").to_string(),
            key: "Esc".to_string(),
        },
    ];

    match move_page_dialog.focus {
        MovePageToWorkspaceDialogFocus::PathInput => {
            hints.insert(
                1,
                crate::ui::status_bar::StatusBarHint {
                    label: rust_i18n::t!("dialogs.move_page_to_workspace.hint_complete_path")
                        .to_string(),
                    key: "Tab".to_string(),
                },
            );
        }
        MovePageToWorkspaceDialogFocus::KeepPlaceholderToggle
        | MovePageToWorkspaceDialogFocus::LinkedPageTree => {
            hints.insert(
                1,
                crate::ui::status_bar::StatusBarHint {
                    label: rust_i18n::t!("dialogs.move_page_to_workspace.hint_toggle").to_string(),
                    key: "Space".to_string(),
                },
            );
        }
    }

    hints
}

fn rename_page_dialog_status_hints() -> Vec<crate::ui::status_bar::StatusBarHint> {
    vec![
        crate::ui::status_bar::StatusBarHint {
            label: rust_i18n::t!("dialogs.rename_page.hint_confirm").to_string(),
            key: "Enter".to_string(),
        },
        crate::ui::status_bar::StatusBarHint {
            label: rust_i18n::t!("dialogs.rename_page.hint_close").to_string(),
            key: "Esc".to_string(),
        },
    ]
}

fn delete_page_dialog_status_hints() -> Vec<crate::ui::status_bar::StatusBarHint> {
    vec![
        crate::ui::status_bar::StatusBarHint {
            label: rust_i18n::t!("dialogs.delete_page.hint_confirm").to_string(),
            key: "Enter".to_string(),
        },
        crate::ui::status_bar::StatusBarHint {
            label: rust_i18n::t!("dialogs.delete_page.hint_close").to_string(),
            key: "Esc".to_string(),
        },
    ]
}

fn workspace_switcher_status_hints(
    workspace_switcher: &WorkspaceSwitcherState,
) -> Vec<crate::ui::status_bar::StatusBarHint> {
    let mut hints = vec![
        crate::ui::status_bar::StatusBarHint {
            label: rust_i18n::t!("dialogs.workspace_switcher.hint_navigate").to_string(),
            key: "↑/↓".to_string(),
        },
        crate::ui::status_bar::StatusBarHint {
            label: rust_i18n::t!("dialogs.workspace_switcher.hint_confirm").to_string(),
            key: "Enter".to_string(),
        },
        crate::ui::status_bar::StatusBarHint {
            label: rust_i18n::t!("dialogs.workspace_switcher.hint_close").to_string(),
            key: "Esc".to_string(),
        },
    ];

    match workspace_switcher.focus {
        crate::ui::workspace_switcher::WorkspaceSwitcherFocus::RecentList => {
            if !workspace_switcher.recent.is_empty() {
                hints.insert(
                    1,
                    crate::ui::status_bar::StatusBarHint {
                        label: rust_i18n::t!("dialogs.workspace_switcher.hint_remove_recent")
                            .to_string(),
                        key: "Del".to_string(),
                    },
                );
            }
        }
        crate::ui::workspace_switcher::WorkspaceSwitcherFocus::PathInput => {
            hints.insert(
                1,
                crate::ui::status_bar::StatusBarHint {
                    label: rust_i18n::t!("dialogs.workspace_switcher.hint_complete_path")
                        .to_string(),
                    key: "Tab".to_string(),
                },
            );
        }
    }

    hints
}

fn quick_open_status_hints(
    quick_open: &QuickOpenState,
) -> Option<Vec<crate::ui::status_bar::StatusBarHint>> {
    if !quick_open.is_open() {
        return None;
    }

    let mut hints = Vec::new();
    if quick_open.can_move_selected_pinned_page(-1) {
        hints.push(crate::ui::status_bar::StatusBarHint {
            label: rust_i18n::t!("dialogs.quick_open.hint_move_up").to_string(),
            key: "A+↑".to_string(),
        });
    }
    if quick_open.can_move_selected_pinned_page(1) {
        hints.push(crate::ui::status_bar::StatusBarHint {
            label: rust_i18n::t!("dialogs.quick_open.hint_move_down").to_string(),
            key: "A+↓".to_string(),
        });
    }
    if let Some(page_key) = quick_open.selected_page_for_pinning() {
        if quick_open.selected_page_is_pinned() {
            hints.push(crate::ui::status_bar::StatusBarHint {
                label: rust_i18n::t!("commands.short.quick_open_unpin_page").to_string(),
                key: "A+u".to_string(),
            });
        } else if !page_key.is_journal() {
            hints.push(crate::ui::status_bar::StatusBarHint {
                label: rust_i18n::t!("commands.short.quick_open_pin_page").to_string(),
                key: "A+p".to_string(),
            });
        }
    }
    hints.push(crate::ui::status_bar::StatusBarHint {
        label: rust_i18n::t!("dialogs.quick_open.hint_open").to_string(),
        key: "Enter".to_string(),
    });
    hints.push(crate::ui::status_bar::StatusBarHint {
        label: rust_i18n::t!("dialogs.quick_open.hint_close").to_string(),
        key: "Esc".to_string(),
    });
    Some(hints)
}

fn build_page_search_counter(
    query: &str,
    active_index: Option<usize>,
    total_matches: usize,
) -> Option<String> {
    if query.is_empty() {
        return None;
    }

    Some(format!("{}/{}", active_index.unwrap_or(0), total_matches))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn pck18c_focus_other_pane_hint_uses_the_shared_predicate() {
        let context = StatusHintContext {
            mode: crate::core::commands::EditorMode::Select {
                selected_block: None,
                multi_block_selection: None,
                table_row_selection: None,
            },
            has_selection: false,
            view_mode: ViewMode::SinglePage(crate::core::document::PageKey::from_name("Page")),
            link_info: None,
            has_alert: false,
            active_block: None,
            in_table_editor: false,
            table_editor_editing: false,
        };

        let capabilities = crate::app::main_loop_helpers::CommandListCapabilities::default()
            .with_requirement("split_pane_open");
        let default_hint = focus_other_pane_hint(&Keymap::arrow_first(), &context, &capabilities)
            .expect("default focus command should have a hint");
        assert_eq!(default_hint.label, "Focus Other Pane");
        assert_eq!(default_hint.key, "Ctrl+k Tab");

        let unbound_config: crate::ui::keymap_config::KeymapConfig = toml::from_str(
            r#"
[keymap]
disable_defaults = true
"#,
        )
        .expect("keymap config should parse");
        assert!(
            focus_other_pane_hint(
                &Keymap::from_config(&unbound_config),
                &context,
                &capabilities
            )
            .is_none()
        );

        let config: crate::ui::keymap_config::KeymapConfig = toml::from_str(
            r#"
[keymap]
disable_defaults = true

[commands.focus_other_pane]
keys = ["Ctrl+2"]
"#,
        )
        .expect("keymap config should parse");
        let hint = focus_other_pane_hint(&Keymap::from_config(&config), &context, &capabilities)
            .expect("configured focus command should have a hint");
        assert_eq!(hint.label, "Focus Other Pane");
        assert_eq!(hint.key, "Ctrl+2");
    }

    #[test]
    fn move_page_dialog_status_hints_use_path_completion_in_path_input() {
        let mut dialog = MovePageToWorkspaceDialogState::new();
        dialog.open(
            "Root".to_string(),
            PathBuf::from("/tmp/workspace"),
            "pages",
            &[],
        );

        let hints = move_page_dialog_status_hints(&dialog);
        assert!(
            hints
                .iter()
                .any(|hint| hint.key == "Tab" && hint.label == "Complete Path"),
            "path input should advertise path completion"
        );
        assert!(
            !hints.iter().any(|hint| hint.key == "Space"),
            "path input should not advertise toggle"
        );
    }

    #[test]
    fn move_page_dialog_status_hints_use_toggle_in_tree_focus() {
        let mut dialog = MovePageToWorkspaceDialogState::new();
        dialog.open(
            "Root".to_string(),
            PathBuf::from("/tmp/workspace"),
            "pages",
            &[crate::core::move_to_workspace::RecursiveLinkedPageNode {
                page_key: crate::core::document::PageKey::from_name("Alpha"),
                display_name: "Alpha".to_string(),
                children: vec![],
            }],
        );
        dialog.move_focus_down();
        dialog.move_focus_down();

        let hints = move_page_dialog_status_hints(&dialog);
        assert!(
            hints
                .iter()
                .any(|hint| hint.key == "Space" && hint.label == "Toggle"),
            "tree focus should advertise toggling"
        );
        assert!(
            !hints.iter().any(|hint| hint.key == "Tab"),
            "tree focus should not advertise path completion"
        );
    }

    #[test]
    fn workspace_switcher_status_hints_use_path_completion_in_path_input() {
        let mut switcher = WorkspaceSwitcherState::new();
        switcher.open(Vec::new());

        let hints = workspace_switcher_status_hints(&switcher);
        assert!(
            hints
                .iter()
                .any(|hint| hint.key == "Tab" && hint.label == "Complete Path"),
            "path input should advertise path completion"
        );
        assert!(
            !hints.iter().any(|hint| hint.key == "Del"),
            "path input should not advertise recent-item removal"
        );
    }

    #[test]
    fn workspace_switcher_status_hints_use_remove_in_recent_list_focus() {
        let mut switcher = WorkspaceSwitcherState::new();
        switcher.open(vec![PathBuf::from("/tmp/workspace")]);

        let hints = workspace_switcher_status_hints(&switcher);
        assert!(
            hints
                .iter()
                .any(|hint| hint.key == "Del" && hint.label == "Remove Recent"),
            "recent list focus should advertise removal"
        );
        assert!(
            !hints.iter().any(|hint| hint.key == "Tab"),
            "recent list focus should not advertise path completion"
        );
    }

    #[test]
    fn rename_page_dialog_status_hints_use_confirm_and_cancel_only() {
        let hints = rename_page_dialog_status_hints();
        assert_eq!(hints.len(), 2);
        assert_eq!(hints[0].key, "Enter");
        assert_eq!(hints[0].label, "Rename");
        assert_eq!(hints[1].key, "Esc");
        assert_eq!(hints[1].label, "Cancel");
    }

    #[test]
    fn delete_page_dialog_status_hints_use_confirm_and_cancel_only() {
        let hints = delete_page_dialog_status_hints();
        assert_eq!(hints.len(), 2);
        assert_eq!(hints[0].key, "Enter");
        assert_eq!(hints[0].label, "Delete");
        assert_eq!(hints[1].key, "Esc");
        assert_eq!(hints[1].label, "Cancel");
    }
}
