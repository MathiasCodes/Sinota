use crate::core::document::BlockId;
use std::path::PathBuf;
/// Commands that can be executed on the document
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    // Text editing
    InsertText {
        text: String,
    },
    DeleteBackward,
    DeleteForward,
    DeleteWordBackward,
    DeleteWordForward,
    InsertPageLink {
        title: String,
    },
    InsertTagAutocomplete {
        tag: String,
    },
    InsertPropertyAutocomplete {
        replacement: String,
    },
    InsertContentBlockKeyAutocomplete {
        replacement: String,
    },

    // Block operations
    SplitBlock,
    CycleTaskStatus,
    StartTaskTracking,
    PauseTaskTracking,
    FinishTaskTracking,
    SetTaskDue {
        source_page: crate::core::document::PageKey,
        source_block: BlockId,
        due_date: Option<chrono::NaiveDate>,
        original_text: String,
    },
    SetTaskPriority {
        source_page: crate::core::document::PageKey,
        source_block: BlockId,
        priority: crate::core::format::TaskPriority,
        original_text: String,
    },
    MergeWithPrevious,

    // Tree operations
    Indent,
    Outdent,

    // Navigation
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    MoveWordLeft,
    MoveWordRight,
    Home,
    End,
    DocumentHome,
    DocumentEnd,
    /// Navigate to page properties (create empty property if missing)
    GoToPageProperty,

    // Journal
    OpenTodayJournal,
    /// Open a specific journal date (YYYY-MM-DD)
    OpenJournalDate {
        date: chrono::NaiveDate,
    },
    OpenPreviousDay,
    OpenNextDay,
    /// Toggle between SinglePage and JournalStream view modes
    ToggleJournalStream,
    /// Open Journal Stream at specific date (v1.1)
    /// Switches to Journal Stream mode if not already there
    /// Scrolls to journal page for the given date
    /// Sets cursor to first block of that date's page
    /// Used by QuickOpen when selecting journal page results
    OpenJournalAtDate {
        date: chrono::NaiveDate,
    },
    /// Jump to first block of previous day in journal stream
    JumpToPreviousDay,
    /// Jump to first block of next day in journal stream
    JumpToNextDay,
    /// Jump to specific date in journal stream
    JumpToJournalDate {
        date: chrono::NaiveDate,
    },
    /// Extend stream upward (load older days)
    ExtendStreamUpward,
    /// Extend stream downward (load newer days)
    ExtendStreamDownward,
    /// Jump to today's journal, first block, and enter Edit mode (v0.6)
    JumpToTodayAndEdit,

    // Page navigation / quick open
    OpenPageByName {
        query: String,
    },
    /// Resolve a page query and open its target in the inactive reference pane.
    OpenPageByNameInReferencePane {
        query: String,
        mount_alias: Option<String>,
    },
    /// Open the effective global config.toml in an external editor
    OpenConfigFile,
    /// Open virtual Tasks Overview page
    OpenTasksOverview,
    OpenTaskDueDialog,
    OpenTaskPriorityDialog,
    ToggleTasksOverviewGrouping,
    ToggleTasksOverviewCompleted,
    /// Open a Block Excerpt view focused on the currently selected/cursor block.
    /// Only available in SinglePage view (spec §3.3, BEV-3).
    OpenBlockExcerpt,
    /// Open the modal table editor for the selected block's first Markdown table.
    OpenTableEditor {
        available_width: u16,
    },
    /// Move the table-editor cursor one cell up.
    TableMoveCursorUp,
    /// Move the table-editor cursor one cell down.
    TableMoveCursorDown,
    /// Move the table-editor cursor one cell left.
    TableMoveCursorLeft,
    /// Move the table-editor cursor one cell right.
    TableMoveCursorRight,
    /// Advance to the next table-editor cell.
    TableNextCell,
    /// Move to the previous table-editor cell.
    TablePrevCell,
    /// Enter inline cell editing for the active table-editor cell.
    TableEnterCellEdit,
    /// Save and close the table editor dialog.
    TableCloseEditor,
    /// Insert an empty row below the active row.
    TableInsertRowBelow,
    /// Insert an empty row above the active row.
    TableInsertRowAbove,
    /// Insert an empty column to the right of the active column.
    TableInsertColRight,
    /// Insert an empty column to the left of the active column.
    TableInsertColLeft,
    /// Delete the active row if guards allow it.
    TableDeleteRow,
    /// Delete the active column if guards allow it.
    TableDeleteCol,
    /// Move the active row upward.
    TableMoveRowUp,
    /// Move the active row downward.
    TableMoveRowDown,
    /// Move the active column left.
    TableMoveColLeft,
    /// Move the active column right.
    TableMoveColRight,
    /// Cycle the active column alignment.
    TableCycleAlignment,
    /// Replace a selected block's table segment with edited Markdown.
    ConfirmTableEdit {
        block_id: BlockId,
        byte_range: std::ops::Range<usize>,
        new_table_markdown: String,
    },
    // Page lifecycle (Initiative 56)
    OpenRenamePageDialog,
    ConfirmRenamePage {
        new_name: String,
    },
    OpenDeletePageDialog,
    ConfirmDeletePage,
    OpenMovePageToWorkspaceDialog,
    MovePageToWorkspaceSelectAllLinkedPages,
    MovePageToWorkspaceDeselectAllLinkedPages,
    ConfirmMovePageToWorkspace {
        target_workspace_path: PathBuf,
        target_workspace_creation_confirmed: bool,
        keep_placeholder_page: bool,
        linked_page_keys: Vec<crate::core::document::PageKey>,
        placeholder_text: Option<String>,
    },
    /// Open a page and jump to a specific block (QuickOpen content search)
    OpenPageAndJumpToBlock {
        page_key: crate::core::document::PageKey,
        block_id: BlockId,
    },

    // Workspace
    SwitchWorkspace,

    // History
    Undo,
    Redo,

    // Selection / mode
    EnterSelectionMode,
    EnterEditFromSelection,
    /// In TasksOverview: open selected source block in Edit mode
    OpenTaskSourceFromSelection,
    ClearSelection,
    SelectNextBlock,
    SelectPrevBlock,
    SelectPageUp,
    SelectPageDown,
    MoveSelectionUp,
    MoveSelectionDown,
    DeleteSelectionSubtree,
    ToggleBlockCollapse,
    /// Collapse selected block (no-op if already collapsed or leaf)
    CollapseBlock,
    /// Expand selected block (no-op if already expanded or leaf)
    ExpandBlock,
    /// Switch the numbering of the list of the edited or selected blocks
    ToggleNumberedList,

    // Character-wise selection (v0.5, Initiative 32)
    /// Extend character selection left by one grapheme (Shift+←)
    ExtendSelectionLeft,
    /// Extend character selection right by one grapheme (Shift+→)
    ExtendSelectionRight,
    /// Extend character selection up by one visual line (Shift+↑)
    ExtendSelectionUp,
    /// Extend character selection down by one visual line (Shift+↓)
    ExtendSelectionDown,
    /// Extend character selection to line start (Shift+Home)
    ExtendSelectionHome,
    /// Extend character selection to line end (Shift+End)
    ExtendSelectionEnd,
    /// Extend character selection left by one word (Shift+Ctrl+←)
    ExtendSelectionWordLeft,
    /// Extend character selection right by one word (Shift+Ctrl+→)
    ExtendSelectionWordRight,
    /// Delete selected characters (Delete or Backspace with active selection)
    DeleteSelection,
    /// Replace selected characters with new text (typing with active selection)
    ReplaceSelection {
        text: String,
    },
    /// Extend multi-block selection upward (Shift+↑ in Select mode)
    ExtendBlockSelectionUp,
    /// Extend multi-block selection downward (Shift+↓ in Select mode)
    ExtendBlockSelectionDown,
    /// Delete all blocks in multi-block selection (Delete/Backspace in Select mode)
    DeleteMultiBlockSelection,
    /// Indent all blocks in multi-block selection (Tab in Select mode)
    IndentMultiBlockSelection,
    /// Outdent all blocks in multi-block selection (Shift+Tab in Select mode)
    OutdentMultiBlockSelection,

    // Clipboard (Initiative 33)
    /// Copy selected text in Edit mode
    CopySelection,
    /// Cut selected text in Edit mode (copy + delete)
    CutSelection,
    /// Paste clipboard text in Edit mode
    PasteFromClipboard,
    /// Copy the fenced code snippet at the current Edit-mode cursor
    CopyCodeBlockToClipboard,
    /// Copy selected blocks in Select mode
    CopyBlockSelection,
    /// Cut selected blocks in Select mode (copy + delete)
    CutBlockSelection,
    /// Paste clipboard blocks in Select mode
    PasteBlocksFromClipboard,
    /// Insert a freshly resolved template reference as one structural transaction.
    ApplyTemplate {
        template: crate::core::templates::TemplateReference,
    },

    // Block reference
    /// Copy block reference to clipboard (promotes ID to permanent)
    CopyBlockReference,

    // Link navigation
    /// Resolve and open the actionable target under the Edit cursor.
    OpenActionableTarget,
    /// Resolve and open a pane-capable target in the inactive pane.
    OpenActionableTargetInReferencePane,
    /// Follow link under cursor (page link, block ref, or HTTP link)
    FollowLink,
    /// Open the page or block link under the cursor in the inactive reference pane.
    FollowLinkInReferencePane,
    /// Open first link in selected block (Select mode only)
    OpenFirstLink,
    /// Open indexed link in selected block (Select mode only, index 0..=9)
    OpenLinkAtIndex {
        index: usize,
    },
    /// Dismiss active warning/error alerts (global no-op if none)
    DismissAlerts,
    /// Open the current-page search field (SinglePage only)
    OpenPageSearch,
    /// Jump to the next current-page search match
    FindNextMatch,
    /// Jump to the previous current-page search match
    FindPreviousMatch,

    // Navigation history (Initiative 36)
    /// Navigate back to previous view target
    NavigateBack,
    /// Navigate forward to next view target (after navigating back)
    NavigateForward,

    // Split View / Reference Pane (Initiative 165)
    /// Show the active pane's current target in the reference pane.
    OpenCurrentTargetInReferencePane,
    /// Open an explicitly selected target in the reference pane.
    OpenInReferencePane {
        target: crate::core::view_state::ViewTarget,
    },
    /// Open the source or virtual target selected by the active view in the reference pane.
    OpenSelectedSourceInReferencePane,
    /// Close the reference pane and retain the active pane as the primary view.
    CloseReferencePane,
    /// Switch the active pane without changing either pane target or history.
    FocusOtherPane,
    /// Scroll the inactive reference pane toward older content without activating it.
    ScrollReferencePaneUp,
    /// Scroll the inactive reference pane toward newer content without activating it.
    ScrollReferencePaneDown,

    // Mouse commands (Initiative 31)
    /// Position cursor or select block at click position
    /// The screen → document mapping is performed in the UI layer before dispatching this command
    ClickToPosition {
        block_id: crate::core::document::BlockId,
        char_offset: usize,
    },

    // Git commands (Initiative 48)
    /// Commit all changes and push to remote (Selection mode only)
    GitCommit,
    /// Pull with rebase (Selection mode only)
    GitPullRebase,
    /// Fetch from remote (Selection mode only)
    GitFetch,
}

