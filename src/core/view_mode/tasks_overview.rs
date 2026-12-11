use crate::core::document::{BlockId, Document, PageKey};
use crate::core::format::{TaskPriority, TaskStatus, parse_task_metadata};
use crate::core::templates::template_name;

use super::journal_helpers::parse_journal_date;
use super::{
    TasksOverviewDateGroup, TasksOverviewGrouping, TasksOverviewOptions,
    TasksOverviewProjectionRow, TasksOverviewRow,
};

pub(crate) type CollectedTask = (
    PageKey,
    BlockId,
    TaskStatus,
    crate::core::format::ParsedTaskMetadata,
);

pub(crate) fn collect_all(
    document: &Document,
) -> Vec<(
    PageKey,
    BlockId,
    TaskStatus,
    crate::core::format::ParsedTaskMetadata,
)> {
    fn visit(
        document: &Document,
        page: &PageKey,
        id: BlockId,
        in_template: bool,
        out: &mut Vec<(
            PageKey,
            BlockId,
            TaskStatus,
            crate::core::format::ParsedTaskMetadata,
        )>,
    ) {
        let Some(block) = document.get_block(&id) else {
            return;
        };
        let in_template = in_template || template_name(&block.text_content()).is_some();
        if !in_template
            && let Some(parsed) = parse_task_metadata(&block.text.to_string())
            && matches!(
                parsed.status,
                TaskStatus::Todo | TaskStatus::Doing | TaskStatus::Done
            )
        {
            out.push((page.clone(), id, parsed.status, parsed));
        }
        for child in &block.children {
            visit(document, page, *child, in_template, out);
        }
    }
    let mut pages: Vec<_> = document.pages().map(|page| page.key.clone()).collect();
    pages.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    let mut tasks = Vec::new();
    for page_key in pages {
        if let Some(page) = document.get_page(&page_key) {
            for root in &page.root_blocks {
                visit(document, &page_key, *root, false, &mut tasks);
            }
        }
    }
    tasks
}

/// Build the date- or source-grouped cockpit projection without creating source blocks.
pub fn collect_tasks_overview_projection(
    document: &Document,
    options: TasksOverviewOptions,
) -> Vec<TasksOverviewProjectionRow> {
    collect_tasks_overview_projection_from_tasks(&collect_all(document), options)
}

pub(crate) fn collect_tasks_overview_projection_from_tasks(
    collected: &[CollectedTask],
    options: TasksOverviewOptions,
) -> Vec<TasksOverviewProjectionRow> {
    let mut tasks = collected.to_vec();
    let source_ordinals: std::collections::HashMap<BlockId, usize> = tasks
        .iter()
        .enumerate()
        .map(|(ordinal, (_, block_id, _, _))| (*block_id, ordinal))
        .collect();
    let reference_date = options
        .reference_date
        .unwrap_or_else(|| chrono::Local::now().date_naive());
    if options.grouping == TasksOverviewGrouping::SourcePage {
        let mut open: Vec<_> = tasks
            .iter()
            .filter(|(_, _, status, _)| *status != TaskStatus::Done)
            .cloned()
            .collect();
        let completed: Vec<_> = tasks
            .iter()
            .filter(|(_, _, status, _)| *status == TaskStatus::Done)
            .cloned()
            .collect();
        let mut rows = Vec::new();
        append_source_groups(&mut rows, open.drain(..));
        if options.show_completed && !completed.is_empty() {
            rows.push(TasksOverviewProjectionRow::GroupHeader(
                TasksOverviewDateGroup::Completed,
            ));
            append_tasks(&mut rows, completed);
        }
        return rows;
    }
    let mut groups: [Vec<_>; 4] = std::array::from_fn(|_| Vec::new());
    let mut completed = Vec::new();
    for task in tasks.drain(..) {
        let (page, _, status, metadata) = &task;
        if *status == TaskStatus::Done {
            completed.push(task);
            continue;
        }
        let index = match metadata.due_date {
            Some(date) if date < reference_date => 0,
            Some(date) if date == reference_date => 1,
            Some(_) => 2,
            None => 3,
        };
        let _ = page;
        groups[index].push(task);
    }
    let mut rows = Vec::new();
    for (index, group) in groups.iter_mut().enumerate() {
        if group.is_empty() {
            continue;
        }
        group.sort_by(|a, b| {
            let priority_order = || priority_rank(a.3.priority).cmp(&priority_rank(b.3.priority));
            let document_order = || source_ordinals.get(&a.1).cmp(&source_ordinals.get(&b.1));
            if index < 3 {
                a.3.due_date
                    .cmp(&b.3.due_date)
                    .then_with(priority_order)
                    .then_with(|| a.0.as_str().cmp(b.0.as_str()))
                    .then_with(document_order)
            } else {
                priority_order()
                    .then_with(|| no_date_source_order(&a.0, &b.0))
                    .then_with(document_order)
            }
        });
        rows.push(TasksOverviewProjectionRow::GroupHeader(
            [
                TasksOverviewDateGroup::Overdue,
                TasksOverviewDateGroup::Today,
                TasksOverviewDateGroup::Upcoming,
                TasksOverviewDateGroup::NoDate,
            ][index],
        ));
        append_tasks(&mut rows, group.drain(..));
    }
    if options.show_completed && !completed.is_empty() {
        rows.push(TasksOverviewProjectionRow::GroupHeader(
            TasksOverviewDateGroup::Completed,
        ));
        append_tasks(&mut rows, completed);
    }
    rows
}

