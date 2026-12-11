use crate::core::format::TaskPriority;

#[derive(Debug, Clone)]
pub struct TaskPriorityDialogState {
    pub source_page: crate::core::document::PageKey,
    pub source_block: crate::core::document::BlockId,
    pub original_text: String,
    pub task_label: String,
    pub original_priority: TaskPriority,
    pub selected_index: usize,
}

impl TaskPriorityDialogState {
    pub fn selected_priority(&self) -> TaskPriority {
        match self.selected_index {
            0 => TaskPriority::High,
            1 => TaskPriority::Normal,
            _ => TaskPriority::Low,
        }
    }

    pub fn move_up(&mut self) {
        self.selected_index = self.selected_index.saturating_sub(1);
    }

    pub fn move_down(&mut self) {
        self.selected_index = (self.selected_index + 1).min(2);
    }
}