impl Command {
    /// Whether this command can change the shared workspace document.
    ///
    /// Runtime cache/search reconciliation and core pane-reference normalization
    /// must use this one classification so structural mutations cannot refresh
    /// one pane while leaving another pane's block references stale.
    pub(crate) fn mutates_shared_document(&self) -> bool {
        matches!(
            self,
            Command::InsertText { .. }
                | Command::InsertPageLink { .. }
                | Command::InsertTagAutocomplete { .. }
                | Command::InsertPropertyAutocomplete { .. }
                | Command::InsertContentBlockKeyAutocomplete { .. }
                | Command::CopyBlockReference
                | Command::DeleteBackward
                | Command::DeleteForward
                | Command::DeleteWordBackward
                | Command::DeleteWordForward
                | Command::SplitBlock
                | Command::CycleTaskStatus
                | Command::StartTaskTracking
                | Command::PauseTaskTracking
                | Command::FinishTaskTracking
                | Command::SetTaskDue { .. }
                | Command::SetTaskPriority { .. }
                | Command::MergeWithPrevious
                | Command::Indent
                | Command::Outdent
                | Command::DeleteSelectionSubtree
                | Command::DeleteSelection
                | Command::ReplaceSelection { .. }
                | Command::DeleteMultiBlockSelection
                | Command::CutSelection
                | Command::CutBlockSelection
                | Command::MoveSelectionUp
                | Command::MoveSelectionDown
                | Command::IndentMultiBlockSelection
                | Command::OutdentMultiBlockSelection
                | Command::PasteFromClipboard
                | Command::PasteBlocksFromClipboard
                | Command::ApplyTemplate { .. }
                | Command::ConfirmTableEdit { .. }
                // These navigation commands may materialize a page or root/property
                // block as part of their documented route.
                | Command::GoToPageProperty
                | Command::OpenPageByName { .. }
                | Command::OpenPageByNameInReferencePane { .. }
                // Page links can materialize a missing page/root block on either
                // active-pane or explicit-reference navigation paths.
                | Command::FollowLink
                | Command::FollowLinkInReferencePane
                | Command::OpenActionableTarget
                | Command::OpenActionableTargetInReferencePane
                | Command::OpenFirstLink
                | Command::OpenLinkAtIndex { .. }
                // Content-search navigation can expand collapsed ancestors.
                | Command::OpenPageAndJumpToBlock { .. }
                // Selection/source and direct mouse routes can reveal a child by
                // expanding collapsed ancestors.
                | Command::EnterEditFromSelection
                | Command::ClickToPosition { .. }
                | Command::OpenTodayJournal
                | Command::OpenJournalDate { .. }
                | Command::OpenPreviousDay
                | Command::OpenNextDay
                | Command::ToggleJournalStream
                | Command::OpenJournalAtDate { .. }
                | Command::JumpToJournalDate { .. }
                | Command::JumpToTodayAndEdit
                | Command::ToggleBlockCollapse
                | Command::CollapseBlock
                | Command::ExpandBlock
                | Command::ToggleNumberedList
                | Command::ConfirmRenamePage { .. }
                | Command::ConfirmDeletePage
                | Command::ConfirmMovePageToWorkspace { .. }
                | Command::Undo
                | Command::Redo
        )
    }
}
