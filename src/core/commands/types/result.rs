use crate::core::commands::table_editor::TableEditorData;
use crate::core::document::{BlockId, PageKey};
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invalidation {
    /// A specific block was modified
    Block(BlockId),
    /// The viewport structure changed (split/merge/reorder)
    Viewport,
    /// Layout changed (resize/pane changes)
    Layout,
}

/// Set of invalidations produced by a command
#[derive(Debug, Clone, Default)]
pub struct InvalidationSet {
    pub invalidations: Vec<Invalidation>,
    pub affected_pages: Vec<PageKey>,
}

impl InvalidationSet {
    /// Create a new empty invalidation set
    pub fn new() -> Self {
        InvalidationSet {
            invalidations: Vec::new(),
            affected_pages: Vec::new(),
        }
    }

    /// Add an invalidation
    pub fn add(&mut self, invalidation: Invalidation) {
        self.invalidations.push(invalidation);
    }

    /// Add a block invalidation
    pub fn add_block(&mut self, block_id: BlockId) {
        self.invalidations.push(Invalidation::Block(block_id));
    }

    /// Add a viewport invalidation
    pub fn add_viewport(&mut self) {
        self.invalidations.push(Invalidation::Viewport);
    }

    /// Add a layout invalidation
    pub fn add_layout(&mut self) {
        self.invalidations.push(Invalidation::Layout);
    }

    /// Record a page whose content membership changed.
    pub fn add_page(&mut self, page_key: PageKey) {
        if !self.affected_pages.contains(&page_key) {
            self.affected_pages.push(page_key);
        }
    }

    /// Record multiple affected pages.
    pub fn extend_pages<I>(&mut self, pages: I)
    where
        I: IntoIterator<Item = PageKey>,
    {
        for page_key in pages {
            self.add_page(page_key);
        }
    }
}

/// Result of executing a command
#[derive(Debug)]
pub struct CommandResult {
    pub invalidations: InvalidationSet,
    pub success: bool,
    /// Restored scroll_top from view state (if any) - for UI to apply to viewport
    pub restored_scroll_top: Option<usize>,
    /// Parsed table-editor payload for the UI runner.
    pub table_editor_data: Option<Box<TableEditorData>>,
    /// Runtime evidence for conditionally mutating commands. `None` uses the
    /// command's conservative static classification.
    pub shared_document_mutation: Option<bool>,
    /// Language-neutral template warning kind for the picker to localise.
    pub template_outcome: Option<TemplateOutcome>,
    /// Narrow reason for a rejected operation that needs contextual UI feedback.
    pub failure_reason: Option<CommandFailureReason>,
    /// Underlying cause of a failure, for contextual error display.
    pub failure_cause: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandFailureReason {
    InvalidTaskTrackingData,
    /// The system trash move failed under `system_trash_auto`.
    DeleteTrashFailed,
    /// Removing the file failed under `hard_delete`.
    DeleteFailed,
    /// The file of a page to be moved was changed outside Sinota. The cause is
    /// the name of the page.
    MoveSourceChanged,
    /// The target of a move lies on a disconnected drive. The cause is the
    /// disconnected folder.
    MoveTargetDisconnected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateOutcome {
    UnresolvedReference,
    IneligibleActiveBlock,
    EmptyTemplate,
    InvalidPlaceholder,
}

impl CommandResult {
    /// Create a successful result with invalidations
    pub fn success(invalidations: InvalidationSet) -> Self {
        CommandResult {
            invalidations,
            success: true,
            restored_scroll_top: None,
            table_editor_data: None,
            shared_document_mutation: None,
            template_outcome: None,
            failure_reason: None,
            failure_cause: None,
        }
    }

    /// Create a successful result with invalidations and restored scroll_top
    pub fn success_with_scroll(invalidations: InvalidationSet, scroll_top: usize) -> Self {
        CommandResult {
            invalidations,
            success: true,
            restored_scroll_top: Some(scroll_top),
            table_editor_data: None,
            shared_document_mutation: None,
            template_outcome: None,
            failure_reason: None,
            failure_cause: None,
        }
    }

    /// Create a successful result carrying table-editor payload.
    pub fn success_with_table_editor_data(
        invalidations: InvalidationSet,
        table_editor_data: TableEditorData,
    ) -> Self {
        CommandResult {
            invalidations,
            success: true,
            restored_scroll_top: None,
            table_editor_data: Some(Box::new(table_editor_data)),
            shared_document_mutation: None,
            template_outcome: None,
            failure_reason: None,
            failure_cause: None,
        }
    }

    /// Create a failed result
    pub fn failure() -> Self {
        CommandResult {
            invalidations: InvalidationSet::new(),
            success: false,
            restored_scroll_top: None,
            table_editor_data: None,
            shared_document_mutation: None,
            template_outcome: None,
            failure_reason: None,
            failure_cause: None,
        }
    }

    pub fn failure_with_reason(reason: CommandFailureReason) -> Self {
        let mut result = Self::failure();
        result.failure_reason = Some(reason);
        result
    }

    /// Create a failed result carrying a reason and the underlying cause.
    pub fn failure_with_cause(reason: CommandFailureReason, cause: String) -> Self {
        let mut result = Self::failure_with_reason(reason);
        result.failure_cause = Some(cause);
        result
    }

    /// Attach explicit runtime mutation evidence to this result.
    pub fn with_shared_document_mutation(mut self, mutated: bool) -> Self {
        self.shared_document_mutation = Some(mutated);
        self
    }

    pub fn with_template_outcome(mut self, outcome: TemplateOutcome) -> Self {
        self.template_outcome = Some(outcome);
        self
    }
}

/// Default wrap width used for headless navigation tests
pub const DEFAULT_WRAP_WIDTH: usize = 80;

/// Direction of a stream boundary for lazy loading
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundaryDirection {
    /// Oldest loaded day (bottom of stream, visually)
    Oldest,
    /// Newest loaded day (top of stream, visually)
    Newest,
}
