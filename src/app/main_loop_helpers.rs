use ratatui::layout::Rect;

use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::document::BlockId;
use crate::core::format::{TaskStatus, detect_task_status, find_links_in_block};
use crate::core::view_mode::{StreamCursorContext, ViewMode};
use crate::ui::command_list::CommandListEntry;
use crate::ui::keymap_config::{
    AppAction, CommandListVisibility, CommandRegistryEntry, RegistryDimension, command_registry,
    command_registry_entry, command_registry_entry_for_app_action,
    command_registry_entry_for_command, key_action_spec_from_registry_entry,
};
use crate::ui::status_bar::StatusBarHint;
use crate::ui::tui::{
    KeyAction, Keymap, KeymapDialog, KeymapInputOwner, action_label, key_action_from_registry_spec,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StreamRowAnchorKey {
    DateHeader {
        date: chrono::NaiveDate,
        row_type: crate::ui::renderer::DateHeaderRow,
    },
    Content {
        block_id: BlockId,
        line_index: usize,
        row_kind: crate::ui::renderer::VisualRowKind,
        ordinal: usize,
        context: StreamCursorContext,
    },
    BacklinksHeader {
        host_date: Option<chrono::NaiveDate>,
        text: String,
        is_section_header: bool,
        section_offset: usize,
    },
    BacklinksSpacing {
        host_date: Option<chrono::NaiveDate>,
        section_offset: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PendingStreamScrollAnchor {
    pub(crate) key: StreamRowAnchorKey,
    pub(crate) row_on_screen: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScrollFollowTarget {
    pub(crate) scope: ScrollFollowScope,
    pub(crate) block_id: BlockId,
    pub(crate) byte_offset: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScrollFollowScope {
    SinglePage,
    JournalStream,
    TasksOverview,
    NamespaceTarget,
    TagTarget,
    PropertyKeyTarget,
    PropertyValueTarget,
    BlockExcerpt,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct InfoOverlayState {
    pub(crate) alert: Option<crate::core::commands::StatusAlert>,
    pub(crate) link_target: Option<crate::ui::status_bar::LinkInfo>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ActiveBlockContext {
    pub(crate) task_status: Option<TaskStatus>,
    pub(crate) is_fenced_code_block: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct StatusHintContext {
    pub(crate) mode: EditorMode,
    pub(crate) has_selection: bool,
    pub(crate) view_mode: ViewMode,
    pub(crate) link_info: Option<crate::ui::status_bar::LinkInfo>,
    pub(crate) has_alert: bool,
    pub(crate) active_block: Option<ActiveBlockContext>,
    pub(crate) in_table_editor: bool,
    pub(crate) table_editor_editing: bool,
}

impl StatusHintContext {
    pub(crate) fn from_executor(
        executor: &CommandExecutor,
        link_info: Option<crate::ui::status_bar::LinkInfo>,
        has_alert: bool,
        in_table_editor: bool,
        table_editor_editing: bool,
    ) -> Self {
        let active_block = executor.active_block_id().and_then(|block_id| {
            executor.document.get_block(&block_id).map(|block| {
                let task_status =
                    detect_task_status(&block.text.to_string()).map(|info| info.status);
                let is_fenced_code_block =
                    !crate::core::code_block::code_occurrences(&block.text.to_string()).is_empty();
                ActiveBlockContext {
                    task_status,
                    is_fenced_code_block,
                }
            })
        });

        Self {
            mode: executor.editor_mode().clone(),
            has_selection: executor.selected_block().is_some(),
            view_mode: executor.view_mode.clone(),
            link_info,
            has_alert,
            active_block,
            in_table_editor,
            table_editor_editing,
        }
    }

    pub(crate) fn keymap_context_with_capabilities(
        &self,
        capabilities: &CommandListCapabilities,
    ) -> crate::ui::tui::KeymapContext<'_> {
        let mut context = crate::ui::tui::KeymapContext::ordinary(&self.mode, &self.view_mode);
        context.has_link = self.link_info.is_some();
        context.in_table_editor = self.in_table_editor;
        context.table_editor_editing = self.table_editor_editing;
        context.active_block_is_fenced = capabilities.supports("fenced_code_block");
        context.input_owner = capabilities.input_owner;
        context
    }
}

pub(crate) fn current_scroll_follow_target(
    executor: &CommandExecutor,
) -> Option<ScrollFollowTarget> {
    let scope = match executor.view_mode {
        ViewMode::SinglePage(_) => ScrollFollowScope::SinglePage,
        ViewMode::JournalStream { .. } => ScrollFollowScope::JournalStream,
        ViewMode::TasksOverview { .. } => ScrollFollowScope::TasksOverview,
        ViewMode::NamespaceTarget { .. } => ScrollFollowScope::NamespaceTarget,
        ViewMode::TagTarget { .. } => ScrollFollowScope::TagTarget,
        ViewMode::PropertyKeyTarget { .. } => ScrollFollowScope::PropertyKeyTarget,
        ViewMode::PropertyValueTarget { .. } => ScrollFollowScope::PropertyValueTarget,
        ViewMode::BlockExcerpt { .. } => ScrollFollowScope::BlockExcerpt,
    };
    match executor.editor_mode() {
        EditorMode::Edit { cursor, .. } => Some(ScrollFollowTarget {
            scope,
            block_id: cursor.block_id,
            byte_offset: Some(cursor.byte_offset),
        }),
        EditorMode::Select {
            selected_block: Some(block_id),
            ..
        } => Some(ScrollFollowTarget {
            scope,
            block_id,
            byte_offset: None,
        }),
        _ => None,
    }
}

pub(crate) fn should_follow_cursor_after_wheel(
    suppressed_target: Option<&ScrollFollowTarget>,
    current_target: Option<&ScrollFollowTarget>,
) -> bool {
    match (suppressed_target, current_target) {
        (Some(suppressed), Some(current)) => suppressed != current,
        (Some(_), None) => false,
        _ => true,
    }
}

pub(crate) fn should_reset_wheel_scroll_suppression_for_command(command: &Command) -> bool {
    matches!(
        command,
        Command::MoveUp
            | Command::MoveDown
            | Command::MoveLeft
            | Command::MoveRight
            | Command::SelectNextBlock
            | Command::SelectPrevBlock
            | Command::SelectPageUp
            | Command::SelectPageDown
            | Command::MoveSelectionUp
            | Command::MoveSelectionDown
            | Command::EnterEditFromSelection
            | Command::SplitBlock
            | Command::OpenTaskSourceFromSelection
            | Command::OpenLinkAtIndex { .. }
            | Command::OpenFirstLink
            | Command::FollowLink
    )
}

pub(crate) fn expanded_stream_range_to_include_date(
    loaded_range: &crate::core::view_mode::DateRange,
    date: chrono::NaiveDate,
) -> Option<crate::core::view_mode::DateRange> {
    if loaded_range.contains(date) {
        return None;
    }
    let mut expanded = loaded_range.clone();
    if date < expanded.start {
        expanded.extend_start(date);
    } else if date > expanded.end {
        expanded.extend_end(date);
    }
    Some(expanded)
}

pub(crate) fn ensure_active_stream_date_loaded_for_follow(executor: &mut CommandExecutor) -> bool {
    let (anchor_date, loaded_range) = match &executor.view_mode {
        ViewMode::JournalStream {
            anchor_date,
            loaded_range,
        } => (*anchor_date, loaded_range.clone()),
        ViewMode::SinglePage(_)
        | ViewMode::TasksOverview { .. }
        | ViewMode::NamespaceTarget { .. }
        | ViewMode::TagTarget { .. }
        | ViewMode::PropertyKeyTarget { .. }
        | ViewMode::PropertyValueTarget { .. }
        | ViewMode::BlockExcerpt { .. } => return false,
    };

    let active_block_id = match executor.editor_mode() {
        EditorMode::Edit { cursor, .. } => Some(cursor.block_id),
        EditorMode::Select {
            selected_block: Some(block_id),
            ..
        } => Some(block_id),
        _ => None,
    };
    let Some(active_block_id) = active_block_id else {
        return false;
    };
    let Some(active_page) = executor.document.find_page_of_block(&active_block_id) else {
        return false;
    };
    let Some(active_date) = crate::core::view_mode::parse_journal_date(active_page.key.as_str())
    else {
        return false;
    };
    let Some(expanded_range) = expanded_stream_range_to_include_date(&loaded_range, active_date)
    else {
        return false;
    };

    executor.view_mode = ViewMode::JournalStream {
        anchor_date,
        loaded_range: expanded_range,
    };
    true
}

pub(crate) fn wheel_anchor_position_for_stream(
    scroll_offset: usize,
    viewport_height: usize,
    total_rows: usize,
    delta: i32,
) -> Option<(usize, usize)> {
    if viewport_height == 0 || total_rows == 0 {
        return None;
    }
    let visible_rows = total_rows
        .saturating_sub(scroll_offset)
        .min(viewport_height);
    if visible_rows == 0 {
        return None;
    }

    let row_on_screen = if delta < 0 { 0 } else { visible_rows - 1 };
    let anchor_index = scroll_offset.saturating_add(row_on_screen);
    if anchor_index >= total_rows {
        return None;
    }
    Some((anchor_index, row_on_screen))
}

pub(crate) fn stream_row_anchor_meta(
    rows: &[crate::ui::renderer::StreamVisualRow],
    row_index: usize,
) -> (Option<chrono::NaiveDate>, usize) {
    let host = (0..=row_index).rev().find_map(|idx| match rows.get(idx) {
        Some(crate::ui::renderer::StreamVisualRow::DateHeader { date, .. }) => Some((idx, *date)),
        _ => None,
    });
    match host {
        Some((host_idx, date)) => (Some(date), row_index.saturating_sub(host_idx)),
        None => (None, row_index),
    }
}

pub(crate) fn stream_row_anchor_key(
    rows: &[crate::ui::renderer::StreamVisualRow],
    row_index: usize,
) -> Option<StreamRowAnchorKey> {
    let row = rows.get(row_index)?;
    let key = match row {
        crate::ui::renderer::StreamVisualRow::DateHeader { date, row_type, .. } => {
            StreamRowAnchorKey::DateHeader {
                date: *date,
                row_type: row_type.clone(),
            }
        }
        crate::ui::renderer::StreamVisualRow::Content(content_row) => {
            let context = crate::ui::renderer::stream_visual_row_context(row_index, rows)
                .unwrap_or(StreamCursorContext::MainContent);
            let ordinal = (0..=row_index)
                .filter(|&idx| {
                    matches!(
                        rows.get(idx),
                        Some(crate::ui::renderer::StreamVisualRow::Content(candidate_row))
                            if candidate_row.block_id == content_row.block_id
                                && candidate_row.line_index == content_row.line_index
                                && candidate_row.kind == content_row.kind
                                && crate::ui::renderer::stream_visual_row_context(idx, rows)
                                    .is_some_and(|resolved| resolved == context)
                    )
                })
                .count()
                .saturating_sub(1);
            StreamRowAnchorKey::Content {
                block_id: content_row.block_id,
                line_index: content_row.line_index,
                row_kind: content_row.kind,
                ordinal,
                context,
            }
        }
        crate::ui::renderer::StreamVisualRow::BacklinksHeader {
            text,
            is_section_header,
            ..
        } => {
            let (host_date, section_offset) = stream_row_anchor_meta(rows, row_index);
            StreamRowAnchorKey::BacklinksHeader {
                host_date,
                text: text.clone(),
                is_section_header: *is_section_header,
                section_offset,
            }
        }
        crate::ui::renderer::StreamVisualRow::BacklinksSpacing => {
            let (host_date, section_offset) = stream_row_anchor_meta(rows, row_index);
            StreamRowAnchorKey::BacklinksSpacing {
                host_date,
                section_offset,
            }
        }
    };
    Some(key)
}

pub(crate) fn find_stream_row_index_by_anchor(
    rows: &[crate::ui::renderer::StreamVisualRow],
    key: &StreamRowAnchorKey,
) -> Option<usize> {
    let mut content_ordinal = 0usize;
    for (row_index, row) in rows.iter().enumerate() {
        let matches = match (key, row) {
            (
                StreamRowAnchorKey::DateHeader {
                    date,
                    row_type: expected_type,
                },
                crate::ui::renderer::StreamVisualRow::DateHeader {
                    date: actual_date,
                    row_type: actual_type,
                    ..
                },
            ) => date == actual_date && expected_type == actual_type,
            (
                StreamRowAnchorKey::Content {
                    block_id,
                    line_index,
                    row_kind,
                    ordinal,
                    context,
                },
                crate::ui::renderer::StreamVisualRow::Content(content_row),
            ) if *block_id == content_row.block_id
                && *line_index == content_row.line_index
                && *row_kind == content_row.kind =>
            {
                if !crate::ui::renderer::stream_visual_row_context(row_index, rows)
                    .is_some_and(|resolved| resolved == *context)
                {
                    false
                } else {
                    let is_match = content_ordinal == *ordinal;
                    content_ordinal += 1;
                    is_match
                }
            }
            (
                StreamRowAnchorKey::BacklinksHeader {
                    host_date,
                    text,
                    is_section_header,
                    section_offset,
                },
                crate::ui::renderer::StreamVisualRow::BacklinksHeader {
                    text: actual_text,
                    is_section_header: actual_section_header,
                    ..
                },
            ) => {
                let (actual_host_date, actual_offset) = stream_row_anchor_meta(rows, row_index);
                *host_date == actual_host_date
                    && text == actual_text
                    && *is_section_header == *actual_section_header
                    && *section_offset == actual_offset
            }
            (
                StreamRowAnchorKey::BacklinksSpacing {
                    host_date,
                    section_offset,
                },
                crate::ui::renderer::StreamVisualRow::BacklinksSpacing,
            ) => {
                let (actual_host_date, actual_offset) = stream_row_anchor_meta(rows, row_index);
                *host_date == actual_host_date && *section_offset == actual_offset
            }
            _ => false,
        };
        if matches {
            return Some(row_index);
        }
    }
    None
}

pub(crate) fn anchored_scroll_offset_after_rebuild(
    rows: &[crate::ui::renderer::StreamVisualRow],
    anchor: &PendingStreamScrollAnchor,
) -> Option<usize> {
    find_stream_row_index_by_anchor(rows, &anchor.key)
        .map(|index| index.saturating_sub(anchor.row_on_screen))
}

/// Create a CommandExecutor from a loaded document
///
/// If the document has pages/blocks, positions cursor in the first block of
/// today's journal (if exists) or the first block of any page.
pub(crate) fn detect_link_for_statusbar(
    executor: &CommandExecutor,
) -> Option<crate::ui::status_bar::LinkInfo> {
    use crate::core::format::{
        detect_link_at_cursor, find_link_labels_in_block, find_links_in_block,
    };

    match executor.editor_mode() {
        crate::core::commands::EditorMode::Edit { cursor, .. } => {
            // Edit mode: Detect link under cursor
            let block = executor.document.get_block(&cursor.block_id)?;
            let text = block.text.to_string();
            let link_target =
                detect_link_at_cursor(&text, cursor.byte_offset, executor.link_schemes())?;

            Some(crate::ui::status_bar::LinkInfo {
                lines: vec![format_link_target(&link_target)],
                link_count: 1,
                keyboard_slots: 0,
            })
        }
        crate::core::commands::EditorMode::Select { selected_block, .. } => {
            // Select mode: show links from the active row scope when table-row
            // navigation is active, otherwise from the whole selected block.
            selected_block.as_ref()?;
            let text = executor.select_mode_link_scope_text()?;
            let links = find_links_in_block(&text, executor.link_schemes());
            if links.is_empty() {
                return None;
            }
            let labels = find_link_labels_in_block(&text, executor.link_schemes());
            let link_count = links.len();
            let lines = links
                .iter()
                .enumerate()
                .map(|(idx, target)| {
                    let label = match target {
                        crate::core::format::LinkTarget::HttpLink(_)
                        | crate::core::format::LinkTarget::Video(_) => format_link_target(target),
                        _ => labels
                            .get(idx)
                            .filter(|label| !label.is_empty())
                            .cloned()
                            .unwrap_or_else(|| format_link_target(target)),
                    };
                    if idx < 10 {
                        let slot = if idx == 9 { 0 } else { idx + 1 };
                        format!("{slot}. {label}")
                    } else {
                        label.clone()
                    }
                })
                .collect::<Vec<_>>();

            Some(crate::ui::status_bar::LinkInfo {
                lines,
                link_count,
                keyboard_slots: link_count.min(10),
            })
        }
        crate::core::commands::EditorMode::Visual { .. } => {
            // Visual mode: No link detection
            None
        }
    }
}

pub(crate) fn format_link_target_overlay_message(
    link_info: &crate::ui::status_bar::LinkInfo,
) -> String {
    link_info.lines.join("\n")
}

pub(crate) fn wrap_info_box_lines(
    text: &str,
    max_content_width: usize,
    max_lines: usize,
) -> Vec<String> {
    if max_content_width == 0 || max_lines == 0 {
        return Vec::new();
    }

    let mut lines = Vec::new();
    for raw_line in text.lines() {
        if raw_line.is_empty() {
            lines.push(String::new());
            continue;
        }

        let mut current = String::new();
        for word in raw_line.split_whitespace() {
            let word_len = word.chars().count();
            if word_len > max_content_width {
                if !current.is_empty() {
                    lines.push(current);
                    current = String::new();
                }
                let mut chunk = String::new();
                for ch in word.chars() {
                    chunk.push(ch);
                    if chunk.chars().count() >= max_content_width {
                        lines.push(chunk);
                        chunk = String::new();
                    }
                }
                if !chunk.is_empty() {
                    current = chunk;
                }
                continue;
            }

            if current.is_empty() {
                current.push_str(word);
            } else {
                let candidate_len = current.chars().count() + 1 + word_len;
                if candidate_len <= max_content_width {
                    current.push(' ');
                    current.push_str(word);
                } else {
                    lines.push(current);
                    current = word.to_string();
                }
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }

    if lines.is_empty() {
        lines.push(String::new());
    }

    if lines.len() > max_lines {
        lines.truncate(max_lines);
        if let Some(last) = lines.last_mut() {
            let mut truncated = last
                .chars()
                .take(max_content_width.saturating_sub(1))
                .collect::<String>();
            if max_content_width > 0 {
                truncated.push('…');
            }
            *last = truncated;
        }
    }

    lines
}

pub(crate) fn info_box_rect(
    area: Rect,
    position: crate::core::config::InfoBoxPosition,
    lines: &[String],
) -> Rect {
    let max_box_width = ((area.width as usize * 80) / 100).max(3);
    let content_width = lines
        .iter()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(1)
        .clamp(1, max_box_width.saturating_sub(2));
    let box_width = (content_width + 2).min(max_box_width) as u16;
    // The caller's wrapping limits the number of lines.
    let box_height = (lines.len().max(1) + 2).min(area.height as usize) as u16;

    let x = match position {
        crate::core::config::InfoBoxPosition::TopLeft
        | crate::core::config::InfoBoxPosition::BottomLeft => area.x,
        crate::core::config::InfoBoxPosition::TopRight
        | crate::core::config::InfoBoxPosition::BottomRight => {
            area.x + area.width.saturating_sub(box_width)
        }
    };
    let y = match position {
        crate::core::config::InfoBoxPosition::TopLeft
        | crate::core::config::InfoBoxPosition::TopRight => area.y,
        crate::core::config::InfoBoxPosition::BottomLeft
        | crate::core::config::InfoBoxPosition::BottomRight => {
            area.y + area.height.saturating_sub(box_height)
        }
    };

    Rect {
        x,
        y,
        width: box_width,
        height: box_height,
    }
}

pub(crate) fn hide_link_target_box_for_collision(
    has_alert: bool,
    has_link_target: bool,
    alerts_pos: crate::core::config::InfoBoxPosition,
    link_pos: crate::core::config::InfoBoxPosition,
) -> bool {
    has_alert && has_link_target && alerts_pos == link_pos
}

pub(crate) fn is_navigation_or_selection_command(command: &Command) -> bool {
    matches!(
        command,
        Command::MoveUp
            | Command::MoveDown
            | Command::MoveLeft
            | Command::MoveRight
            | Command::MoveWordLeft
            | Command::MoveWordRight
            | Command::Home
            | Command::End
            | Command::DocumentHome
            | Command::DocumentEnd
            | Command::GoToPageProperty
            | Command::EnterSelectionMode
            | Command::EnterEditFromSelection
            | Command::ClearSelection
            | Command::SelectNextBlock
            | Command::SelectPrevBlock
            | Command::SelectPageUp
            | Command::SelectPageDown
            | Command::MoveSelectionUp
            | Command::MoveSelectionDown
            | Command::ExtendSelectionLeft
            | Command::ExtendSelectionRight
            | Command::ExtendSelectionUp
            | Command::ExtendSelectionDown
            | Command::ExtendSelectionHome
            | Command::ExtendSelectionEnd
            | Command::ExtendSelectionWordLeft
            | Command::ExtendSelectionWordRight
            | Command::ExtendBlockSelectionUp
            | Command::ExtendBlockSelectionDown
    )
}

#[derive(Debug, Clone)]
pub(crate) struct PrioritizedHint {
    label: String,
    keys: Vec<String>,
    priority: u32,
    action: KeyAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum CommandListSection {
    Global,
    SelectionMode,
    EditMode,
    VisualMode,
}

#[derive(Debug, Clone)]
pub(crate) struct SectionedCommand {
    section: CommandListSection,
    label: String,
    keys: Vec<String>,
    action: KeyAction,
}

#[derive(Debug, Clone)]
struct AggregatedCommandBinding {
    label: String,
    keys: Vec<String>,
    action: KeyAction,
}

/// Live executor capabilities used to evaluate registry availability declarations.
#[derive(Debug, Clone)]
pub(crate) struct CommandListCapabilities {
    available_requirements: Vec<&'static str>,
    mode: Option<EditorMode>,
    has_selection: bool,
    view_mode: Option<ViewMode>,
    in_table_editor: bool,
    input_owner: KeymapInputOwner,
    dialog: KeymapDialog,
    link_schemes: std::rc::Rc<crate::core::config::LinkSchemeTable>,
}

impl Default for CommandListCapabilities {
    fn default() -> Self {
        Self {
            available_requirements: Vec::new(),
            mode: None,
            has_selection: false,
            view_mode: None,
            in_table_editor: false,
            input_owner: KeymapInputOwner::Ordinary,
            dialog: KeymapDialog::None,
            link_schemes: std::rc::Rc::new(crate::core::config::LinkSchemeTable::default()),
        }
    }
}

impl CommandListCapabilities {
    pub(crate) fn from_executor(executor: &CommandExecutor) -> Self {
        let mut capabilities = Self {
            link_schemes: std::rc::Rc::clone(executor.link_schemes()),
            ..Self::default()
        };
        let active_block = executor
            .active_block_id()
            .and_then(|block_id| executor.document.get_block(&block_id));
        let template_target_is_owned = match &executor.view_mode {
            ViewMode::SinglePage(_) => {
                executor.single_page_cursor_context()
                    != crate::core::view_mode::SinglePageCursorContext::Backlinks
            }
            ViewMode::JournalStream { .. } => !matches!(
                executor.stream_cursor_context(),
                StreamCursorContext::Backlinks { .. }
            ),
            ViewMode::BlockExcerpt { .. } => true,
            _ => false,
        };
        let template_target_has_single_selection = matches!(
            executor.editor_mode(),
            EditorMode::Edit { .. }
                | EditorMode::Select {
                    selected_block: Some(_),
                    multi_block_selection: None,
                    ..
                }
        );
        if template_target_is_owned
            && template_target_has_single_selection
            && active_block.is_some_and(|block| !block.is_property_block())
        {
            capabilities.add("template_target");
        }

        capabilities.add("clipboard");
        capabilities.add("clipboard_markdown");
        if executor.tasks_feature_enabled() {
            capabilities.add("tasks_feature_enabled");
        }
        if executor.deletable_current_page() {
            capabilities.add("deletable_current_page");
        }
        if matches!(
            executor.editor_mode(),
            EditorMode::Edit { .. } | EditorMode::Select { .. }
        ) && active_block.is_some_and(|block| {
            !crate::core::code_block::code_occurrences(&block.text.to_string()).is_empty()
        }) && !matches!(
            executor.editor_mode(),
            EditorMode::Select {
                multi_block_selection: Some(_),
                ..
            }
        ) {
            capabilities.add("fenced_code_block");
        }
        if executor.valid_first_pipe_table() {
            capabilities.add("valid_first_pipe_table");
        }
        if executor.navigation_history.can_go_back() {
            capabilities.add("history_back");
        }
        if executor.navigation_history.can_go_forward() {
            capabilities.add("history_forward");
        }
        if executor.can_undo() {
            capabilities.add("undo_history");
        }
        if executor.can_redo() {
            capabilities.add("redo_history");
        }
        if executor.numbered_list_toggle_blocks().is_some() {
            capabilities.add("numbered_list_target");
        }
        if active_block.is_some() {
            capabilities.add("excerpt_source_block");
            capabilities.add("structural_guards");
            capabilities.add("pane_capable_active_target");
        }
        if matches!(
            executor.editor_mode(),
            EditorMode::Edit { .. }
                | EditorMode::Select {
                    selected_block: Some(_),
                    ..
                }
        ) {
            capabilities.add("page_property_source_block");
        }
        // In the cockpit the fold target is the selected, still-eligible
        // source task; elsewhere it is the active block.
        let collapse_target = if matches!(executor.view_mode, ViewMode::TasksOverview { .. }) {
            executor
                .selected_tasks_overview_source()
                .and_then(|(_, block_id)| executor.document.get_block(&block_id))
        } else {
            active_block
        };
        if let Some(block) = collapse_target {
            if !block.children.is_empty() {
                capabilities.add("collapsible_block");
            }
            // Expand acts only on blocks with children (spec 20 §4.9).
            if block.is_collapsed() && !block.children.is_empty() {
                capabilities.add("collapsed_block");
            }
        }
        let tracking_source = if matches!(executor.view_mode, ViewMode::TasksOverview { .. }) {
            executor
                .selected_tasks_overview_source()
                .map(|(_, block_id)| block_id)
        } else {
            let block_id = match executor.editor_mode() {
                EditorMode::Edit { cursor, .. } => Some(cursor.block_id),
                EditorMode::Select {
                    selected_block: Some(block_id),
                    multi_block_selection: None,
                    ..
                } => Some(block_id),
                _ => None,
            };
            block_id.filter(|block_id| executor.is_active_editable_content_source(*block_id))
        };
        // Mirrors the target guard of `execute_cycle_task_status`.
        let cycle_task_status_target =
            if matches!(executor.view_mode, ViewMode::TasksOverview { .. }) {
                matches!(executor.editor_mode(), EditorMode::Select { .. })
                    .then_some(tracking_source)
                    .flatten()
            } else {
                tracking_source
            };
        if cycle_task_status_target.is_some_and(|id| executor.document.get_block(&id).is_some()) {
            capabilities.add("cycle_task_status_target");
        }
        if let Some(block) = tracking_source.and_then(|id| executor.document.get_block(&id)) {
            let text = block.text.to_string();
            let status = detect_task_status(&text).map(|task| task.status);
            let tracking = crate::core::format::TimeTracking::parse(&text);
            let state = if tracking.intervals.is_empty() && tracking.error.is_none() {
                crate::core::format::TimeTrackingState::Absent
            } else {
                tracking.evaluate(chrono::Utc::now())
            };
            match state {
                crate::core::format::TimeTrackingState::Absent if status.is_some() => {
                    capabilities.add("start_task_tracking");
                }
                crate::core::format::TimeTrackingState::Valid { open: false, .. } => {
                    if status.is_some() {
                        capabilities.add("start_task_tracking");
                    }
                    if status == Some(TaskStatus::Doing) && !tracking.intervals.is_empty() {
                        capabilities.add("finish_task_tracking");
                    }
                }
                crate::core::format::TimeTrackingState::Valid { open: true, .. }
                    if status == Some(TaskStatus::Doing) =>
                {
                    capabilities.add("pause_task_tracking");
                    capabilities.add("finish_task_tracking");
                }
                crate::core::format::TimeTrackingState::Invalid(_) if status.is_some() => {
                    capabilities.add("invalid_task_tracking_data");
                }
                _ => {}
            }
        }
        if !matches!(executor.view_mode, ViewMode::TasksOverview { .. })
            && executor
                .selected_block()
                .and_then(|block_id| executor.document.get_block(&block_id))
                .is_some_and(|block| !block.children.is_empty())
        {
            capabilities.add("collapsible_block");
        }

        if executor.has_actionable_target() {
            capabilities.add("actionable_target");
        }
        if executor.has_actionable_target() && !executor.actionable_target_is_external() {
            capabilities.add("pane_capable_link_under_cursor");
        }
        if executor.actionable_target_is_external() {
            capabilities.add("external_actionable_target");
        }

        if executor.has_pane_capable_selected_source() {
            capabilities.add("pane_capable_selected_source");
        }

        if executor
            .selected_block()
            .is_some_and(|block_id| executor.document.get_block(&block_id).is_some())
        {
            capabilities.add("selected_real_block");
            capabilities.add("selectable_real_block");
            capabilities.add("insertion_target");
        }
        if matches!(executor.view_mode, ViewMode::TasksOverview { .. })
            && executor.selected_block().is_some()
        {
            capabilities.add("task_source");
        }
        if executor.pane_state.reference().is_some() {
            capabilities.add("reference_pane_open");
            capabilities.add("split_pane_open");
        }
        if let Some(scope) = executor.select_mode_link_scope_text()
            && active_block.is_some()
        {
            capabilities.add("select_mode_link_scope");
            let link_count = find_links_in_block(&scope, executor.link_schemes()).len();
            if link_count > 0 {
                capabilities.add("keyboard_addressable_link");
            }
            for index in 1..=link_count.min(10) {
                capabilities.add_indexed_link(index);
            }
        }

        capabilities
    }

    pub(crate) fn with_command_list_context(
        &self,
        mode: &EditorMode,
        has_selection: bool,
        view_mode: &ViewMode,
        link_info: &Option<crate::ui::status_bar::LinkInfo>,
        in_table_editor: bool,
    ) -> Self {
        let mut capabilities = self.clone();
        capabilities.mode = Some(mode.clone());
        capabilities.has_selection = has_selection;
        capabilities.view_mode = Some(view_mode.clone());
        capabilities.in_table_editor = in_table_editor;
        if matches!(
            mode,
            EditorMode::Edit {
                char_selection: Some(_),
                ..
            }
        ) {
            capabilities.add("character_selection");
        }
        if matches!(
            mode,
            EditorMode::Select {
                multi_block_selection: Some(_),
                ..
            }
        ) {
            capabilities.add("multi_block_selection");
        }
        if link_info.is_some() {
            capabilities.add("link_under_cursor");
        }
        // Indexed slots are derived from source text in `from_executor`.
        // LinkInfo is presentation-only: rendered labels may contain text
        // which the link parser would otherwise treat as additional links.
        capabilities
    }

    pub(crate) fn with_view_search(
        &self,
        page_search: &crate::ui::page_search::PageSearchState,
    ) -> Self {
        let mut capabilities = self.clone();
        capabilities.input_owner = if page_search.is_open() {
            KeymapInputOwner::ViewSearch
        } else {
            KeymapInputOwner::Ordinary
        };
        if page_search.is_open() && page_search.match_count() > 0 {
            capabilities.add("active_search_match");
        }
        capabilities
    }

    pub(crate) fn with_dialog(&self, dialog: KeymapDialog) -> Self {
        let mut capabilities = self.clone();
        capabilities.dialog = dialog;
        capabilities
    }

    #[cfg(test)]
    pub(crate) fn with_requirement(mut self, requirement: &'static str) -> Self {
        self.add(requirement);
        self
    }

    fn add(&mut self, requirement: &'static str) {
        if !self.available_requirements.contains(&requirement) {
            self.available_requirements.push(requirement);
        }
    }

    fn supports(&self, requirement: &str) -> bool {
        self.available_requirements.contains(&requirement)
    }

    fn add_indexed_link(&mut self, index: usize) {
        const INDEXED_LINKS: [&str; 10] = [
            "indexed_link:1",
            "indexed_link:2",
            "indexed_link:3",
            "indexed_link:4",
            "indexed_link:5",
            "indexed_link:6",
            "indexed_link:7",
            "indexed_link:8",
            "indexed_link:9",
            "indexed_link:10",
        ];
        self.add(INDEXED_LINKS[index - 1]);
    }
}

pub(crate) fn status_hint_priority(action: &KeyAction, mode: &EditorMode, has_alert: bool) -> u16 {
    if has_alert && matches!(action, KeyAction::Command(Command::DismissAlerts)) {
        return 0;
    }

    match mode {
        EditorMode::Edit { .. } => match action {
            KeyAction::OpenCommandList => 10,
            KeyAction::OpenQuickOpen => 20,
            KeyAction::Command(Command::FollowLink) => 30,
            KeyAction::Command(Command::OpenRenamePageDialog) => 40,
            KeyAction::Command(Command::OpenDeletePageDialog) => 41,
            KeyAction::Command(Command::ToggleJournalStream)
            | KeyAction::Command(Command::JumpToTodayAndEdit) => 50,
            KeyAction::OpenWorkspaceSwitcher => 60,
            KeyAction::Command(Command::Undo) | KeyAction::Command(Command::Redo) => 70,
            KeyAction::Command(Command::ToggleBlockCollapse)
            | KeyAction::Command(Command::CollapseBlock)
            | KeyAction::Command(Command::ExpandBlock) => 80,
            KeyAction::Quit => 200,
            _ => 500,
        },
        EditorMode::Select { .. } => match action {
            KeyAction::OpenCommandList => 10,
            KeyAction::OpenQuickOpen => 20,
            KeyAction::Command(Command::OpenFirstLink) => 30,
            KeyAction::Command(Command::OpenLinkAtIndex { .. }) => 30,
            KeyAction::Command(Command::CopyBlockReference) => 40,
            KeyAction::Command(Command::GitCommit)
            | KeyAction::Command(Command::GitPullRebase)
            | KeyAction::Command(Command::GitFetch) => 50,
            KeyAction::Command(Command::ToggleJournalStream)
            | KeyAction::Command(Command::JumpToTodayAndEdit) => 60,
            KeyAction::OpenWorkspaceSwitcher => 70,
            KeyAction::Command(Command::Undo) | KeyAction::Command(Command::Redo) => 80,
            KeyAction::Command(Command::ToggleBlockCollapse)
            | KeyAction::Command(Command::CollapseBlock)
            | KeyAction::Command(Command::ExpandBlock) => 90,
            KeyAction::Quit => 200,
            _ => 500,
        },
        EditorMode::Visual { .. } => match action {
            KeyAction::OpenCommandList => 10,
            KeyAction::OpenQuickOpen => 20,
            KeyAction::OpenWorkspaceSwitcher => 30,
            KeyAction::Quit => 200,
            _ => 500,
        },
    }
}

fn status_hint_relevance(action: &KeyAction, context: &StatusHintContext) -> u16 {
    if context.has_alert && matches!(action, KeyAction::Command(Command::DismissAlerts)) {
        return 0;
    }

    if context.in_table_editor {
        return match action {
            KeyAction::Command(Command::TableEnterCellEdit)
            | KeyAction::Command(Command::TableCloseEditor) => 0,
            KeyAction::Command(Command::TableNextCell)
            | KeyAction::Command(Command::TablePrevCell) => 10,
            KeyAction::Command(Command::TableInsertRowBelow)
            | KeyAction::Command(Command::TableInsertRowAbove)
            | KeyAction::Command(Command::TableInsertColRight)
            | KeyAction::Command(Command::TableInsertColLeft)
            | KeyAction::Command(Command::TableDeleteRow)
            | KeyAction::Command(Command::TableDeleteCol)
            | KeyAction::Command(Command::TableCycleAlignment) => 20,
            KeyAction::Command(Command::TableMoveRowUp)
            | KeyAction::Command(Command::TableMoveRowDown)
            | KeyAction::Command(Command::TableMoveColLeft)
            | KeyAction::Command(Command::TableMoveColRight) => 30,
            _ => 100,
        };
    }

    match action {
        KeyAction::Command(Command::OpenTaskSourceFromSelection)
            if matches!(
                context.view_mode,
                ViewMode::TasksOverview { .. }
                    | ViewMode::NamespaceTarget { .. }
                    | ViewMode::TagTarget { .. }
                    | ViewMode::PropertyKeyTarget { .. }
                    | ViewMode::PropertyValueTarget { .. }
            ) =>
        {
            10
        }
        KeyAction::Command(Command::CycleTaskStatus)
            if context
                .active_block
                .is_some_and(|block| block.task_status.is_some()) =>
        {
            20
        }
        KeyAction::Command(Command::FollowLink | Command::FollowLinkInReferencePane)
            if context.link_info.is_some() =>
        {
            30
        }
        KeyAction::Command(Command::OpenFirstLink)
            if context
                .link_info
                .as_ref()
                .is_some_and(|info| info.keyboard_slots > 0) =>
        {
            30
        }
        KeyAction::Command(Command::OpenLinkAtIndex { index })
            if context
                .link_info
                .as_ref()
                .is_some_and(|info| *index < info.keyboard_slots) =>
        {
            30
        }
        _ => 100,
    }
}

pub(crate) fn command_list_section_title(section: CommandListSection) -> String {
    match section {
        CommandListSection::Global => {
            rust_i18n::t!("dialogs.command_list.section_global").to_string()
        }
        CommandListSection::SelectionMode => {
            rust_i18n::t!("dialogs.command_list.section_selection_mode").to_string()
        }
        CommandListSection::EditMode => {
            rust_i18n::t!("dialogs.command_list.section_edit_mode").to_string()
        }
        CommandListSection::VisualMode => {
            rust_i18n::t!("dialogs.command_list.section_visual_mode").to_string()
        }
    }
}

pub(crate) fn command_list_section_priority(section: CommandListSection) -> u16 {
    match section {
        CommandListSection::Global => 0,
        CommandListSection::SelectionMode => 1,
        CommandListSection::EditMode => 2,
        CommandListSection::VisualMode => 3,
    }
}

pub(crate) fn section_for_action(
    action: &KeyAction,
    active_section: CommandListSection,
    edit_actions: &[KeyAction],
    select_actions: &[KeyAction],
    visual_actions: &[KeyAction],
) -> CommandListSection {
    if edit_actions.contains(action)
        && select_actions.contains(action)
        && visual_actions.contains(action)
    {
        CommandListSection::Global
    } else {
        active_section
    }
}

fn section_for_mode(mode: &EditorMode) -> CommandListSection {
    match mode {
        EditorMode::Edit { .. } => CommandListSection::EditMode,
        EditorMode::Select { .. } => CommandListSection::SelectionMode,
        EditorMode::Visual { .. } => CommandListSection::VisualMode,
    }
}

pub(crate) fn build_status_bar_hints(
    keymap: &Keymap,
    context: &StatusHintContext,
    capabilities: &CommandListCapabilities,
) -> Vec<StatusBarHint> {
    if context.table_editor_editing {
        return vec![
            StatusBarHint {
                label: rust_i18n::t!("status_bar.confirm").to_string(),
                key: "Enter".to_string(),
            },
            StatusBarHint {
                label: rust_i18n::t!("status_bar.cancel").to_string(),
                key: "Esc".to_string(),
            },
        ];
    }

    let mut hints: Vec<PrioritizedHint> = Vec::new();
    let keymap_context = context.keymap_context_with_capabilities(capabilities);
    for binding in keymap.available_bindings_with_full_context(&keymap_context) {
        if context.in_table_editor && !action_supported_in_table_editor_status_bar(&binding.action)
        {
            continue;
        }
        if !registry_action_permitted(&binding.action, capabilities) {
            continue;
        }
        if let KeyAction::Command(command) = &binding.action
            && is_navigation_or_selection_command(command)
        {
            continue;
        }
        if let Some(existing) = hints.iter_mut().find(|hint| hint.action == binding.action) {
            if !existing.keys.contains(&binding.keys) {
                existing.keys.push(binding.keys);
            }
            continue;
        }
        hints.push(PrioritizedHint {
            label: binding.label,
            keys: vec![binding.keys],
            priority: u32::from(status_hint_relevance(&binding.action, context)) * 1000
                + u32::from(status_hint_priority(
                    &binding.action,
                    &context.mode,
                    context.has_alert,
                )),
            action: binding.action,
        });
    }

    if !context.in_table_editor
        && registry_action_permitted(&KeyAction::OpenCommandList, capabilities)
        && !hints
            .iter()
            .any(|hint| matches!(hint.action, KeyAction::OpenCommandList))
    {
        hints.push(PrioritizedHint {
            label: rust_i18n::t!("commands.short.open_command_list").to_string(),
            keys: vec!["F1".to_string()],
            priority: u32::from(status_hint_relevance(&KeyAction::OpenCommandList, context)) * 1000
                + u32::from(status_hint_priority(
                    &KeyAction::OpenCommandList,
                    &context.mode,
                    context.has_alert,
                )),
            action: KeyAction::OpenCommandList,
        });
    }

    hints.sort_by(|a, b| {
        a.priority
            .cmp(&b.priority)
            .then_with(|| a.label.cmp(&b.label))
            .then_with(|| a.keys.cmp(&b.keys))
    });
    hints.dedup_by(|a, b| a.label == b.label);

    hints
        .into_iter()
        .map(|hint| StatusBarHint {
            label: hint.label,
            key: hint
                .keys
                .into_iter()
                .take(2)
                .collect::<Vec<_>>()
                .join(" / "),
        })
        .collect()
}

fn action_supported_in_table_editor_status_bar(action: &KeyAction) -> bool {
    matches!(
        action,
        KeyAction::Command(
            Command::TableMoveCursorUp
                | Command::TableMoveCursorDown
                | Command::TableMoveCursorLeft
                | Command::TableMoveCursorRight
                | Command::TableNextCell
                | Command::TablePrevCell
                | Command::TableEnterCellEdit
                | Command::TableCloseEditor
                | Command::TableInsertRowBelow
                | Command::TableInsertRowAbove
                | Command::TableInsertColRight
                | Command::TableInsertColLeft
                | Command::TableDeleteRow
                | Command::TableDeleteCol
                | Command::TableMoveRowUp
                | Command::TableMoveRowDown
                | Command::TableMoveColLeft
                | Command::TableMoveColRight
                | Command::TableCycleAlignment
        )
    )
}

pub(crate) fn build_command_list_entries(
    keymap: &Keymap,
    mode: EditorMode,
    has_selection: bool,
    view_mode: &ViewMode,
    link_info: &Option<crate::ui::status_bar::LinkInfo>,
    in_table_editor: bool,
) -> Vec<CommandListEntry> {
    build_command_list_entries_with_capabilities(
        keymap,
        mode,
        has_selection,
        view_mode,
        link_info,
        in_table_editor,
        &CommandListCapabilities::default(),
    )
}

pub(crate) fn build_command_list_entries_with_capabilities(
    keymap: &Keymap,
    mode: EditorMode,
    has_selection: bool,
    view_mode: &ViewMode,
    link_info: &Option<crate::ui::status_bar::LinkInfo>,
    in_table_editor: bool,
    capabilities: &CommandListCapabilities,
) -> Vec<CommandListEntry> {
    let edit_mode = EditorMode::Edit {
        cursor: Cursor::new(BlockId::new(), 0),
        char_selection: None,
    };
    let select_mode = EditorMode::Select {
        selected_block: Some(BlockId::new()),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let visual_cursor = Cursor::new(BlockId::new(), 0);
    let visual_mode = EditorMode::Visual {
        anchor: visual_cursor.clone(),
        head: visual_cursor,
    };
    let active_section = section_for_mode(&mode);

    let has_link = link_info.is_some();
    let edit_commands = aggregate_command_list_bindings(
        keymap,
        edit_mode.clone(),
        has_selection,
        view_mode,
        has_link,
        link_info,
        in_table_editor,
        capabilities,
    );
    let select_commands = aggregate_command_list_bindings(
        keymap,
        select_mode.clone(),
        has_selection,
        view_mode,
        has_link,
        link_info,
        in_table_editor,
        capabilities,
    );
    let visual_commands = aggregate_command_list_bindings(
        keymap,
        visual_mode,
        has_selection,
        view_mode,
        has_link,
        link_info,
        in_table_editor,
        capabilities,
    );
    let visible_bindings = aggregate_command_list_bindings(
        keymap,
        mode,
        has_selection,
        view_mode,
        has_link,
        link_info,
        in_table_editor,
        capabilities,
    );

    let edit_actions: Vec<KeyAction> = edit_commands
        .iter()
        .map(|binding| binding.action.clone())
        .collect();
    let select_actions: Vec<KeyAction> = select_commands
        .iter()
        .map(|binding| binding.action.clone())
        .collect();
    let visual_actions: Vec<KeyAction> = visual_commands
        .iter()
        .map(|binding| binding.action.clone())
        .collect();

    let mut all = Vec::new();
    for binding in visible_bindings {
        if all
            .iter()
            .any(|existing: &SectionedCommand| existing.action == binding.action)
        {
            continue;
        }
        let section = section_for_action(
            &binding.action,
            active_section,
            &edit_actions,
            &select_actions,
            &visual_actions,
        );
        all.push(SectionedCommand {
            section,
            label: binding.label,
            keys: binding.keys,
            action: binding.action,
        });
    }
    all.sort_by(|a, b| {
        command_list_section_priority(a.section)
            .cmp(&command_list_section_priority(b.section))
            .then_with(|| a.label.cmp(&b.label))
            .then_with(|| a.keys.cmp(&b.keys))
    });

    let sections = [
        CommandListSection::Global,
        CommandListSection::SelectionMode,
        CommandListSection::EditMode,
        CommandListSection::VisualMode,
    ];

    let mut entries = Vec::new();
    for (section_index, section) in sections.iter().enumerate() {
        if section_index > 0 {
            entries.push(CommandListEntry::spacer());
        }
        entries.push(CommandListEntry::section_header(
            command_list_section_title(*section),
        ));

        let mode_for_priority = match section {
            CommandListSection::Global => EditorMode::Select {
                selected_block: Some(BlockId::new()),
                multi_block_selection: None,
                table_row_selection: None,
            },
            CommandListSection::SelectionMode => EditorMode::Select {
                selected_block: Some(BlockId::new()),
                multi_block_selection: None,
                table_row_selection: None,
            },
            CommandListSection::EditMode => EditorMode::Edit {
                cursor: Cursor::new(BlockId::new(), 0),
                char_selection: None,
            },
            CommandListSection::VisualMode => {
                let cursor = Cursor::new(BlockId::new(), 0);
                EditorMode::Visual {
                    anchor: cursor.clone(),
                    head: cursor,
                }
            }
        };

        let mut section_bindings: Vec<_> = all
            .iter()
            .filter(|binding| binding.section == *section)
            .cloned()
            .collect();

        section_bindings.sort_by(|a, b| {
            status_hint_priority(&a.action, &mode_for_priority, false)
                .cmp(&status_hint_priority(&b.action, &mode_for_priority, false))
                .then_with(|| a.label.cmp(&b.label))
                .then_with(|| a.keys.cmp(&b.keys))
        });

        if section_bindings.is_empty() {
            entries.push(CommandListEntry::empty_section_hint(
                rust_i18n::t!("dialogs.command_list.empty_section").to_string(),
            ));
        } else {
            for binding in section_bindings {
                entries.push(CommandListEntry::binding_action(
                    binding.label,
                    binding.keys.join(", "),
                    binding.action,
                ));
            }
        }
    }

    entries
}

#[allow(clippy::too_many_arguments)] // Preserves the existing Command List context boundary.
fn aggregate_command_list_bindings(
    keymap: &Keymap,
    mode: EditorMode,
    has_selection: bool,
    view_mode: &ViewMode,
    has_link: bool,
    link_info: &Option<crate::ui::status_bar::LinkInfo>,
    in_table_editor: bool,
    capabilities: &CommandListCapabilities,
) -> Vec<AggregatedCommandBinding> {
    let mut bindings = Vec::new();
    let capabilities = capabilities.with_command_list_context(
        &mode,
        has_selection,
        view_mode,
        link_info,
        in_table_editor,
    );
    let mut keymap_context = crate::ui::tui::KeymapContext::ordinary(&mode, view_mode);
    keymap_context.has_link = has_link;
    keymap_context.in_table_editor = in_table_editor;
    keymap_context.active_block_is_fenced = capabilities.supports("fenced_code_block");
    for binding in keymap.available_bindings_with_full_context(&keymap_context) {
        if in_table_editor && !action_supported_in_table_editor_command_list(&binding.action) {
            continue;
        }
        if !registry_action_available(&binding.action, &capabilities) {
            continue;
        }
        bindings.push(binding);
    }

    let mut aggregated = Vec::<AggregatedCommandBinding>::new();
    for binding in bindings {
        if let Some(existing) = aggregated
            .iter_mut()
            .find(|entry| entry.action == binding.action)
        {
            if !existing.keys.contains(&binding.keys) {
                existing.keys.push(binding.keys);
            }
            continue;
        }

        aggregated.push(AggregatedCommandBinding {
            label: crate::ui::tui::action_label_long(&binding.action),
            keys: vec![binding.keys],
            action: binding.action,
        });
    }

    for action in unbound_command_list_actions(&capabilities) {
        if in_table_editor && !action_supported_in_table_editor_command_list(&action) {
            continue;
        }
        if aggregated.iter().any(|entry| entry.action == action) {
            continue;
        }

        aggregated.push(AggregatedCommandBinding {
            label: crate::ui::tui::action_label_long(&action),
            keys: Vec::new(),
            action,
        });
    }

    aggregated
}

fn action_supported_in_table_editor_command_list(action: &KeyAction) -> bool {
    matches!(action, KeyAction::OpenCommandList)
        || action_supported_in_table_editor_status_bar(action)
}

fn unbound_command_list_actions(capabilities: &CommandListCapabilities) -> Vec<KeyAction> {
    command_registry()
        .iter()
        .filter(|entry| {
            (entry.intentionally_unbound
                || matches!(
                    entry.descriptor,
                    crate::ui::keymap_config::RegistryDescriptor::Resolver(_)
                ))
                && entry.command_list_visibility == CommandListVisibility::Executable
                && registry_entry_available(entry, capabilities)
        })
        .map(|entry| key_action_from_registry_spec(key_action_spec_from_registry_entry(entry, 0)))
        .filter(|action| !matches!(action, KeyAction::None))
        .collect()
}

pub(crate) fn registry_entry_available(
    entry: &CommandRegistryEntry,
    capabilities: &CommandListCapabilities,
) -> bool {
    [
        RegistryDimension::Surface,
        RegistryDimension::Mode,
        RegistryDimension::View,
        RegistryDimension::Selection,
        RegistryDimension::PageKind,
        RegistryDimension::TableEditor,
        RegistryDimension::Dialog,
        RegistryDimension::Behavior,
        RegistryDimension::InputOwner,
        RegistryDimension::BestEffort,
    ]
    .into_iter()
    .all(|dimension| registry_dimension_matches(entry, dimension, capabilities))
        && entry
            .availability
            .iter()
            .filter(|token| token.dimension == RegistryDimension::Requires)
            .all(|token| registry_requirement_available(token.value, capabilities))
}

pub(crate) fn registry_command_available(
    command_id: &str,
    capabilities: &CommandListCapabilities,
) -> bool {
    command_registry_entry(command_id)
        .is_none_or(|entry| registry_entry_available(entry, capabilities))
}

pub(crate) fn live_command_capabilities(
    executor: &CommandExecutor,
    link_info: &Option<crate::ui::status_bar::LinkInfo>,
    in_table_editor: bool,
    page_search: &crate::ui::page_search::PageSearchState,
) -> CommandListCapabilities {
    live_focused_command_capabilities(
        executor,
        link_info,
        in_table_editor,
        page_search,
        KeymapDialog::None,
    )
}

pub(crate) fn live_focused_command_capabilities(
    executor: &CommandExecutor,
    link_info: &Option<crate::ui::status_bar::LinkInfo>,
    in_table_editor: bool,
    page_search: &crate::ui::page_search::PageSearchState,
    dialog: KeymapDialog,
) -> CommandListCapabilities {
    let mode = executor.editor_mode();
    CommandListCapabilities::from_executor(executor)
        .with_command_list_context(
            &mode,
            mode.selected_block().is_some(),
            &executor.view_mode,
            link_info,
            in_table_editor,
        )
        .with_view_search(page_search)
        .with_dialog(dialog)
}

fn registry_action_available(action: &KeyAction, capabilities: &CommandListCapabilities) -> bool {
    registry_entry_for_action(action)
        .is_some_and(|entry| registry_entry_available(entry, capabilities))
}

pub(crate) fn registry_action_permitted(
    action: &KeyAction,
    capabilities: &CommandListCapabilities,
) -> bool {
    registry_entry_for_action(action)
        .is_none_or(|entry| registry_entry_available(entry, capabilities))
}

pub(crate) enum RegistryActionDispatchEvaluation {
    Permitted(CommandListCapabilities),
    Rejected(String),
    Deferred,
}

pub(crate) fn evaluate_registry_action_for_dispatch(
    action: &KeyAction,
    executor: &CommandExecutor,
    in_table_editor: bool,
    page_search: &crate::ui::page_search::PageSearchState,
) -> RegistryActionDispatchEvaluation {
    evaluate_focused_registry_action_for_dispatch(
        action,
        executor,
        in_table_editor,
        page_search,
        KeymapDialog::None,
    )
}

pub(crate) fn evaluate_focused_registry_action_for_dispatch(
    action: &KeyAction,
    executor: &CommandExecutor,
    in_table_editor: bool,
    page_search: &crate::ui::page_search::PageSearchState,
    dialog: KeymapDialog,
) -> RegistryActionDispatchEvaluation {
    let Some(entry) = registry_entry_for_action(action) else {
        return RegistryActionDispatchEvaluation::Deferred;
    };
    let link_info = detect_link_for_statusbar(executor);
    let capabilities = live_focused_command_capabilities(
        executor,
        &link_info,
        in_table_editor,
        page_search,
        dialog,
    );
    if registry_entry_available(entry, &capabilities) {
        RegistryActionDispatchEvaluation::Permitted(capabilities)
    } else if is_task_tracking_action(action) && capabilities.supports("invalid_task_tracking_data")
    {
        RegistryActionDispatchEvaluation::Rejected(
            rust_i18n::t!("time_tracking.invalid_entries").to_string(),
        )
    } else {
        RegistryActionDispatchEvaluation::Rejected(
            rust_i18n::t!(
                "commands.feedback.unavailable",
                command = action_label(action)
            )
            .to_string(),
        )
    }
}

fn is_task_tracking_action(action: &KeyAction) -> bool {
    matches!(
        action,
        KeyAction::Command(
            Command::StartTaskTracking | Command::PauseTaskTracking | Command::FinishTaskTracking
        )
    )
}

fn registry_entry_for_action(action: &KeyAction) -> Option<&'static CommandRegistryEntry> {
    match action {
        KeyAction::Command(command) => command_registry_entry_for_command(command),
        KeyAction::OpenQuickOpen => command_registry_entry_for_app_action(AppAction::OpenQuickOpen),
        KeyAction::OpenWorkspaceSwitcher => {
            command_registry_entry_for_app_action(AppAction::OpenWorkspaceSwitcher)
        }
        KeyAction::OpenTemplatePicker => {
            command_registry_entry_for_app_action(AppAction::OpenTemplatePicker)
        }
        KeyAction::OpenCommandList => command_registry_entry_for_app_action(AppAction::OpenHelp),
        KeyAction::Quit => command_registry_entry_for_app_action(AppAction::Quit),
        KeyAction::None => None,
    }
}

fn registry_dimension_matches(
    entry: &CommandRegistryEntry,
    dimension: RegistryDimension,
    capabilities: &CommandListCapabilities,
) -> bool {
    let mut tokens = entry
        .availability
        .iter()
        .filter(|token| token.dimension == dimension);
    tokens.next().is_none_or(|first| {
        registry_token_available(first.value, dimension, capabilities)
            || tokens.any(|token| registry_token_available(token.value, dimension, capabilities))
    })
}

fn registry_token_available(
    value: &str,
    dimension: RegistryDimension,
    capabilities: &CommandListCapabilities,
) -> bool {
    match dimension {
        RegistryDimension::Surface => matches!(value, "ordinary" | "global"),
        RegistryDimension::Mode => match value {
            "edit" => matches!(capabilities.mode.as_ref(), Some(EditorMode::Edit { .. })),
            "select" => matches!(capabilities.mode.as_ref(), Some(EditorMode::Select { .. })),
            "visual" => matches!(capabilities.mode.as_ref(), Some(EditorMode::Visual { .. })),
            _ => false,
        },
        RegistryDimension::View => match value {
            "single" => matches!(
                capabilities.view_mode.as_ref(),
                Some(ViewMode::SinglePage(_))
            ),
            "journal" => matches!(
                capabilities.view_mode.as_ref(),
                Some(ViewMode::JournalStream { .. })
            ),
            "block_excerpt" => matches!(
                capabilities.view_mode.as_ref(),
                Some(ViewMode::BlockExcerpt { .. })
            ),
            "tasks_overview" => matches!(
                capabilities.view_mode.as_ref(),
                Some(ViewMode::TasksOverview { .. })
            ),
            "not_journal" => !matches!(
                capabilities.view_mode.as_ref(),
                Some(ViewMode::JournalStream { .. })
            ),
            _ => false,
        },
        RegistryDimension::Selection => match value {
            "some" => capabilities.has_selection,
            "none" => !capabilities.has_selection,
            "single" => matches!(
                capabilities.mode.as_ref(),
                Some(EditorMode::Select {
                    multi_block_selection: None,
                    ..
                })
            ),
            "multi" => capabilities.supports("multi_block_selection"),
            "character" => capabilities.supports("character_selection"),
            _ => false,
        },
        RegistryDimension::PageKind => match value {
            "journal" => {
                matches!(
                    capabilities.view_mode.as_ref(),
                    Some(ViewMode::JournalStream { .. })
                ) || matches!(capabilities.view_mode.as_ref(), Some(ViewMode::SinglePage(page)) if page.is_journal())
            }
            "normal" => {
                matches!(capabilities.view_mode.as_ref(), Some(ViewMode::SinglePage(page)) if !page.is_journal())
            }
            _ => false,
        },
        RegistryDimension::TableEditor => match value {
            "active_navigation" => capabilities.in_table_editor,
            "inactive" => !capabilities.in_table_editor,
            _ => false,
        },
        RegistryDimension::Dialog => match value {
            "delete_confirmation" => capabilities.dialog == KeymapDialog::DeleteConfirmation,
            "move_page_to_workspace" => capabilities.dialog == KeymapDialog::MovePageToWorkspace,
            _ => false,
        },
        RegistryDimension::Behavior => match value {
            "external_target_noop" => !capabilities.supports("external_actionable_target"),
            "noop_without_alert" | "noop_without_participating_git_root" => true,
            _ => false,
        },
        RegistryDimension::InputOwner => match value {
            "ordinary" => capabilities.input_owner == KeymapInputOwner::Ordinary,
            "view_search" => capabilities.input_owner == KeymapInputOwner::ViewSearch,
            _ => false,
        },
        RegistryDimension::BestEffort => true,
        RegistryDimension::Requires => unreachable!("requirements are evaluated conjunctively"),
    }
}

pub(crate) fn registry_requirement_available(
    requirement: &str,
    capabilities: &CommandListCapabilities,
) -> bool {
    match requirement {
        "actionable_target"
        | "active_search_match"
        | "character_selection"
        | "clipboard"
        | "clipboard_markdown"
        | "collapsed_block"
        | "collapsible_block"
        | "deletable_current_page"
        | "excerpt_source_block"
        | "fenced_code_block"
        | "history_back"
        | "history_forward"
        | "insertion_target"
        | "keyboard_addressable_link"
        | "link_under_cursor"
        | "multi_block_selection"
        | "numbered_list_target"
        | "page_property_source_block"
        | "pane_capable_active_target"
        | "pane_capable_link_under_cursor"
        | "pane_capable_selected_source"
        | "redo_history"
        | "reference_pane_open"
        | "select_mode_link_scope"
        | "selectable_real_block"
        | "selected_real_block"
        | "split_pane_open"
        | "structural_guards"
        | "cycle_task_status_target"
        | "start_task_tracking"
        | "pause_task_tracking"
        | "finish_task_tracking"
        | "task_source"
        | "tasks_feature_enabled"
        | "template_target"
        | "undo_history"
        | "valid_first_pipe_table" => capabilities.supports(requirement),
        indexed if indexed.starts_with("indexed_link:") => capabilities.supports(indexed),
        _ => panic!("registry declares requirement without a capability source: {requirement}"),
    }
}

fn merge_command_list_bindings(
    mut edit_commands: Vec<AggregatedCommandBinding>,
    select_commands: Vec<AggregatedCommandBinding>,
) -> Vec<AggregatedCommandBinding> {
    for select in select_commands {
        if let Some(existing) = edit_commands
            .iter_mut()
            .find(|entry| entry.action == select.action)
        {
            for key in select.keys {
                if !existing.keys.contains(&key) {
                    existing.keys.push(key);
                }
            }
        } else {
            edit_commands.push(select);
        }
    }

    edit_commands
}

/// Format link target for display
pub(crate) fn format_link_target(target: &crate::core::format::LinkTarget) -> String {
    use crate::core::format::LinkTarget;
    match target {
        LinkTarget::PageLink(page_name) => page_name.clone(),
        LinkTarget::BlockRef(block_id) => format!("(({}))", block_id),
        LinkTarget::HttpLink(url) | LinkTarget::Video(url) => url.clone(),
    }
}

/// Count total number of links in block text
pub(crate) fn count_links_in_block(
    text: &str,
    schemes: &crate::core::config::LinkSchemeTable,
) -> usize {
    use crate::core::format::{SpanStyle, parse_inline_markup};

    let spans = parse_inline_markup(text, schemes);
    spans
        .iter()
        .filter(|span| {
            matches!(
                span.style,
                SpanStyle::PageLink
                    | SpanStyle::BlockRef
                    | SpanStyle::ExternalLink
                    | SpanStyle::VideoEmbed
            )
        })
        .count()
}