/// No date source order: journal pages newest day first, then normal pages by page key.
fn no_date_source_order(a: &PageKey, b: &PageKey) -> std::cmp::Ordering {
    match (
        parse_journal_date(a.as_str()),
        parse_journal_date(b.as_str()),
    ) {
        (Some(a_date), Some(b_date)) => b_date.cmp(&a_date),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.as_str().cmp(b.as_str()),
    }
}

fn priority_rank(priority: Option<TaskPriority>) -> u8 {
    match priority {
        Some(TaskPriority::High) => 0,
        Some(TaskPriority::Normal) => 1,
        Some(TaskPriority::Low) => 2,
        None => 3,
    }
}
fn append_tasks<I>(rows: &mut Vec<TasksOverviewProjectionRow>, tasks: I)
where
    I: IntoIterator<
        Item = (
            PageKey,
            BlockId,
            TaskStatus,
            crate::core::format::ParsedTaskMetadata,
        ),
    >,
{
    rows.extend(
        tasks
            .into_iter()
            .map(|(source_page_key, source_block_id, status, metadata)| {
                TasksOverviewProjectionRow::Task {
                    source_page_key,
                    source_block_id,
                    status,
                    metadata,
                }
            }),
    );
}
fn append_source_groups<I>(rows: &mut Vec<TasksOverviewProjectionRow>, tasks: I)
where
    I: IntoIterator<
        Item = (
            PageKey,
            BlockId,
            TaskStatus,
            crate::core::format::ParsedTaskMetadata,
        ),
    >,
{
    let mut grouped: Vec<(PageKey, Vec<_>)> = Vec::new();
    let mut page_positions = std::collections::HashMap::<PageKey, usize>::new();
    for task in tasks {
        if let Some(position) = page_positions.get(&task.0).copied() {
            grouped[position].1.push(task);
        } else {
            page_positions.insert(task.0.clone(), grouped.len());
            grouped.push((task.0.clone(), vec![task]));
        }
    }
    for (page, tasks) in grouped {
        rows.push(TasksOverviewProjectionRow::SourcePageHeader {
            source_page_key: page,
        });
        append_tasks(rows, tasks);
    }
}

/// Compatibility collector for legacy render callers. The option-aware projection is
/// consumed by command/navigation callers; this adapter retains source grouping.
pub fn collect_tasks_overview_rows(document: &Document) -> Vec<TasksOverviewRow> {
    let mut tasks: Vec<_> = collect_all(document)
        .into_iter()
        .filter(|(_, _, status, _)| *status != TaskStatus::Done)
        .collect();
    let mut rows = Vec::new();
    let mut current_page: Option<PageKey> = None;
    for (source_page_key, source_block_id, status, _) in tasks.drain(..) {
        if current_page.as_ref() != Some(&source_page_key) {
            rows.push(TasksOverviewRow::SourcePageHeader {
                source_page_key: source_page_key.clone(),
            });
            current_page = Some(source_page_key.clone());
        }
        rows.push(TasksOverviewRow::TaskRow {
            source_page_key,
            source_block_id,
            status,
        });
    }
    rows
}

pub fn count_tasks_overview_statuses(rows: &[TasksOverviewRow]) -> (usize, usize) {
    let mut todo_count = 0;
    let mut doing_count = 0;
    for row in rows {
        match row.status() {
            Some(TaskStatus::Todo) => todo_count += 1,
            Some(TaskStatus::Doing) => doing_count += 1,
            _ => {}
        }
    }
    (todo_count, doing_count)
}
fn first_selectable_task_block(rows: &[TasksOverviewRow]) -> Option<BlockId> {
    rows.iter().find_map(TasksOverviewRow::source_block_id)
}
pub fn tasks_overview_task_position(
    rows: &[TasksOverviewRow],
    selected_block: Option<BlockId>,
) -> Option<usize> {
    let selected_block = selected_block?;
    rows.iter()
        .filter_map(TasksOverviewRow::source_block_id)
        .position(|block_id| block_id == selected_block)
}
pub fn tasks_overview_block_at_position(
    rows: &[TasksOverviewRow],
    task_position: usize,
) -> Option<BlockId> {
    rows.iter()
        .filter_map(TasksOverviewRow::source_block_id)
        .nth(task_position)
}
pub fn remap_tasks_overview_selection(
    previous_selected: Option<BlockId>,
    previous_rows: &[TasksOverviewRow],
    next_rows: &[TasksOverviewRow],
) -> Option<BlockId> {
    let Some(selected_block_id) = previous_selected else {
        return first_selectable_task_block(next_rows);
    };
    if next_rows
        .iter()
        .any(|row| row.source_block_id() == Some(selected_block_id))
    {
        return Some(selected_block_id);
    }
    let Some(task_position) = tasks_overview_task_position(previous_rows, Some(selected_block_id))
    else {
        return first_selectable_task_block(next_rows);
    };
    tasks_overview_block_at_position(next_rows, task_position).or_else(|| {
        next_rows
            .iter()
            .filter_map(TasksOverviewRow::source_block_id)
            .next_back()
    })
}
