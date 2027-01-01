use super::*;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use crate::core::commands::Command;
use crate::core::config::AppConfig;
use crate::core::document::{Block, PageKey};
use crate::core::index::LinkIndex;
use crate::core::view_state::ViewTarget;
use crate::ui::autocomplete::PageLinkAutocompleteUiState;
use crate::ui::input::{NormalizedKey, NormalizedKeyCode, NormalizedModifiers};
use crate::ui::page_lifecycle_dialog::{
    DeletePageDialogState, MovePageToWorkspaceDialogState, RenamePageDialogState,
};

pub(crate) fn assert_split_render_contains(
    executor: &mut CommandExecutor,
    runtime: &mut AppRuntimeState,
    index: &Rc<RefCell<LinkIndex>>,
    needle: &str,
    reference_needle: &str,
) -> Vec<String> {
    use crate::ui::inline_images::{
        InlineImageBgLoader, InlineImageProtocolCache, InlineImageRenderMachine,
    };
    let config = AppConfig::default();
    let workspace = tempfile::tempdir().unwrap();
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 24)).unwrap();
    let mut protocol_cache = InlineImageProtocolCache::new();
    let mut bg_loader = InlineImageBgLoader::new();
    let mut image_commands = Vec::new();
    let mut quick_open = QuickOpenState::default();
    let mut command_list = crate::ui::command_list::CommandListState::default();
    crate::app::runtime::render_cycle::process_render_cycle(
        &mut terminal,
        crate::app::runtime::render_cycle::RenderCycleContext {
            config: &config,
            workspace_dir: workspace.path(),
            current_wrap_width: 120,
            inline_image_machine: &InlineImageRenderMachine::Disabled,
            inline_image_protocol_cache: &mut protocol_cache,
            inline_image_bg_loader: &mut bg_loader,
            last_inline_image_commands: &mut image_commands,
            link_index: index,
            executor,
            runtime_state: runtime,
            keymap: &crate::ui::tui::Keymap::arrow_first(),
            quick_open: &mut quick_open,
            command_list: &mut command_list,
            table_editor: None,
            workspace_switcher: &crate::ui::workspace_switcher::WorkspaceSwitcherState::new(),
            rename_page_dialog: &RenamePageDialogState::new(),
            delete_page_dialog: &DeletePageDialogState::new(),
            move_page_dialog: &MovePageToWorkspaceDialogState::new(),
            autocomplete_ui: &PageLinkAutocompleteUiState::new(),
            git_worker: None,
        },
    )
    .unwrap();
    let buffer = terminal.backend().buffer();
    let (left, _, right) = crate::app::runtime::render_cycle::split_view_layout(
        ratatui::layout::Rect::new(0, 1, 120, 21),
    )
    .unwrap();
    let mut primary_lines = Vec::new();
    for (pane_index, (pane, needle)) in [(left, needle), (right, reference_needle)]
        .into_iter()
        .enumerate()
    {
        let lines = (pane.y..pane.y + pane.height)
            .map(|y| {
                (pane.x..pane.x + pane.width)
                    .map(|x| buffer.cell((x, y)).unwrap().symbol().to_string())
                    .collect::<String>()
            })
            .collect::<Vec<_>>();
        assert!(
            lines.iter().any(|line| line.contains(needle)),
            "{needle:?} missing from pane {pane:?}: {lines:?}"
        );
        if pane_index == 0 {
            primary_lines = lines;
        }
    }
    primary_lines
}

fn navigate_back_through_ui(
    executor: &mut CommandExecutor,
    runtime: &mut AppRuntimeState,
    workspace: &Path,
) {
    let config = AppConfig::load_from_path(Path::new(
        "/tmp/sinota-test-tag-autocomplete-nonexistent-config.toml",
    ));
    let mut quick_open = QuickOpenState::new(20);
    let mut rename = RenamePageDialogState::new();
    let mut delete = DeletePageDialogState::new();
    let mut move_page = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;
    let mut keymap = crate::ui::tui::Keymap::arrow_first();
    let mut command_list = crate::ui::command_list::CommandListState::new();
    let mut switcher = crate::ui::workspace_switcher::WorkspaceSwitcherState::new();
    super::super::commands::dispatch_key_action(
        crate::ui::tui::KeyAction::Command(Command::NavigateBack),
        &mut keymap,
        executor,
        runtime,
        &mut quick_open,
        &mut command_list,
        &mut switcher,
        &mut rename,
        &mut delete,
        &mut move_page,
        &[],
        workspace,
        &config,
        None,
        40,
        &mut should_render,
    );
    assert!(should_render);
}

fn stale_scroll_quick_open_setup() -> (
    CommandExecutor,
    AppRuntimeState,
    Rc<RefCell<LinkIndex>>,
    tempfile::TempDir,
    QuickOpenState,
) {
    let (mut executor, mut runtime, index) = test_runtime_state_and_executor();
    let workspace = tempfile::tempdir().unwrap();
    for name in ["Alpha", "Beta"] {
        let key = PageKey::from_name(name);
        executor.document.get_or_create_page(name.to_string());
        let block = Block::with_text(name);
        let id = block.id;
        executor.document.insert_block(block);
        executor.document.add_root_block_to_page(&key, id);
    }
    index.borrow_mut().rebuild_from_document(&executor.document);
    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "Alpha".into()
            })
            .success
    );
    executor.save_current_view_state(3);
    runtime.viewport.set_scroll_offset(17);
    let mut picker = QuickOpenState::new(20);
    picker.open(&executor.document);
    (executor, runtime, index, workspace, picker)
}

/// Acceptance criterion TQ8 (`spec/190-typographic-quotes.md` §6).
#[test]
fn tq8_quick_open_types_straight_quotes_with_smart_quotes_enabled() {
    let (mut executor, mut runtime, index, workspace, mut picker) = stale_scroll_quick_open_setup();
    executor.set_smart_quotes(crate::core::config::SmartQuotes::De);

    // Quotes at an opening position and after a letter.
    for ch in ['"', '\'', 'a', '"', '\''] {
        assert!(dispatch_quick_open_key_event(
            &NormalizedKey::bare(NormalizedKeyCode::Char(ch)),
            &mut executor,
            &mut runtime,
            &index,
            &mut picker,
            workspace.path()
        ));
    }

    assert_eq!(picker.input(), "\"'a\"'");
}

#[test]
fn quick_open_page_back_uses_last_visible_scroll_not_stored_scroll() {
    let (mut executor, mut runtime, index, workspace, mut picker) = stale_scroll_quick_open_setup();
    picker.set_input_with_index("Beta".into(), &executor.document, Some(&index.borrow()));
    assert!(matches!(
        picker.selected_result(),
        Some(QuickOpenResult::Page { .. })
    ));
    assert!(dispatch_quick_open_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &index,
        &mut picker,
        workspace.path()
    ));
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::SinglePage(PageKey::from_name("Beta"))
    );
    navigate_back_through_ui(&mut executor, &mut runtime, workspace.path());
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::SinglePage(PageKey::from_name("Alpha"))
    );
    assert_eq!(runtime.viewport.scroll_offset(), 17);
    assert!(executor.navigation_history.can_go_back()); // Alpha was opened from the default page.
    assert!(executor.navigation_history.can_go_forward());
}

#[test]
fn quick_open_recent_virtual_back_uses_last_visible_scroll_not_stored_scroll() {
    let (mut executor, mut runtime, index, workspace, mut picker) = stale_scroll_quick_open_setup();
    picker.set_recent_targets(vec![RecentTarget::PropertyKeyTarget {
        property_key: "status".into(),
    }]);
    picker.open(&executor.document);
    assert!(matches!(
        picker.selected_result(),
        Some(QuickOpenResult::RecentTarget { .. })
    ));
    assert!(dispatch_quick_open_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &index,
        &mut picker,
        workspace.path()
    ));
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::PropertyKeyTarget("status".into())
    );
    navigate_back_through_ui(&mut executor, &mut runtime, workspace.path());
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::SinglePage(PageKey::from_name("Alpha"))
    );
    assert_eq!(runtime.viewport.scroll_offset(), 17);
    assert!(executor.navigation_history.can_go_back()); // Alpha was opened from the default page.
    assert!(executor.navigation_history.can_go_forward());
}

#[test]
fn quick_open_recent_target_activation_preserves_inactive_pane_runtime_state() {
    let (mut executor, mut runtime, index, workspace, mut picker) = stale_scroll_quick_open_setup();
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    let alpha = PageKey::from_name("Alpha");
    let beta = PageKey::from_name("Beta");
    let alpha_block = executor.document.get_page(&alpha).unwrap().root_blocks[0];
    let reference_before = executor.pane_state.reference().unwrap().clone();
    let mut reference_scrolled = reference_before.clone();
    reference_scrolled.state.scroll_top = 29;
    assert!(executor.pane_state.set_pane(
        crate::core::view_state::PaneId::Reference,
        reference_scrolled
    ));
    assert!(runtime.page_search.open(&mut executor));
    assert!(runtime.page_search.insert_char('a', &mut executor));
    assert!(
        runtime
            .reference_pane_render
            .page_search
            .open(&mut executor)
    );
    assert!(
        runtime
            .reference_pane_render
            .page_search
            .insert_char('l', &mut executor)
    );
    runtime.viewport.set_focus(alpha_block);
    runtime
        .viewport
        .cache_neighborhood(&alpha, vec![alpha_block]);
    runtime
        .reference_pane_render
        .viewport
        .set_focus(alpha_block);
    runtime
        .reference_pane_render
        .viewport
        .cache_neighborhood(&alpha, vec![alpha_block]);
    seed_inactive_prepared_rows(&executor, &mut runtime);
    assert!(
        runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert!(runtime.reference_pane_render.prepared_rows_key.is_some());
    let reference_search_count = runtime.reference_pane_render.page_search.match_count();
    let active_search_count = runtime.page_search.match_count();
    let active_history_before = executor.navigation_history.clone();

    picker.record_recent_target(RecentTarget::Page {
        page_key: beta.clone(),
    });
    picker.open(&executor.document);
    assert!(matches!(
        picker.selected_result(),
        Some(QuickOpenResult::RecentTarget { .. })
    ));
    open_selected_quick_open(
        &mut executor,
        &mut runtime,
        &index,
        &mut picker,
        workspace.path(),
    );
    assert_eq!(executor.current_view_target(), ViewTarget::SinglePage(beta));
    assert_ne!(executor.navigation_history, active_history_before);
    assert_eq!(runtime.page_search.query(), "a");
    assert_eq!(runtime.page_search.match_count(), active_search_count);
    assert_eq!(runtime.reference_pane_render.page_search.query(), "l");
    assert_eq!(
        runtime.reference_pane_render.page_search.match_count(),
        reference_search_count
    );
    assert!(
        runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert!(runtime.reference_pane_render.prepared_rows_key.is_some());
    let reference_after = executor.pane_state.reference().unwrap();
    assert_eq!(reference_after.target, reference_before.target);
    assert_eq!(reference_after.state.scroll_top, 29);
    assert_eq!(
        reference_after.navigation_history,
        reference_before.navigation_history
    );
}

fn open_selected_quick_open(
    executor: &mut CommandExecutor,
    runtime: &mut AppRuntimeState,
    index: &Rc<RefCell<LinkIndex>>,
    picker: &mut QuickOpenState,
    workspace: &Path,
) {
    assert!(picker.is_open());
    assert!(dispatch_quick_open_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        executor,
        runtime,
        index,
        picker,
        workspace,
    ));
    assert!(!picker.is_open());
}

fn seed_inactive_prepared_rows(executor: &CommandExecutor, runtime: &mut AppRuntimeState) {
    use crate::app::runtime::state::{PreparedRowsInputs, PreparedRowsKey};

    runtime.reference_pane_render.prepared_rows_key =
        Some(PreparedRowsKey::from_inputs(PreparedRowsInputs {
            view_target: executor.pane_state.reference().unwrap().target.clone(),
            view_mode: executor.view_mode.clone(),
            editor_mode: executor.editor_mode().clone(),
            stream_cursor_context: executor.stream_cursor_context().clone(),
            single_page_cursor_context: executor.single_page_cursor_context(),
            property_browse_row_position: None,
            namespace_tag_row_position: None,
            page_search: &runtime.reference_pane_render.page_search,
            viewport_area: runtime.reference_pane_render.last_viewport_area,
            source_reveal_block: None,
            source_reveal_applied: false,
            inline_image_machine: crate::ui::inline_images::InlineImageMachineKind::Disabled,
            inline_image_cell_size: None,
            inline_image_dimensions: &runtime.inline_image_dimension_cache,
        }));
}

fn seed_active_prepared_rows(executor: &CommandExecutor, runtime: &mut AppRuntimeState) {
    use crate::app::runtime::state::{PreparedRowsInputs, PreparedRowsKey};

    runtime.prepared_rows_key = Some(PreparedRowsKey::from_inputs(PreparedRowsInputs {
        view_target: executor.current_view_target(),
        view_mode: executor.view_mode.clone(),
        editor_mode: executor.editor_mode().clone(),
        stream_cursor_context: executor.stream_cursor_context().clone(),
        single_page_cursor_context: executor.single_page_cursor_context(),
        property_browse_row_position: None,
        namespace_tag_row_position: None,
        page_search: &runtime.page_search,
        viewport_area: runtime.last_viewport_area,
        source_reveal_block: None,
        source_reveal_applied: false,
        inline_image_machine: crate::ui::inline_images::InlineImageMachineKind::Disabled,
        inline_image_cell_size: None,
        inline_image_dimensions: &runtime.inline_image_dimension_cache,
    }));
}

#[test]
fn quick_open_tag_and_page_tag_rows_keep_distinct_virtual_targets() {
    let (mut executor, mut runtime, index, workspace, mut picker) = stale_scroll_quick_open_setup();
    let alpha = PageKey::from_name("Alpha");
    let tag_block = Block::with_text("#meeting");
    let tag_id = tag_block.id;
    executor.document.insert_block(tag_block);
    executor.document.add_root_block_to_page(&alpha, tag_id);
    executor
        .document
        .add_property_block(&alpha, "tags:: Meeting");
    index.borrow_mut().rebuild_from_document(&executor.document);
    picker.set_input_with_index("meeting".into(), &executor.document, Some(&index.borrow()));
    picker.selected = picker
        .results
        .iter()
        .position(|row| matches!(row, QuickOpenResult::Tag { .. }))
        .expect("inline tag row");
    open_selected_quick_open(
        &mut executor,
        &mut runtime,
        &index,
        &mut picker,
        workspace.path(),
    );
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::TagTarget("meeting".into())
    );
    assert_eq!(
        picker.recent_targets().first(),
        Some(&RecentTarget::TagTarget {
            tag_key: "meeting".into()
        })
    );
    assert!(
        executor
            .document
            .get_page(&PageKey::from_name("tag:meeting"))
            .is_none()
    );

    picker.open(&executor.document);
    picker.set_input_with_index("meeting".into(), &executor.document, Some(&index.borrow()));
    picker.selected = picker
        .results
        .iter()
        .position(|row| matches!(row, QuickOpenResult::PageTagValue { .. }))
        .expect("page tag row");
    open_selected_quick_open(
        &mut executor,
        &mut runtime,
        &index,
        &mut picker,
        workspace.path(),
    );
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::PropertyValueTarget {
            property_key: "tags".into(),
            property_value: "meeting".into()
        }
    );
    assert_eq!(
        picker.recent_targets().first(),
        Some(&RecentTarget::PropertyValueTarget {
            property_key: "tags".into(),
            property_value: "meeting".into()
        })
    );
    assert!(
        executor
            .document
            .get_page(&PageKey::from_name("property:tags/meeting"))
            .is_none()
    );
}

#[test]
fn quick_open_pinned_recent_page_and_same_target_keep_history_local() {
    let (mut executor, mut runtime, index, workspace, mut picker) = stale_scroll_quick_open_setup();
    let beta = PageKey::from_name("Beta");
    assert!(picker.pin_page(beta.clone()));
    picker.open(&executor.document);
    assert!(matches!(
        picker.selected_result(),
        Some(QuickOpenResult::PinnedPage { .. })
    ));
    open_selected_quick_open(
        &mut executor,
        &mut runtime,
        &index,
        &mut picker,
        workspace.path(),
    );
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::SinglePage(beta.clone())
    );
    assert_eq!(
        picker.recent_targets().first(),
        Some(&RecentTarget::Page {
            page_key: beta.clone()
        })
    );
    navigate_back_through_ui(&mut executor, &mut runtime, workspace.path());
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::SinglePage(PageKey::from_name("Alpha"))
    );
    assert!(picker.unpin_page(&beta));
    picker.open(&executor.document);
    assert!(matches!(
        picker.selected_result(),
        Some(QuickOpenResult::RecentTarget { .. })
    ));
    open_selected_quick_open(
        &mut executor,
        &mut runtime,
        &index,
        &mut picker,
        workspace.path(),
    );
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::SinglePage(beta.clone())
    );
    assert_eq!(picker.recent_targets().len(), 1);
    assert!(!executor.navigation_history.can_go_forward());
    let history = executor.navigation_history.clone();
    picker.open(&executor.document);
    open_selected_quick_open(
        &mut executor,
        &mut runtime,
        &index,
        &mut picker,
        workspace.path(),
    );
    assert_eq!(executor.current_view_target(), ViewTarget::SinglePage(beta));
    assert_eq!(executor.navigation_history, history);
}

#[test]
fn quick_open_existing_page_and_virtual_rows_preserve_inactive_pane() {
    for family in ["page", "tag", "property-key", "property-value", "page-tag"] {
        let (mut executor, mut runtime, index, workspace, mut picker) =
            stale_scroll_quick_open_setup();
        let alpha = PageKey::from_name("Alpha");
        let first = executor.document.get_page(&alpha).unwrap().root_blocks[0];
        let tagged = Block::with_text("#meeting");
        let tagged_id = tagged.id;
        executor.document.insert_block(tagged);
        executor.document.add_root_block_to_page(&alpha, tagged_id);
        executor
            .document
            .add_property_block(&alpha, "status:: Open");
        executor
            .document
            .add_property_block(&alpha, "tags:: Meeting");
        index.borrow_mut().rebuild_from_document(&executor.document);
        assert!(
            executor
                .execute(Command::OpenCurrentTargetInReferencePane)
                .success
        );
        let reference = executor.pane_state.reference().unwrap().clone();
        let mut scrolled_reference = reference.clone();
        scrolled_reference.state.scroll_top = 29;
        assert!(executor.pane_state.set_pane(
            crate::core::view_state::PaneId::Reference,
            scrolled_reference
        ));
        assert!(
            runtime
                .reference_pane_render
                .page_search
                .open(&mut executor)
        );
        assert!(
            runtime
                .reference_pane_render
                .page_search
                .insert_char('A', &mut executor)
        );
        runtime.reference_pane_render.viewport.set_focus(first);
        runtime
            .reference_pane_render
            .viewport
            .cache_neighborhood(&alpha, vec![first]);
        seed_inactive_prepared_rows(&executor, &mut runtime);
        assert!(
            runtime
                .reference_pane_render
                .viewport
                .has_cached_neighborhood(),
            "{family}"
        );
        assert!(
            runtime.reference_pane_render.prepared_rows_key.is_some(),
            "{family}"
        );
        let search_count = runtime.reference_pane_render.page_search.match_count();
        let (query, target) = match family {
            "page" => ("Beta", ViewTarget::SinglePage(PageKey::from_name("Beta"))),
            "tag" => ("meeting", ViewTarget::TagTarget("meeting".into())),
            "property-key" => (
                "property:status",
                ViewTarget::PropertyKeyTarget("status".into()),
            ),
            "property-value" => (
                "property:status/op",
                ViewTarget::PropertyValueTarget {
                    property_key: "status".into(),
                    property_value: "open".into(),
                },
            ),
            _ => (
                "meeting",
                ViewTarget::PropertyValueTarget {
                    property_key: "tags".into(),
                    property_value: "meeting".into(),
                },
            ),
        };
        picker.set_input_with_index(query.into(), &executor.document, Some(&index.borrow()));
        picker.selected = picker.results.iter().position(|row| match family {
            "page" => matches!(row, QuickOpenResult::Page { page_key, .. } if page_key == &PageKey::from_name("Beta")),
            "tag" => matches!(row, QuickOpenResult::Tag { .. }),
            "property-key" => matches!(row, QuickOpenResult::PropertyKey { .. }),
            "property-value" => matches!(row, QuickOpenResult::PropertyValue { .. }),
            _ => matches!(row, QuickOpenResult::PageTagValue { .. }),
        }).expect("matching non-empty picker row");
        open_selected_quick_open(
            &mut executor,
            &mut runtime,
            &index,
            &mut picker,
            workspace.path(),
        );
        assert_eq!(executor.current_view_target(), target, "{family}");

        assert!(
            runtime
                .reference_pane_render
                .viewport
                .has_cached_neighborhood(),
            "{family}"
        );
        assert!(
            runtime.reference_pane_render.prepared_rows_key.is_some(),
            "{family}"
        );
        assert_eq!(
            runtime.reference_pane_render.page_search.match_count(),
            search_count,
            "{family}"
        );
        assert_eq!(
            runtime.reference_pane_render.page_search.query(),
            "A",
            "{family}"
        );
        assert_eq!(
            executor.pane_state.reference().unwrap().state.scroll_top,
            29,
            "{family}"
        );
        assert_eq!(
            executor.pane_state.reference().unwrap().target,
            reference.target,
            "{family}"
        );
        assert_eq!(
            executor.pane_state.reference().unwrap().navigation_history,
            reference.navigation_history,
            "{family}"
        );
    }
}

#[test]
fn quick_open_create_refreshes_inactive_pane_but_virtual_navigation_does_not() {
    let (mut executor, mut runtime, index, workspace, mut picker) = stale_scroll_quick_open_setup();
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    let alpha = PageKey::from_name("Alpha");
    let first = executor.document.get_page(&alpha).unwrap().root_blocks[0];
    let reference = executor.pane_state.reference().unwrap().clone();
    let mut reference_with_scroll = reference.clone();
    reference_with_scroll.state.scroll_top = 29;
    assert!(executor.pane_state.set_pane(
        crate::core::view_state::PaneId::Reference,
        reference_with_scroll
    ));
    assert!(
        runtime
            .reference_pane_render
            .page_search
            .open(&mut executor)
    );
    assert!(
        runtime
            .reference_pane_render
            .page_search
            .insert_char('A', &mut executor)
    );
    runtime.reference_pane_render.viewport.set_focus(first);
    runtime
        .reference_pane_render
        .viewport
        .cache_neighborhood(&alpha, vec![first]);
    assert!(
        runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    let search_count = runtime.reference_pane_render.page_search.match_count();
    picker.set_recent_targets(vec![RecentTarget::PropertyValueTarget {
        property_key: "status".into(),
        property_value: "open".into(),
    }]);
    picker.open(&executor.document);
    open_selected_quick_open(
        &mut executor,
        &mut runtime,
        &index,
        &mut picker,
        workspace.path(),
    );
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::PropertyValueTarget {
            property_key: "status".into(),
            property_value: "open".into()
        }
    );
    assert!(
        runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert_eq!(
        runtime.reference_pane_render.page_search.match_count(),
        search_count
    );
    assert_eq!(
        executor.pane_state.reference().unwrap().state.scroll_top,
        29
    );
    assert_eq!(
        executor.pane_state.reference().unwrap().target,
        reference.target
    );

    picker.open(&executor.document);
    picker.set_input_with_index(
        "Brand New".into(),
        &executor.document,
        Some(&index.borrow()),
    );
    picker.selected = picker
        .results
        .iter()
        .position(|row| matches!(row, QuickOpenResult::CreateNewPage { .. }))
        .unwrap();
    open_selected_quick_open(
        &mut executor,
        &mut runtime,
        &index,
        &mut picker,
        workspace.path(),
    );
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::SinglePage(PageKey::from_name("Brand New"))
    );
    assert!(
        executor
            .document
            .get_page(&PageKey::from_name("Brand New"))
            .is_some()
    );
    assert!(
        !runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert_eq!(
        runtime.reference_pane_render.page_search.match_count(),
        search_count
    );
    assert_eq!(
        executor.pane_state.reference().unwrap().state.scroll_top,
        29
    );
}

#[test]
fn quick_open_block_hit_reveals_edit_cursor() {
    let (mut executor, mut runtime, index, workspace, mut picker) = stale_scroll_quick_open_setup();
    let beta = PageKey::from_name("Beta");
    let block_id = executor.document.get_page(&beta).unwrap().root_blocks[0];
    picker.set_input_with_index("Beta".into(), &executor.document, Some(&index.borrow()));
    picker.selected = picker
        .results
        .iter()
        .position(
            |row| matches!(row, QuickOpenResult::Block { block_id: id, .. } if *id == block_id),
        )
        .expect("block hit");
    open_selected_quick_open(
        &mut executor,
        &mut runtime,
        &index,
        &mut picker,
        workspace.path(),
    );
    assert_eq!(executor.current_view_target(), ViewTarget::SinglePage(beta));
    assert!(
        matches!(executor.editor_mode(), EditorMode::Edit { cursor, .. } if cursor.block_id == block_id && cursor.byte_offset == 0)
    );
}

#[test]
fn quick_open_journal_block_hit_expands_ancestors_and_enters_edit() {
    let (mut executor, mut runtime, index, workspace, mut picker) = stale_scroll_quick_open_setup();
    let date = chrono::NaiveDate::from_ymd_opt(2025, 3, 4).unwrap();
    let key = PageKey::from_name(&crate::core::journal::format_journal_filename(date));
    executor
        .document
        .get_or_create_page(key.as_str().to_string());
    let parent = executor.document.create_block_with_text("journal parent");
    let child = executor
        .document
        .create_block_with_text("unique-journal-hit");
    assert!(executor.document.add_root_block_to_page(&key, parent));
    assert!(executor.document.set_parent(&child, Some(parent)));
    executor.document.get_block_mut(&parent).unwrap().collapsed = true;
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    let alpha = PageKey::from_name("Alpha");
    let first = executor.document.get_page(&alpha).unwrap().root_blocks[0];
    assert!(
        runtime
            .reference_pane_render
            .page_search
            .open(&mut executor)
    );
    for char in "Alpha".chars() {
        assert!(
            runtime
                .reference_pane_render
                .page_search
                .insert_char(char, &mut executor)
        );
    }
    assert_eq!(runtime.reference_pane_render.page_search.match_count(), 1);
    runtime.reference_pane_render.viewport.set_focus(first);
    runtime
        .reference_pane_render
        .viewport
        .cache_neighborhood(&alpha, vec![first]);
    seed_inactive_prepared_rows(&executor, &mut runtime);
    // Simulate a stale pane-local search snapshot. Expanding an ancestor must
    // rebuild it after the command boundary, not just invalidate render rows.
    executor.document.get_block_mut(&first).unwrap().text =
        crate::core::text::TextBuffer::from_str("zzzz");
    assert!(
        runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert!(runtime.reference_pane_render.prepared_rows_key.is_some());
    index.borrow_mut().rebuild_from_document(&executor.document);
    picker.set_input_with_index(
        "unique-journal-hit".into(),
        &executor.document,
        Some(&index.borrow()),
    );
    picker.selected = picker
        .results
        .iter()
        .position(
            |row| matches!(row, QuickOpenResult::Block { block_id, .. } if *block_id == child),
        )
        .unwrap();
    open_selected_quick_open(
        &mut executor,
        &mut runtime,
        &index,
        &mut picker,
        workspace.path(),
    );
    assert_eq!(executor.current_view_target(), ViewTarget::JournalStream);
    assert!(!executor.document.get_block(&parent).unwrap().collapsed);
    assert!(
        !runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert!(runtime.reference_pane_render.prepared_rows_key.is_none());
    assert_eq!(runtime.reference_pane_render.page_search.query(), "Alpha");
    assert_eq!(runtime.reference_pane_render.page_search.match_count(), 0);
    assert_eq!(
        executor.pane_state.reference().unwrap().target,
        ViewTarget::SinglePage(alpha)
    );
    assert!(
        matches!(executor.editor_mode(), EditorMode::Edit { cursor, .. } if cursor.block_id == child && cursor.byte_offset == 0)
    );
}

#[test]
fn quick_open_journal_frontmatter_hit_places_cursor_on_content() {
    let (mut executor, mut runtime, index, workspace, mut picker) = stale_scroll_quick_open_setup();
    let date = chrono::NaiveDate::from_ymd_opt(2025, 3, 4).unwrap();
    let key = PageKey::from_name(&crate::core::journal::format_journal_filename(date));
    executor
        .document
        .get_or_create_page(key.as_str().to_string());
    let content = executor.document.create_block_with_text("content");
    assert!(executor.document.add_root_block_to_page(&key, content));
    let line = executor
        .document
        .add_property_block(&key, "list:: numbered")
        .unwrap();
    index.borrow_mut().rebuild_from_document(&executor.document);
    picker.set_input_with_index(
        "list:: numbered".into(),
        &executor.document,
        Some(&index.borrow()),
    );
    picker.selected = picker
        .results
        .iter()
        .position(|row| matches!(row, QuickOpenResult::Block { block_id, .. } if *block_id == line))
        .expect("the frontmatter line stays a result");
    open_selected_quick_open(
        &mut executor,
        &mut runtime,
        &index,
        &mut picker,
        workspace.path(),
    );
    assert!(
        matches!(executor.editor_mode(), EditorMode::Edit { cursor, .. } if cursor.block_id == content)
    );
}

#[test]
fn quick_open_journal_block_hit_without_expansion_preserves_inactive_pane() {
    let (mut executor, mut runtime, index, workspace, mut picker) = stale_scroll_quick_open_setup();
    let date = chrono::NaiveDate::from_ymd_opt(2025, 2, 3).unwrap();
    let key = PageKey::from_name(&crate::core::journal::format_journal_filename(date));
    executor.document.get_or_create_page(key.as_str().into());
    let parent_block = Block::with_text("Parent");
    let parent = parent_block.id;
    executor.document.insert_block(parent_block);
    let child_block = Block::with_text("Nested journal hit");
    let child = child_block.id;
    executor.document.insert_block(child_block);
    assert!(executor.document.add_root_block_to_page(&key, parent));
    assert!(executor.document.set_parent(&child, Some(parent)));
    assert!(!executor.document.get_block(&parent).unwrap().collapsed);
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    for (pane_id, scroll_top) in [
        (crate::core::view_state::PaneId::Primary, 17),
        (crate::core::view_state::PaneId::Reference, 29),
    ] {
        let mut pane = executor.pane_state.pane(pane_id).unwrap().clone();
        pane.state.scroll_top = scroll_top;
        assert!(executor.pane_state.set_pane(pane_id, pane));
    }
    runtime.viewport.set_scroll_offset(17);
    runtime.reference_pane_render.viewport.set_scroll_offset(29);
    assert!(runtime.page_search.open(&mut executor));
    assert!(runtime.page_search.insert_char('a', &mut executor));
    let alpha = PageKey::from_name("Alpha");
    let first = executor.document.get_page(&alpha).unwrap().root_blocks[0];
    assert!(
        runtime
            .reference_pane_render
            .page_search
            .open(&mut executor)
    );
    assert!(
        runtime
            .reference_pane_render
            .page_search
            .insert_char('l', &mut executor)
    );
    let search_count = runtime.reference_pane_render.page_search.match_count();
    let active_history = executor.pane_state.primary().navigation_history.clone();
    let reference_before = executor.pane_state.reference().unwrap().clone();
    runtime.reference_pane_render.viewport.set_focus(first);
    runtime
        .reference_pane_render
        .viewport
        .cache_neighborhood(&alpha, vec![first]);
    seed_active_prepared_rows(&executor, &mut runtime);
    seed_inactive_prepared_rows(&executor, &mut runtime);
    let reference_rows = runtime.reference_pane_render.prepared_rows_key.clone();
    index.borrow_mut().rebuild_from_document(&executor.document);
    picker.set_input_with_index(
        "Nested journal hit".into(),
        &executor.document,
        Some(&index.borrow()),
    );
    picker.selected = picker
        .results
        .iter()
        .position(
            |row| matches!(row, QuickOpenResult::Block { block_id, .. } if *block_id == child),
        )
        .expect("journal block result");
    open_selected_quick_open(
        &mut executor,
        &mut runtime,
        &index,
        &mut picker,
        workspace.path(),
    );
    assert_eq!(executor.current_view_target(), ViewTarget::JournalStream);
    // Opening the day adds an entry to the active pane only.
    assert_ne!(
        executor.pane_state.primary().navigation_history,
        active_history
    );
    assert!(
        executor
            .pane_state
            .primary()
            .navigation_history
            .can_go_back()
    );
    assert!(
        matches!(executor.editor_mode(), EditorMode::Edit { cursor, .. } if cursor.block_id == child)
    );
    assert!(!executor.document.get_block(&parent).unwrap().collapsed);
    assert!(
        runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert!(runtime.reference_pane_render.prepared_rows_key == reference_rows);
    assert_eq!(runtime.reference_pane_render.page_search.query(), "l");
    assert_eq!(
        runtime.reference_pane_render.page_search.match_count(),
        search_count
    );
    assert_eq!(
        executor.pane_state.reference().unwrap().target,
        ViewTarget::SinglePage(alpha)
    );
    assert_eq!(
        executor.pane_state.reference().unwrap().state.scroll_top,
        29
    );
    assert_eq!(runtime.reference_pane_render.viewport.scroll_offset(), 29);
    assert_eq!(
        executor.pane_state.reference().unwrap().navigation_history,
        reference_before.navigation_history
    );
    assert_eq!(runtime.page_search.query(), "a");
}

#[test]
fn quick_open_failed_block_target_keeps_history_and_closes_picker() {
    let (mut executor, mut runtime, index, workspace, mut picker) = stale_scroll_quick_open_setup();
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    for (pane_id, scroll_top) in [
        (crate::core::view_state::PaneId::Primary, 17),
        (crate::core::view_state::PaneId::Reference, 29),
    ] {
        let mut pane = executor.pane_state.pane(pane_id).unwrap().clone();
        pane.state.scroll_top = scroll_top;
        assert!(executor.pane_state.set_pane(pane_id, pane));
    }
    runtime.viewport.set_scroll_offset(17);
    runtime.reference_pane_render.viewport.set_scroll_offset(29);
    assert!(runtime.page_search.open(&mut executor));
    assert!(runtime.page_search.insert_char('a', &mut executor));
    assert!(
        runtime
            .reference_pane_render
            .page_search
            .open(&mut executor)
    );
    assert!(
        runtime
            .reference_pane_render
            .page_search
            .insert_char('l', &mut executor)
    );
    let alpha = PageKey::from_name("Alpha");
    let alpha_block = executor.document.get_page(&alpha).unwrap().root_blocks[0];
    runtime.viewport.set_focus(alpha_block);
    runtime
        .viewport
        .cache_neighborhood(&alpha, vec![alpha_block]);
    runtime
        .reference_pane_render
        .viewport
        .set_focus(alpha_block);
    runtime
        .reference_pane_render
        .viewport
        .cache_neighborhood(&alpha, vec![alpha_block]);
    seed_active_prepared_rows(&executor, &mut runtime);
    seed_inactive_prepared_rows(&executor, &mut runtime);

    let beta = PageKey::from_name("Beta");
    let block_id = executor.document.get_page(&beta).unwrap().root_blocks[0];
    picker.set_input_with_index("Beta".into(), &executor.document, Some(&index.borrow()));
    picker.selected = picker
        .results
        .iter()
        .position(
            |row| matches!(row, QuickOpenResult::Block { block_id: id, .. } if *id == block_id),
        )
        .unwrap();
    assert!(executor.document.remove_block(&block_id));
    let history = executor.navigation_history.clone();
    let target = executor.current_view_target();
    let recent = picker.recent_targets().to_vec();
    let active_query = runtime.page_search.query().to_string();
    let active_matches = runtime.page_search.match_count();
    let reference_query = runtime
        .reference_pane_render
        .page_search
        .query()
        .to_string();
    let reference_matches = runtime.reference_pane_render.page_search.match_count();
    let reference_before = executor.pane_state.reference().unwrap().clone();
    let active_rows = runtime.prepared_rows_key.clone();
    let reference_rows = runtime.reference_pane_render.prepared_rows_key.clone();
    open_selected_quick_open(
        &mut executor,
        &mut runtime,
        &index,
        &mut picker,
        workspace.path(),
    );

    assert_eq!(executor.current_view_target(), target);
    assert_eq!(executor.navigation_history, history);
    assert_eq!(picker.recent_targets(), recent);
    assert_eq!(picker.selected_query(), "Beta");
    assert!(!picker.is_open());
    assert_eq!(runtime.page_search.query(), active_query);
    assert_eq!(runtime.page_search.match_count(), active_matches);
    assert_eq!(
        runtime.reference_pane_render.page_search.query(),
        reference_query
    );
    assert_eq!(
        runtime.reference_pane_render.page_search.match_count(),
        reference_matches
    );
    assert!(runtime.viewport.has_cached_neighborhood());
    assert!(
        runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert!(runtime.prepared_rows_key == active_rows);
    assert!(runtime.reference_pane_render.prepared_rows_key == reference_rows);
    assert_eq!(runtime.viewport.scroll_offset(), 17);
    assert_eq!(runtime.reference_pane_render.viewport.scroll_offset(), 29);
    assert_eq!(executor.pane_state.primary().state.scroll_top, 17);
    let reference_after = executor.pane_state.reference().unwrap();
    assert_eq!(reference_after.target, reference_before.target);
    assert_eq!(reference_after.state.scroll_top, 29);
    assert_eq!(
        reference_after.navigation_history,
        reference_before.navigation_history
    );
}

#[test]
fn quick_open_existing_reference_journal_does_not_reconcile_unmutated_panes() {
    let (mut executor, mut runtime, index, workspace, mut picker) = stale_scroll_quick_open_setup();
    let date = chrono::NaiveDate::from_ymd_opt(2025, 2, 3).unwrap();
    let journal_name = crate::core::journal::format_journal_filename(date);
    let key = PageKey::from_name(&journal_name);
    executor.document.get_or_create_page(journal_name.clone());
    let block = Block::with_text("journal");
    let id = block.id;
    executor.document.insert_block(block);
    executor.document.add_root_block_to_page(&key, id);
    index.borrow_mut().rebuild_from_document(&executor.document);
    let active = executor.current_view_target();
    let history = executor.navigation_history.clone();
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    for (pane_id, scroll_top) in [
        (crate::core::view_state::PaneId::Primary, 17),
        (crate::core::view_state::PaneId::Reference, 29),
    ] {
        let mut pane = executor.pane_state.pane(pane_id).unwrap().clone();
        pane.state.scroll_top = scroll_top;
        assert!(executor.pane_state.set_pane(pane_id, pane));
    }
    runtime.viewport.set_scroll_offset(17);
    runtime.reference_pane_render.viewport.set_scroll_offset(29);
    assert!(runtime.page_search.open(&mut executor));
    assert!(runtime.page_search.insert_char('a', &mut executor));
    assert!(
        runtime
            .reference_pane_render
            .page_search
            .open(&mut executor)
    );
    assert!(
        runtime
            .reference_pane_render
            .page_search
            .insert_char('l', &mut executor)
    );
    let alpha = PageKey::from_name("Alpha");
    let first = executor.document.get_page(&alpha).unwrap().root_blocks[0];
    runtime.viewport.set_focus(first);
    runtime.viewport.cache_neighborhood(&alpha, vec![first]);
    runtime.reference_pane_render.viewport.set_focus(first);
    runtime
        .reference_pane_render
        .viewport
        .cache_neighborhood(&alpha, vec![first]);
    seed_active_prepared_rows(&executor, &mut runtime);
    seed_inactive_prepared_rows(&executor, &mut runtime);
    let active_query = runtime.page_search.query().to_string();
    let active_match_count = runtime.page_search.match_count();
    let reference_query = runtime
        .reference_pane_render
        .page_search
        .query()
        .to_string();
    let reference_match_count = runtime.reference_pane_render.page_search.match_count();
    let active_rows = runtime.prepared_rows_key.clone();
    let reference_rows = runtime.reference_pane_render.prepared_rows_key.clone();
    let reference_before = executor.pane_state.reference().unwrap().clone();
    picker.set_input_with_index(journal_name, &executor.document, Some(&index.borrow()));
    assert!(
        matches!(picker.selected_result(), Some(QuickOpenResult::Page { page_key, .. }) if page_key == &key)
    );
    assert!(dispatch_quick_open_key_event(
        &NormalizedKey::new(NormalizedKeyCode::Enter, NormalizedModifiers::shift()),
        &mut executor,
        &mut runtime,
        &index,
        &mut picker,
        workspace.path()
    ));
    assert_eq!(executor.current_view_target(), active);
    assert_eq!(executor.navigation_history, history);
    assert_eq!(runtime.page_search.query(), active_query);
    assert_eq!(runtime.page_search.match_count(), active_match_count);
    assert_eq!(
        runtime.reference_pane_render.page_search.query(),
        reference_query
    );
    assert_eq!(
        runtime.reference_pane_render.page_search.match_count(),
        reference_match_count
    );
    assert!(runtime.prepared_rows_key == active_rows);
    assert!(runtime.reference_pane_render.prepared_rows_key == reference_rows);
    assert!(!runtime.viewport.has_cached_neighborhood());
    assert!(
        runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert_eq!(
        executor.document.get_page(&key).unwrap().root_blocks,
        vec![id]
    );
    assert_eq!(
        executor.pane_state.reference().unwrap().target,
        ViewTarget::JournalStream
    );
    assert_eq!(executor.pane_state.primary().state.scroll_top, 17);
    assert_eq!(runtime.viewport.scroll_offset(), 17);
    assert_ne!(
        executor.pane_state.reference().unwrap().navigation_history,
        reference_before.navigation_history
    );
    assert_eq!(runtime.reference_pane_render.viewport.scroll_offset(), 29);
}

fn test_runtime_state_and_executor() -> (CommandExecutor, AppRuntimeState, Rc<RefCell<LinkIndex>>) {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let executor = CommandExecutor::new(link_index.clone(), 1000);

    let mut config = AppConfig::load_from_path(Path::new(
        "/tmp/sinota-test-tag-autocomplete-nonexistent-config.toml",
    ));
    config.reload.enabled = false;
    let runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
    (executor, runtime_state, link_index)
}

fn seed_known_tags(executor: &mut CommandExecutor, link_index: &Rc<RefCell<LinkIndex>>) {
    let page_key = PageKey::from_name("Known Tags");
    executor
        .document
        .get_or_create_page("Known Tags".to_string());
    let block = Block::with_text("#alpha #beta");
    let block_id = block.id;
    executor.document.insert_block(block);
    executor
        .document
        .add_root_block_to_page(&page_key, block_id);
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);
}

#[test]
fn tag_autocomplete_enter_inserts_selected_known_tag() {
    let (mut executor, mut runtime_state, link_index) = test_runtime_state_and_executor();
    let mut autocomplete_ui = PageLinkAutocompleteUiState::new();
    let mut should_render = false;
    seed_known_tags(&mut executor, &link_index);

    executor.execute(Command::InsertText {
        text: "#".to_string(),
    });
    executor.execute(Command::InsertText {
        text: "al".to_string(),
    });
    assert_eq!(
        executor
            .tag_autocomplete
            .as_ref()
            .map(|state| state.query.as_str()),
        Some("al")
    );

    let handled = dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut autocomplete_ui,
        &mut should_render,
    );

    assert!(handled);
    let block_id = executor.cursor_block_id();
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "#alpha");
    assert!(should_render);
}

#[test]
fn tag_autocomplete_enter_reconciles_split_view_search_and_render_caches() {
    let (mut executor, mut runtime, link_index) = test_runtime_state_and_executor();
    let mut autocomplete_ui = PageLinkAutocompleteUiState::new();
    let mut should_render = false;
    seed_known_tags(&mut executor, &link_index);

    let page = PageKey::from_name("default");
    let active_block = executor.cursor_block_id();
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    let reference = executor.pane_state.reference().unwrap().clone();
    runtime
        .reference_pane_render
        .viewport
        .set_focus(active_block);
    runtime
        .reference_pane_render
        .viewport
        .cache_neighborhood(&page, vec![active_block]);
    seed_inactive_prepared_rows(&executor, &mut runtime);
    assert!(
        runtime
            .reference_pane_render
            .page_search
            .open(&mut executor)
    );
    for ch in "alpha".chars() {
        runtime
            .reference_pane_render
            .page_search
            .insert_char(ch, &mut executor);
    }
    assert_eq!(runtime.reference_pane_render.page_search.match_count(), 0);

    assert!(runtime.page_search.open(&mut executor));
    for ch in "alpha".chars() {
        runtime.page_search.insert_char(ch, &mut executor);
    }
    assert_eq!(runtime.page_search.match_count(), 0);
    executor.execute(Command::InsertText { text: "#".into() });
    executor.execute(Command::InsertText { text: "al".into() });
    assert!(executor.tag_autocomplete.is_some());
    runtime.viewport.set_focus(active_block);
    runtime
        .viewport
        .cache_neighborhood(&page, vec![active_block]);
    seed_active_prepared_rows(&executor, &mut runtime);
    let depth = executor.undo_stack_len();
    assert_eq!(
        executor
            .document
            .get_block(&active_block)
            .unwrap()
            .text_content(),
        "#al"
    );
    assert_eq!(
        executor
            .tag_autocomplete
            .as_ref()
            .map(|state| state.query.as_str()),
        Some("al")
    );
    assert!(
        runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert!(runtime.reference_pane_render.prepared_rows_key.is_some());
    assert!(runtime.viewport.has_cached_neighborhood());
    assert!(runtime.prepared_rows_key.is_some());

    assert!(dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &link_index,
        &mut autocomplete_ui,
        &mut should_render,
    ));

    assert_eq!(
        executor
            .document
            .get_block(&active_block)
            .unwrap()
            .text_content(),
        "#alpha"
    );
    assert_eq!(runtime.reference_pane_render.page_search.query(), "alpha");
    assert_eq!(runtime.reference_pane_render.page_search.match_count(), 1);
    assert_eq!(runtime.page_search.match_count(), 1);
    assert!(!runtime.viewport.has_cached_neighborhood());
    assert!(runtime.prepared_rows_key.is_none());

    assert!(
        !runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert!(runtime.reference_pane_render.prepared_rows_key.is_none());
    assert_eq!(
        executor.pane_state.reference().unwrap().state.scroll_top,
        reference.state.scroll_top
    );
    assert_eq!(
        executor.pane_state.reference().unwrap().navigation_history,
        reference.navigation_history
    );
    assert_split_render_contains(&mut executor, &mut runtime, &link_index, "#alpha", "alpha");
    assert!(should_render);
    assert!(executor.tag_autocomplete.is_none());
    assert_eq!(autocomplete_ui.selected, 0);
    assert_eq!(executor.undo_stack_len(), depth + 1);
    assert!(
        matches!(executor.last_undo_command(), Some(Command::InsertTagAutocomplete { tag }) if tag == "alpha")
    );
    assert!(
        matches!(executor.editor_mode(), EditorMode::Edit { cursor, .. } if cursor.block_id == active_block && cursor.byte_offset == 6)
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&active_block)
            .unwrap()
            .text_content(),
        "#al"
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor
            .document
            .get_block(&active_block)
            .unwrap()
            .text_content(),
        "#alpha"
    );
}

#[test]
fn autocomplete_page_link_split_view_dispatch_and_undo() {
    let (mut executor, mut runtime, index) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let block_id = executor.cursor_block_id();
    let mut popup = PageLinkAutocompleteUiState::new();
    let mut should_render = false;
    executor.document.get_or_create_page("Alpha".to_string());
    index.borrow_mut().rebuild_from_document(&executor.document);
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    for text in ["[", "[", "Al"] {
        assert!(
            executor
                .execute(Command::InsertText { text: text.into() })
                .success
        );
    }
    assert!(executor.page_link_autocomplete.is_some());
    runtime.viewport.set_focus(block_id);
    runtime.viewport.cache_neighborhood(&page, vec![block_id]);
    runtime.reference_pane_render.viewport.set_focus(block_id);
    runtime
        .reference_pane_render
        .viewport
        .cache_neighborhood(&page, vec![block_id]);
    seed_inactive_prepared_rows(&executor, &mut runtime);
    assert!(
        runtime
            .reference_pane_render
            .page_search
            .open(&mut executor)
    );
    for ch in "pha".chars() {
        runtime
            .reference_pane_render
            .page_search
            .insert_char(ch, &mut executor);
    }
    assert_eq!(runtime.reference_pane_render.page_search.match_count(), 0);
    let before = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content()
        .to_string();
    assert!(runtime.page_search.open(&mut executor));
    for ch in "pha".chars() {
        runtime.page_search.insert_char(ch, &mut executor);
    }
    assert_eq!(runtime.page_search.match_count(), 0);
    seed_active_prepared_rows(&executor, &mut runtime);
    assert!(runtime.viewport.has_cached_neighborhood());
    assert!(
        runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert!(runtime.prepared_rows_key.is_some());
    assert!(runtime.reference_pane_render.prepared_rows_key.is_some());
    let depth = executor.undo_stack_len();
    assert!(dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &index,
        &mut popup,
        &mut should_render,
    ));
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "[[Alpha]]"
    );
    assert_eq!(runtime.reference_pane_render.page_search.match_count(), 1);
    assert!(!runtime.viewport.has_cached_neighborhood());
    assert!(runtime.prepared_rows_key.is_none());

    assert!(
        !runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert!(runtime.reference_pane_render.prepared_rows_key.is_none());
    assert_eq!(executor.undo_stack_len(), depth + 1);
    assert!(
        matches!(executor.last_undo_command(), Some(Command::InsertPageLink { title }) if title == "Alpha")
    );
    assert_eq!(runtime.page_search.match_count(), 1);
    assert_split_render_contains(&mut executor, &mut runtime, &index, "[[Alpha]]", "Alpha");
    assert!(executor.page_link_autocomplete.is_none());
    assert_eq!(popup.selected, 0);
    assert!(
        matches!(executor.editor_mode(), EditorMode::Edit { cursor, .. } if cursor.block_id == block_id && cursor.byte_offset == 9)
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        before
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "[[Alpha]]"
    );
}

#[test]
fn autocomplete_property_split_view_dispatch_and_undo() {
    let (mut executor, mut runtime, index) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let property_id = executor.document.add_property_block(&page, "sta").unwrap();
    let source = PageKey::from_name("Known Properties");
    executor
        .document
        .get_or_create_page("Known Properties".into());
    executor
        .document
        .add_property_block(&source, "status:: Open");
    index.borrow_mut().rebuild_from_document(&executor.document);
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    crate::core::commands::test_helpers::set_cursor(&mut executor, property_id, 3);
    assert!(
        executor
            .execute(Command::InsertText { text: "t".into() })
            .success
    );
    assert!(executor.property_autocomplete.is_some());
    let mut popup = PageLinkAutocompleteUiState::new();
    let mut should_render = false;
    runtime.viewport.set_focus(property_id);
    runtime
        .viewport
        .cache_neighborhood(&page, vec![property_id]);
    runtime
        .reference_pane_render
        .viewport
        .set_focus(property_id);
    runtime
        .reference_pane_render
        .viewport
        .cache_neighborhood(&page, vec![property_id]);
    seed_inactive_prepared_rows(&executor, &mut runtime);
    assert!(
        runtime
            .reference_pane_render
            .page_search
            .open(&mut executor)
    );
    for ch in "tus".chars() {
        runtime
            .reference_pane_render
            .page_search
            .insert_char(ch, &mut executor);
    }
    assert_eq!(runtime.reference_pane_render.page_search.match_count(), 0);
    assert!(runtime.page_search.open(&mut executor));
    for ch in "tus".chars() {
        runtime.page_search.insert_char(ch, &mut executor);
    }
    assert_eq!(runtime.page_search.match_count(), 0);
    seed_active_prepared_rows(&executor, &mut runtime);
    assert!(runtime.viewport.has_cached_neighborhood());
    assert!(
        runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert!(runtime.prepared_rows_key.is_some());
    assert!(runtime.reference_pane_render.prepared_rows_key.is_some());
    let depth = executor.undo_stack_len();
    assert!(dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &index,
        &mut popup,
        &mut should_render,
    ));
    assert_eq!(
        executor
            .document
            .get_block(&property_id)
            .unwrap()
            .text_content(),
        "status:: "
    );
    assert_eq!(runtime.reference_pane_render.page_search.match_count(), 1);
    assert!(!runtime.viewport.has_cached_neighborhood());
    assert!(runtime.prepared_rows_key.is_none());

    assert!(
        !runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert!(runtime.reference_pane_render.prepared_rows_key.is_none());
    assert_eq!(executor.undo_stack_len(), depth + 1);
    assert!(matches!(
        executor.last_undo_command(),
        Some(Command::InsertPropertyAutocomplete { replacement }) if replacement == "status:: "
    ));
    assert_eq!(runtime.page_search.match_count(), 1);
    assert_split_render_contains(&mut executor, &mut runtime, &index, "status", "status");
    assert!(executor.property_autocomplete.is_none());
    assert_eq!(popup.selected, 0);
    assert!(
        matches!(executor.editor_mode(), EditorMode::Edit { cursor, .. } if cursor.block_id == property_id && cursor.byte_offset == 9)
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor
            .document
            .get_block(&property_id)
            .unwrap()
            .text_content(),
        "stat"
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor
            .document
            .get_block(&property_id)
            .unwrap()
            .text_content(),
        "status:: "
    );
}

#[test]
fn failed_autocomplete_command_preserves_split_view_state() {
    let (mut executor, mut runtime, _) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let block = executor.cursor_block_id();
    let command = Command::InsertTagAutocomplete {
        tag: "alpha".into(),
    };
    assert!(!executor.execute(command.clone()).success);
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    runtime.viewport.set_focus(block);
    runtime.viewport.cache_neighborhood(&page, vec![block]);
    runtime.reference_pane_render.viewport.set_focus(block);
    runtime
        .reference_pane_render
        .viewport
        .cache_neighborhood(&page, vec![block]);
    seed_inactive_prepared_rows(&executor, &mut runtime);
    assert!(
        runtime
            .reference_pane_render
            .page_search
            .open(&mut executor)
    );
    runtime
        .reference_pane_render
        .page_search
        .insert_char('a', &mut executor);
    let reference = executor.pane_state.reference().unwrap().clone();
    let active = executor.current_view_target();
    let depth = executor.undo_stack_len();
    let search_count = runtime.reference_pane_render.page_search.match_count();
    assert!(runtime.viewport.has_cached_neighborhood());
    assert!(
        runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert!(runtime.reference_pane_render.prepared_rows_key.is_some());
    super::apply_autocomplete_command(&mut executor, &mut runtime, command);
    assert_eq!(
        executor.document.get_block(&block).unwrap().text_content(),
        ""
    );
    assert_eq!(executor.undo_stack_len(), depth);
    assert_eq!(executor.current_view_target(), active);
    assert_eq!(executor.pane_state.reference().unwrap(), &reference);
    assert!(runtime.viewport.has_cached_neighborhood());
    assert!(
        runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert!(runtime.reference_pane_render.prepared_rows_key.is_some());
    assert_eq!(
        runtime.reference_pane_render.page_search.match_count(),
        search_count
    );
}

#[test]
fn autocomplete_single_pane_and_cancelled_empty_submission_preserve_state() {
    let (mut executor, mut runtime, index) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let block = executor.cursor_block_id();
    let mut popup = PageLinkAutocompleteUiState::new();
    let mut render = false;
    assert!(executor.pane_state.reference().is_none());
    runtime.viewport.set_focus(block);
    runtime.viewport.cache_neighborhood(&page, vec![block]);
    assert!(runtime.viewport.has_cached_neighborhood());
    assert!(!dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &index,
        &mut popup,
        &mut render,
    ));
    assert!(runtime.viewport.has_cached_neighborhood());
    assert!(runtime.reference_pane_render.prepared_rows_key.is_none());
    assert!(
        executor
            .execute(Command::InsertText { text: "#".into() })
            .success
    );
    runtime.viewport.cache_neighborhood(&page, vec![block]);
    assert!(runtime.viewport.has_cached_neighborhood());
    let depth = executor.undo_stack_len();
    assert!(dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Escape),
        &mut executor,
        &mut runtime,
        &index,
        &mut popup,
        &mut render,
    ));
    assert_eq!(
        executor.document.get_block(&block).unwrap().text_content(),
        "#"
    );
    assert_eq!(executor.undo_stack_len(), depth);
    assert!(executor.tag_autocomplete.is_none());
    assert!(runtime.viewport.has_cached_neighborhood());
    assert!(runtime.reference_pane_render.prepared_rows_key.is_none());
    assert!(executor.pane_state.reference().is_none());

    assert!(
        executor
            .execute(Command::InsertText { text: " ".into() })
            .success
    );
    assert!(
        executor
            .execute(Command::InsertText { text: "#".into() })
            .success
    );
    assert!(
        executor
            .execute(Command::InsertText { text: "A".into() })
            .success
    );
    assert!(executor.tag_autocomplete.is_some());
    runtime.viewport.cache_neighborhood(&page, vec![block]);
    assert!(runtime.viewport.has_cached_neighborhood());
    let depth = executor.undo_stack_len();
    assert!(dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Escape),
        &mut executor,
        &mut runtime,
        &index,
        &mut popup,
        &mut render,
    ));
    assert_eq!(
        executor.document.get_block(&block).unwrap().text_content(),
        "# #A"
    );
    assert_eq!(executor.undo_stack_len(), depth);
    assert!(runtime.viewport.has_cached_neighborhood());
    assert!(runtime.reference_pane_render.prepared_rows_key.is_none());
    assert!(executor.pane_state.reference().is_none());
    assert!(
        matches!(executor.editor_mode(), EditorMode::Edit { cursor, .. } if cursor.block_id == block && cursor.byte_offset == 4)
    );

    // A second Enter after dismissal must not execute a mutation twice.
    assert!(!dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &index,
        &mut popup,
        &mut render,
    ));
    assert_eq!(
        executor.document.get_block(&block).unwrap().text_content(),
        "# #A"
    );
    assert_eq!(executor.undo_stack_len(), depth);
    assert!(runtime.viewport.has_cached_neighborhood());
}

#[test]
fn tag_autocomplete_empty_query_enter_inserts_selected_known_tag() {
    let (mut executor, mut runtime_state, link_index) = test_runtime_state_and_executor();
    let mut autocomplete_ui = PageLinkAutocompleteUiState::new();
    let mut should_render = false;
    seed_known_tags(&mut executor, &link_index);

    executor.execute(Command::InsertText {
        text: "#".to_string(),
    });
    assert_eq!(
        executor
            .tag_autocomplete
            .as_ref()
            .map(|state| state.query.as_str()),
        Some("")
    );

    let handled = dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Down),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut autocomplete_ui,
        &mut should_render,
    );
    assert!(handled);
    assert_eq!(autocomplete_ui.selected, 1);

    let handled = dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut autocomplete_ui,
        &mut should_render,
    );

    assert!(handled);
    let block_id = executor.cursor_block_id();
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "#beta");
    assert!(should_render);
    assert!(executor.tag_autocomplete.is_none());
}

#[test]
fn tag_autocomplete_enter_uses_raw_query_for_new_tag() {
    let (mut executor, mut runtime_state, link_index) = test_runtime_state_and_executor();
    let mut autocomplete_ui = PageLinkAutocompleteUiState::new();
    let mut should_render = false;

    executor.execute(Command::InsertText {
        text: "#".to_string(),
    });
    executor.execute(Command::InsertText {
        text: "novel".to_string(),
    });
    assert_eq!(
        executor
            .tag_autocomplete
            .as_ref()
            .map(|state| state.query.as_str()),
        Some("novel")
    );

    let handled = dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut autocomplete_ui,
        &mut should_render,
    );

    assert!(handled);
    let block_id = executor.cursor_block_id();
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "#novel");
    assert!(should_render);
    assert!(executor.tag_autocomplete.is_none());
}

#[test]
fn tag_autocomplete_shows_new_tag_once_only_substring_matches_remain() {
    let (mut executor, mut runtime_state, link_index) = test_runtime_state_and_executor();
    let mut autocomplete_ui = PageLinkAutocompleteUiState::new();
    let mut should_render = false;
    seed_known_tags(&mut executor, &link_index);

    executor.execute(Command::InsertText {
        text: "#".to_string(),
    });
    executor.execute(Command::InsertText {
        text: "lph".to_string(),
    });

    let handled = dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Down),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut autocomplete_ui,
        &mut should_render,
    );

    assert!(handled);
    assert_eq!(autocomplete_ui.selected, 0);

    let handled = dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut autocomplete_ui,
        &mut should_render,
    );

    assert!(handled);
    let block_id = executor.cursor_block_id();
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "#lph");
}

#[test]
fn tag_autocomplete_does_not_list_active_partial_query_as_existing_tag() {
    let (mut executor, mut runtime_state, link_index) = test_runtime_state_and_executor();
    let mut autocomplete_ui = PageLinkAutocompleteUiState::new();
    let mut should_render = false;

    let page_key = PageKey::from_name("Known Tags");
    executor
        .document
        .get_or_create_page("Known Tags".to_string());
    let block = Block::with_text("#auto");
    let block_id = block.id;
    executor.document.insert_block(block);
    executor
        .document
        .add_root_block_to_page(&page_key, block_id);
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    executor.execute(Command::InsertText {
        text: "#".to_string(),
    });
    executor.execute(Command::InsertText {
        text: "au".to_string(),
    });

    let handled = dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Down),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut autocomplete_ui,
        &mut should_render,
    );

    assert!(handled);
    assert_eq!(autocomplete_ui.selected, 0);

    let handled = dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut autocomplete_ui,
        &mut should_render,
    );

    assert!(handled);
    let current_block_id = executor.cursor_block_id();
    let block = executor.document.get_block(&current_block_id).unwrap();
    assert_eq!(block.text_content(), "#auto");
}

#[test]
fn tag_autocomplete_escape_closes_without_inserting() {
    let (mut executor, mut runtime_state, link_index) = test_runtime_state_and_executor();
    let mut autocomplete_ui = PageLinkAutocompleteUiState::new();
    let mut should_render = false;

    executor.execute(Command::InsertText {
        text: "#".to_string(),
    });
    assert!(executor.tag_autocomplete.is_some());

    let handled = dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Escape),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut autocomplete_ui,
        &mut should_render,
    );

    assert!(handled);
    assert!(executor.tag_autocomplete.is_none());
    let block_id = executor.cursor_block_id();
    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "#");
}

#[test]
fn tag_autocomplete_navigation_wraps_known_tags() {
    let (mut executor, mut runtime_state, link_index) = test_runtime_state_and_executor();
    let mut autocomplete_ui = PageLinkAutocompleteUiState::new();
    let mut should_render = false;
    seed_known_tags(&mut executor, &link_index);

    executor.execute(Command::InsertText {
        text: "#".to_string(),
    });
    assert!(executor.tag_autocomplete.is_some());

    let handled = dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Up),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut autocomplete_ui,
        &mut should_render,
    );
    assert!(handled);
    assert_eq!(autocomplete_ui.selected, 1);

    let handled = dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Down),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut autocomplete_ui,
        &mut should_render,
    );
    assert!(handled);
    assert_eq!(autocomplete_ui.selected, 0);
}

#[test]
fn quick_open_enter_opens_property_key_target_without_creating_page() {
    let (mut executor, mut runtime_state, link_index) = test_runtime_state_and_executor();
    let workspace_dir = tempfile::tempdir().unwrap();
    let mut quick_open = QuickOpenState::new(20);

    let page_key = PageKey::from_name("Alpha");
    executor.document.get_or_create_page("Alpha".to_string());
    executor
        .document
        .add_property_block(&page_key, "status:: Open");
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    quick_open.open(&executor.document);
    {
        let index_ref = link_index.borrow();
        quick_open.set_input_with_index(
            "property:status".to_string(),
            &executor.document,
            Some(&index_ref),
        );
    }
    quick_open.selected = quick_open
        .results
        .iter()
        .position(|result| matches!(result, QuickOpenResult::PropertyKey { property_key, .. } if property_key == "status"))
        .expect("non-empty PropertyKey result");
    assert!(matches!(
        quick_open.selected_result(),
        Some(QuickOpenResult::PropertyKey { property_key, .. }) if property_key == "status"
    ));

    let handled = dispatch_quick_open_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut quick_open,
        workspace_dir.path(),
    );

    assert!(handled);
    assert!(!quick_open.is_open());
    assert!(matches!(
        executor.current_view_target(),
        crate::core::view_state::ViewTarget::PropertyKeyTarget(property_key)
            if property_key == "status"
    ));
    assert_eq!(
        quick_open.recent_targets().first(),
        Some(&RecentTarget::PropertyKeyTarget {
            property_key: "status".into(),
        })
    );
    assert!(
        executor
            .document
            .get_page(&PageKey::from_name("property:status"))
            .is_none()
    );
}

#[test]
fn quick_open_enter_opens_property_value_target_without_creating_page() {
    let (mut executor, mut runtime_state, link_index) = test_runtime_state_and_executor();
    let workspace_dir = tempfile::tempdir().unwrap();
    let mut quick_open = QuickOpenState::new(20);

    let page_key = PageKey::from_name("Alpha");
    executor.document.get_or_create_page("Alpha".to_string());
    executor
        .document
        .add_property_block(&page_key, "status:: Open");
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    quick_open.open(&executor.document);
    {
        let index_ref = link_index.borrow();
        quick_open.set_input_with_index(
            "property:status/op".to_string(),
            &executor.document,
            Some(&index_ref),
        );
    }
    quick_open.selected = quick_open
        .results
        .iter()
        .position(|result| matches!(result, QuickOpenResult::PropertyValue { property_key, property_value, .. } if property_key == "status" && property_value == "open"))
        .expect("non-empty PropertyValue result");
    assert!(matches!(
        quick_open.selected_result(),
        Some(QuickOpenResult::PropertyValue { property_key, property_value, .. })
            if property_key == "status" && property_value == "open"
    ));

    let handled = dispatch_quick_open_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut quick_open,
        workspace_dir.path(),
    );

    assert!(handled);
    assert!(!quick_open.is_open());
    assert!(matches!(
        executor.current_view_target(),
        crate::core::view_state::ViewTarget::PropertyValueTarget {
            property_key,
            property_value
        } if property_key == "status" && property_value == "open"
    ));
    assert_eq!(
        quick_open.recent_targets().first(),
        Some(&RecentTarget::PropertyValueTarget {
            property_key: "status".into(),
            property_value: "open".into(),
        })
    );
    assert!(
        executor
            .document
            .get_page(&PageKey::from_name("property:status/open"))
            .is_none()
    );
}

#[test]
fn quick_open_enter_opens_page_tag_value_as_property_value_target_without_creating_pages() {
    let (mut executor, mut runtime_state, link_index) = test_runtime_state_and_executor();
    let workspace_dir = tempfile::tempdir().unwrap();
    let mut quick_open = QuickOpenState::new(20);

    let page_key = PageKey::from_name("Alpha");
    executor.document.get_or_create_page("Alpha".to_string());
    executor
        .document
        .add_property_block(&page_key, "tags:: Meeting");
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    quick_open.open(&executor.document);
    {
        let index_ref = link_index.borrow();
        quick_open.set_input_with_index("meet".to_string(), &executor.document, Some(&index_ref));
    }

    let page_tag_index = quick_open
        .results
        .iter()
        .position(|result| {
            matches!(
                result,
                crate::ui::quick_open::QuickOpenResult::PageTagValue {
                    canonical_value,
                    ..
                } if canonical_value == "meeting"
            )
        })
        .expect("expected page-tag quick-open result");
    quick_open.selected = page_tag_index;

    let handled = dispatch_quick_open_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut quick_open,
        workspace_dir.path(),
    );

    assert!(handled);
    assert!(matches!(
        executor.current_view_target(),
        crate::core::view_state::ViewTarget::PropertyValueTarget {
            property_key,
            property_value
        } if property_key == "tags" && property_value == "meeting"
    ));
    assert!(
        executor
            .document
            .get_page(&PageKey::from_name("tag:meeting"))
            .is_none()
    );
    assert!(
        executor
            .document
            .get_page(&PageKey::from_name("property:tags/meeting"))
            .is_none()
    );
}

#[test]
fn quick_open_enter_page_tag_value_records_property_value_recent_target() {
    let (mut executor, mut runtime_state, link_index) = test_runtime_state_and_executor();
    let workspace_dir = tempfile::tempdir().unwrap();
    let mut quick_open = QuickOpenState::new(20);

    let page_key = PageKey::from_name("Alpha");
    executor.document.get_or_create_page("Alpha".to_string());
    executor
        .document
        .add_property_block(&page_key, "tags:: Meeting");
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    quick_open.open(&executor.document);
    {
        let index_ref = link_index.borrow();
        quick_open.set_input_with_index("meet".to_string(), &executor.document, Some(&index_ref));
    }

    quick_open.selected = quick_open
        .results
        .iter()
        .position(|result| {
            matches!(
                result,
                crate::ui::quick_open::QuickOpenResult::PageTagValue {
                    canonical_value,
                    ..
                } if canonical_value == "meeting"
            )
        })
        .expect("expected page-tag quick-open result");

    let handled = dispatch_quick_open_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut quick_open,
        workspace_dir.path(),
    );

    assert!(handled);
    assert!(matches!(
        quick_open.recent_targets().first(),
        Some(crate::core::workspace_ui_state::RecentTarget::PropertyValueTarget {
            property_key,
            property_value
        }) if property_key == "tags" && property_value == "meeting"
    ));
}

#[test]
fn quick_open_cursor_editing_inserts_and_deletes_at_current_position() {
    let (mut executor, mut runtime_state, link_index) = test_runtime_state_and_executor();
    let workspace_dir = tempfile::tempdir().unwrap();
    let mut quick_open = QuickOpenState::new(20);

    executor.document.get_or_create_page("Alpha".to_string());
    executor.document.get_or_create_page("Aloha".to_string());
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    quick_open.open(&executor.document);
    {
        let index_ref = link_index.borrow();
        quick_open.set_input_with_index("alxha".to_string(), &executor.document, Some(&index_ref));
    }

    assert_eq!(quick_open.input(), "alxha");
    assert_eq!(quick_open.input_cursor(), 5);

    assert!(dispatch_quick_open_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Left),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut quick_open,
        workspace_dir.path(),
    ));
    assert!(dispatch_quick_open_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Left),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut quick_open,
        workspace_dir.path(),
    ));
    assert!(dispatch_quick_open_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Left),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut quick_open,
        workspace_dir.path(),
    ));
    assert_eq!(quick_open.input_cursor(), 2);

    assert!(dispatch_quick_open_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Delete),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut quick_open,
        workspace_dir.path(),
    ));
    assert_eq!(quick_open.input(), "alha");
    assert_eq!(quick_open.input_cursor(), 2);

    assert!(dispatch_quick_open_key_event(
        &NormalizedKey::char('p'),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut quick_open,
        workspace_dir.path(),
    ));
    assert_eq!(quick_open.input(), "alpha");
    assert_eq!(quick_open.input_cursor(), 3);
    assert!(matches!(
        quick_open.selected_result(),
        Some(crate::ui::quick_open::QuickOpenResult::Page { display_name, .. })
            if display_name == "Alpha"
    ));

    assert!(dispatch_quick_open_key_event(
        &NormalizedKey::new(NormalizedKeyCode::Home, NormalizedModifiers::ctrl()),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut quick_open,
        workspace_dir.path(),
    ));
    assert_eq!(quick_open.input_cursor(), 3);

    assert!(dispatch_quick_open_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Home),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut quick_open,
        workspace_dir.path(),
    ));
    assert_eq!(quick_open.input_cursor(), 0);
}

#[test]
fn quick_open_shift_enter_opens_page_recent_and_journal_only_in_reference_pane() {
    let (mut executor, mut runtime_state, link_index) = test_runtime_state_and_executor();
    let workspace_dir = tempfile::tempdir().unwrap();
    let active_key = PageKey::from_name("Active");
    let page_key = PageKey::from_name("Reference");
    executor.document.get_or_create_page("Active".to_string());
    executor
        .document
        .get_or_create_page("Reference".to_string());
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(active_key.clone());
    executor.execute(Command::OpenInReferencePane {
        target: crate::core::view_state::ViewTarget::SinglePage(page_key.clone()),
    });
    let active_history = executor.navigation_history.clone();
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    let mut quick_open = QuickOpenState::new(20);
    quick_open.open(&executor.document);
    {
        let index_ref = link_index.borrow();
        quick_open.set_input_with_index(
            "Reference".to_string(),
            &executor.document,
            Some(&index_ref),
        );
    }
    assert!(dispatch_quick_open_key_event(
        &NormalizedKey::new(NormalizedKeyCode::Enter, NormalizedModifiers::shift()),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut quick_open,
        workspace_dir.path(),
    ));
    assert_eq!(
        executor.current_view_target(),
        crate::core::view_state::ViewTarget::SinglePage(active_key)
    );
    assert_eq!(executor.navigation_history, active_history);
    assert_eq!(
        executor.pane_state.reference().unwrap().target,
        crate::core::view_state::ViewTarget::SinglePage(page_key.clone())
    );

    quick_open.record_recent_target(crate::core::workspace_ui_state::RecentTarget::Page {
        page_key: page_key.clone(),
    });
    quick_open.open(&executor.document);
    assert!(dispatch_quick_open_key_event(
        &NormalizedKey::new(NormalizedKeyCode::Enter, NormalizedModifiers::shift()),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut quick_open,
        workspace_dir.path(),
    ));
    assert_eq!(
        executor.current_view_target(),
        crate::core::view_state::ViewTarget::SinglePage(PageKey::from_name("Active"))
    );
    assert_eq!(executor.navigation_history, active_history);

    let date = chrono::NaiveDate::from_ymd_opt(2025, 1, 15).unwrap();
    let journal_name = crate::core::journal::format_journal_filename(date);
    executor.document.get_or_create_page(journal_name.clone());
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);
    quick_open.open(&executor.document);
    {
        let index_ref = link_index.borrow();
        quick_open.set_input_with_index(journal_name, &executor.document, Some(&index_ref));
    }
    assert!(dispatch_quick_open_key_event(
        &NormalizedKey::new(NormalizedKeyCode::Enter, NormalizedModifiers::shift()),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut quick_open,
        workspace_dir.path(),
    ));
    assert_eq!(
        executor.current_view_target(),
        crate::core::view_state::ViewTarget::SinglePage(PageKey::from_name("Active"))
    );
    assert_eq!(executor.navigation_history, active_history);
    let reference = executor.pane_state.reference().unwrap();
    assert_eq!(
        reference.target,
        crate::core::view_state::ViewTarget::JournalStream
    );
    let stream = reference.state.journal_stream_state.as_ref().unwrap();
    assert_eq!(stream.anchor_date, date);
    assert_eq!(
        stream.loaded_range,
        crate::core::view_mode::DateRange::single(date)
    );

    quick_open.record_recent_target(crate::core::workspace_ui_state::RecentTarget::TasksOverview);
    quick_open.open(&executor.document);
    quick_open.results = vec![crate::ui::quick_open::QuickOpenResult::RecentTarget {
        display_name: "Tasks Overview".to_string(),
        target: crate::core::workspace_ui_state::RecentTarget::TasksOverview,
        origin_label: None,
    }];
    quick_open.selected = 0;
    assert!(dispatch_quick_open_key_event(
        &NormalizedKey::new(NormalizedKeyCode::Enter, NormalizedModifiers::shift()),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut quick_open,
        workspace_dir.path(),
    ));
    assert_eq!(
        executor.current_view_target(),
        crate::core::view_state::ViewTarget::SinglePage(PageKey::from_name("Active"))
    );
    assert_eq!(executor.navigation_history, active_history);
    assert_eq!(
        executor.pane_state.reference().unwrap().target,
        crate::core::view_state::ViewTarget::JournalStream
    );
}

#[test]
fn quick_open_shift_enter_missing_journal_refreshes_both_panes_once() {
    let (mut executor, mut runtime_state, link_index) = test_runtime_state_and_executor();
    let active_block = executor.cursor_block_id();
    executor
        .document
        .get_block_mut(&active_block)
        .unwrap()
        .insert_text(0, "needle");
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    for (pane_id, scroll_top) in [
        (crate::core::view_state::PaneId::Primary, 17),
        (crate::core::view_state::PaneId::Reference, 29),
    ] {
        let mut pane = executor.pane_state.pane(pane_id).unwrap().clone();
        pane.state.scroll_top = scroll_top;
        assert!(executor.pane_state.set_pane(pane_id, pane));
    }
    runtime_state.viewport.set_scroll_offset(17);
    runtime_state
        .viewport
        .cache_neighborhood(&PageKey::from_name("default"), vec![active_block]);
    runtime_state
        .reference_pane_render
        .viewport
        .cache_neighborhood(&PageKey::from_name("default"), vec![active_block]);
    assert!(runtime_state.page_search.open(&mut executor));
    assert!(runtime_state.page_search.insert_char('n', &mut executor));
    assert!(
        runtime_state
            .reference_pane_render
            .page_search
            .open(&mut executor)
    );
    assert!(
        runtime_state
            .reference_pane_render
            .page_search
            .insert_char('n', &mut executor)
    );
    assert!(
        runtime_state
            .reference_pane_render
            .page_search
            .insert_char('e', &mut executor)
    );
    runtime_state.viewport.set_focus(active_block);
    runtime_state
        .viewport
        .cache_neighborhood(&PageKey::from_name("default"), vec![active_block]);
    runtime_state
        .reference_pane_render
        .viewport
        .set_focus(active_block);
    runtime_state
        .reference_pane_render
        .viewport
        .cache_neighborhood(&PageKey::from_name("default"), vec![active_block]);
    seed_active_prepared_rows(&executor, &mut runtime_state);
    seed_inactive_prepared_rows(&executor, &mut runtime_state);
    assert!(runtime_state.prepared_rows_key.is_some());
    assert!(
        runtime_state
            .reference_pane_render
            .prepared_rows_key
            .is_some()
    );
    assert_eq!(runtime_state.page_search.query(), "n");
    assert_eq!(
        runtime_state.reference_pane_render.page_search.query(),
        "ne"
    );
    assert_eq!(runtime_state.page_search.match_count(), 1);
    assert_eq!(
        runtime_state
            .reference_pane_render
            .page_search
            .match_count(),
        1
    );

    let date = chrono::NaiveDate::from_ymd_opt(2025, 2, 3).unwrap();
    let journal_key = PageKey::from_name(&crate::core::journal::format_journal_filename(date));
    assert!(executor.document.get_page(&journal_key).is_none());
    let mut quick_open = QuickOpenState::new(20);
    quick_open.open(&executor.document);
    quick_open.results = vec![crate::ui::quick_open::QuickOpenResult::Page {
        display_name: "Missing Journal".to_string(),
        page_key: journal_key.clone(),
        origin_label: None,
        tier: 0,
    }];

    let workspace_dir = tempfile::tempdir().unwrap();
    assert!(dispatch_quick_open_key_event(
        &NormalizedKey::new(NormalizedKeyCode::Enter, NormalizedModifiers::shift()),
        &mut executor,
        &mut runtime_state,
        &link_index,
        &mut quick_open,
        workspace_dir.path(),
    ));

    assert_eq!(
        executor
            .document
            .get_page(&journal_key)
            .unwrap()
            .root_blocks
            .len(),
        1
    );
    assert!(runtime_state.prepared_rows_key.is_none());
    assert!(
        runtime_state
            .reference_pane_render
            .prepared_rows_key
            .is_none()
    );
    assert!(!runtime_state.viewport.has_cached_neighborhood());
    assert!(
        !runtime_state
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert_eq!(runtime_state.page_search.match_count(), 1);
    assert_eq!(runtime_state.page_search.query(), "n");
    assert_eq!(
        runtime_state
            .reference_pane_render
            .page_search
            .match_count(),
        0
    );
    assert_eq!(
        runtime_state.reference_pane_render.page_search.query(),
        "ne"
    );
    assert_eq!(executor.pane_state.primary().state.scroll_top, 17);
    let reference = executor.pane_state.reference().unwrap();
    assert_eq!(reference.state.scroll_top, 0);
    assert_eq!(
        reference.target,
        crate::core::view_state::ViewTarget::JournalStream
    );
}

#[test]
fn frontmatter_prefix_autocomplete_real_route_filters_navigates_and_accepts() {
    let (mut executor, mut runtime, index) = test_runtime_state_and_executor();
    let workspace = tempfile::tempdir().unwrap();
    let pages = workspace.path().join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    let page_file = pages.join("Prefix Roundtrip.md");
    std::fs::write(
        &page_file,
        "alias:: Adjacent\nstatus:: Keep\n- Existing content\n",
    )
    .unwrap();
    let config = AppConfig::default();
    executor.document = crate::core::persistence::load_document(workspace.path(), &config).unwrap();
    let page = PageKey::from_name("Prefix Roundtrip");
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(page.clone());
    let block = executor.document.add_property_block(&page, "").unwrap();
    for (name, text) in [("Known A", "status:: active"), ("Known B", "stage:: ready")] {
        let key = PageKey::from_name(name);
        executor.document.get_or_create_page(name.into());
        executor.document.add_property_block(&key, text);
    }
    crate::core::commands::test_helpers::set_cursor(&mut executor, block, 0);
    // The root runtime maps printable key events to InsertText commands; exercise that
    // production command seam here, then dispatch popup navigation through its handler.
    for ch in [':', ':', 's', 't', 'a'] {
        assert!(
            executor
                .execute(Command::InsertText {
                    text: ch.to_string()
                })
                .success
        );
    }
    index.borrow_mut().rebuild_from_document(&executor.document);
    let mut popup = PageLinkAutocompleteUiState::new();
    let mut render = false;
    for code in [NormalizedKeyCode::Down, NormalizedKeyCode::Up] {
        assert!(dispatch_page_link_autocomplete_key_event(
            &NormalizedKey::bare(code),
            &mut executor,
            &mut runtime,
            &index,
            &mut popup,
            &mut render,
        ));
    }
    assert_eq!(popup.selected, 0);
    assert!(dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &index,
        &mut popup,
        &mut render,
    ));
    assert_eq!(
        executor.document.get_block(&block).unwrap().text_content(),
        "stage:: "
    );
    crate::core::persistence::save_page(&mut executor.document, &page, workspace.path(), &config)
        .unwrap();
    let saved_markdown = std::fs::read_to_string(&page_file).unwrap();
    assert_eq!(
        saved_markdown,
        "alias:: Adjacent\nstatus:: Keep\nstage:: \n- Existing content\n"
    );

    let reloaded = crate::core::persistence::load_document(workspace.path(), &config).unwrap();
    let reloaded_page = reloaded.get_page(&page).unwrap();
    let ordered_lines = reloaded_page
        .root_blocks
        .iter()
        .filter_map(|id| reloaded.get_block(id))
        .map(|block| block.text_content())
        .collect::<Vec<_>>();
    assert_eq!(
        ordered_lines,
        [
            "alias:: Adjacent",
            "status:: Keep",
            "stage:: ",
            "Existing content"
        ]
    );
}

#[test]
fn frontmatter_prefix_escape_and_empty_enter_preserve_input_without_splitting() {
    for (query, escape) in [("sta", true), ("zzzz", false)] {
        let (mut executor, mut runtime, index) = test_runtime_state_and_executor();
        let page = PageKey::from_name("default");
        let block = executor.document.get_page(&page).unwrap().root_blocks[0];
        executor.document.get_block_mut(&block).unwrap().block_type =
            crate::core::document::BlockType::Property;
        crate::core::commands::test_helpers::set_cursor(&mut executor, block, 0);
        for ch in [':', ':'] {
            executor.execute(Command::InsertText {
                text: ch.to_string(),
            });
        }
        for ch in query.chars() {
            executor.execute(Command::InsertText {
                text: ch.to_string(),
            });
        }
        let mut popup = PageLinkAutocompleteUiState::new();
        let mut render = false;
        let typed = format!("::{query}");
        if escape {
            assert!(dispatch_page_link_autocomplete_key_event(
                &NormalizedKey::bare(NormalizedKeyCode::Escape),
                &mut executor,
                &mut runtime,
                &index,
                &mut popup,
                &mut render,
            ));
            assert_eq!(
                executor.document.get_block(&block).unwrap().text_content(),
                typed
            );
            executor.execute(Command::InsertText { text: "u".into() });
            executor.refresh_property_autocomplete();
            assert!(executor.property_autocomplete.is_none());
            assert_eq!(
                executor.document.get_block(&block).unwrap().text_content(),
                format!("{typed}u")
            );
        } else {
            let roots_before = executor.document.get_page(&page).unwrap().root_blocks.len();
            assert!(dispatch_page_link_autocomplete_key_event(
                &NormalizedKey::bare(NormalizedKeyCode::Enter),
                &mut executor,
                &mut runtime,
                &index,
                &mut popup,
                &mut render,
            ));
            assert_eq!(
                executor.document.get_block(&block).unwrap().text_content(),
                typed
            );
            assert_eq!(
                executor.document.get_page(&page).unwrap().root_blocks.len(),
                roots_before
            );
        }
    }
}

#[test]
fn content_key_dispatch_completes_continuation_and_undo_redo() {
    let (mut executor, mut runtime, index) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let source = executor
        .document
        .create_block_with_text("Source\nstatus:: open");
    executor.document.add_root_block_to_page(&page, source);
    let target = executor.document.create_block_with_text("Heading\n\nTail");
    executor.document.add_root_block_to_page(&page, target);
    crate::core::commands::test_helpers::set_cursor(&mut executor, target, "Heading\n".len());
    for ch in "::sta".chars() {
        executor.execute(Command::InsertText {
            text: ch.to_string(),
        });
    }
    assert_eq!(
        executor
            .content_block_key_autocomplete
            .as_ref()
            .unwrap()
            .query,
        "sta"
    );
    assert!(
        super::content_block_key_suggestions_for_state(
            &executor,
            executor.content_block_key_autocomplete.as_ref().unwrap(),
        )
        .contains(&"status".to_string())
    );
    let mut popup = PageLinkAutocompleteUiState::new();
    let mut should_render = false;
    assert!(dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &index,
        &mut popup,
        &mut should_render,
    ));
    let expected = "Heading\nstatus:: \nTail";
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        expected
    );
    assert!(
        matches!(executor.editor_mode(), EditorMode::Edit { cursor, .. }
        if cursor.block_id == target && cursor.byte_offset == "Heading\nstatus:: ".len())
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        "Heading\n::sta\nTail"
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        expected
    );
}

#[test]
fn content_key_first_line_dispatch_offers_only_template_and_undo_redo() {
    let (mut executor, mut runtime, index) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let source = executor.document.create_block_with_text(
        "Source\ntags:: t\nalias:: a\ndue:: yesterday\npriority:: high\nid:: hidden\ncollapsed:: true",
    );
    executor.document.add_root_block_to_page(&page, source);
    let target = executor.document.create_block_with_text("\nSibling");
    executor.document.add_root_block_to_page(&page, target);
    crate::core::commands::test_helpers::set_cursor(&mut executor, target, 0);
    for _ in 0..2 {
        executor.execute(Command::InsertText { text: ":".into() });
    }
    let state = executor.content_block_key_autocomplete.as_ref().unwrap();
    assert_eq!(
        super::content_block_key_suggestions_for_state(&executor, state),
        ["template"]
    );
    let mut popup = PageLinkAutocompleteUiState::new();
    let mut render = false;
    assert!(dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &index,
        &mut popup,
        &mut render,
    ));
    let completed = "template:: \nSibling";
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        completed
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        "::\nSibling"
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        completed
    );
}

#[test]
fn content_key_empty_result_enter_does_not_split_and_stale_command_does_not_mutate() {
    let (mut executor, mut runtime, index) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let target = executor
        .document
        .create_block_with_text("Heading\n\nSibling");
    executor.document.add_root_block_to_page(&page, target);
    crate::core::commands::test_helpers::set_cursor(&mut executor, target, "Heading\n".len());
    for ch in "::no-such-key".chars() {
        executor.execute(Command::InsertText {
            text: ch.to_string(),
        });
    }
    let before = executor.document.get_block(&target).unwrap().text_content();
    let undo_before = executor.undo_stack_len();
    let mut popup = PageLinkAutocompleteUiState::new();
    let mut render = false;
    assert!(dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &index,
        &mut popup,
        &mut render,
    ));
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        before
    );
    assert_eq!(executor.undo_stack_len(), undo_before);

    let (mut stale_executor, _stale_runtime, _stale_index) = test_runtime_state_and_executor();
    let stale_target = stale_executor.document.create_block_with_text("\nSibling");
    stale_executor
        .document
        .add_root_block_to_page(&page, stale_target);
    crate::core::commands::test_helpers::set_cursor(&mut stale_executor, stale_target, 0);
    for ch in "::ok".chars() {
        stale_executor.execute(Command::InsertText {
            text: ch.to_string(),
        });
    }
    let state = stale_executor
        .content_block_key_autocomplete
        .clone()
        .unwrap();
    stale_executor.execute(Command::MoveLeft);
    stale_executor.content_block_key_autocomplete = Some(state);
    let stale_before = stale_executor
        .document
        .get_block(&stale_target)
        .unwrap()
        .text_content();
    let stale_undo = stale_executor.undo_stack_len();
    let result = stale_executor.execute(Command::InsertContentBlockKeyAutocomplete {
        replacement: "template".into(),
    });
    assert!(!result.success);
    assert_eq!(
        stale_executor
            .document
            .get_block(&stale_target)
            .unwrap()
            .text_content(),
        stale_before
    );
    assert_eq!(stale_executor.undo_stack_len(), stale_undo);
}

#[test]
fn content_key_refresh_invalidates_same_length_external_text_before_enter() {
    let (mut executor, mut runtime, index) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let source = executor
        .document
        .create_block_with_text("Source\nstatus:: open");
    executor.document.add_root_block_to_page(&page, source);
    let target = executor
        .document
        .create_block_with_text("Heading\n\nSibling");
    executor.document.add_root_block_to_page(&page, target);
    crate::core::commands::test_helpers::set_cursor(&mut executor, target, "Heading\n".len());
    for ch in "::sta".chars() {
        executor.execute(Command::InsertText {
            text: ch.to_string(),
        });
    }
    let before_state = executor.content_block_key_autocomplete.clone().unwrap();
    executor.document.get_block_mut(&target).unwrap().text =
        crate::core::text::TextBuffer::from_str("Heading\n::foo\nSibling");
    executor.refresh_content_block_key_autocomplete(false);
    assert!(
        executor
            .content_block_key_autocomplete
            .as_ref()
            .is_some_and(|state| state.invalidated && state.query == before_state.query)
    );

    let before = executor.document.get_block(&target).unwrap().text_content();
    let undo_before = executor.undo_stack_len();
    let mut popup = PageLinkAutocompleteUiState::new();
    let mut render = false;
    assert!(dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &index,
        &mut popup,
        &mut render,
    ));
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        before
    );
    assert_eq!(executor.undo_stack_len(), undo_before);
}

#[test]
fn content_key_popup_repaints_reuse_complete_cached_pool() {
    let (mut executor, mut runtime, index) = test_runtime_state_and_executor();
    for number in 0..32 {
        let text = format!("Heading {number}\ncandidate_{number:03}:: value");
        let block = executor.document.create_block_with_text(&text);
        let page_name = format!("Source {number:03}");
        let page = PageKey::from_name(&page_name);
        executor.document.get_or_create_page(page_name);
        executor.document.add_root_block_to_page(&page, block);
    }
    let page = PageKey::from_name("default");
    let target = executor
        .document
        .create_block_with_text("Heading\n\nSibling");
    executor.document.add_root_block_to_page(&page, target);
    crate::core::commands::test_helpers::set_cursor(&mut executor, target, "Heading\n".len());
    executor.execute(Command::InsertText { text: ":".into() });
    executor.execute(Command::InsertText { text: ":".into() });
    assert_eq!(
        executor.document.content_block_key_collection_count.get(),
        1,
        "collection count after :: trigger"
    );

    let mut lines =
        assert_split_render_contains(&mut executor, &mut runtime, &index, "candidate_000", "");
    assert_eq!(
        executor.document.content_block_key_collection_count.get(),
        1,
        "collection count after first paint"
    );
    for ch in "candidate_".chars() {
        executor.execute(Command::InsertText {
            text: ch.to_string(),
        });
        assert_eq!(
            executor.document.content_block_key_collection_count.get(),
            1,
            "collection count after typing {ch:?} before paint"
        );
        lines =
            assert_split_render_contains(&mut executor, &mut runtime, &index, "candidate_000", "");
        assert_eq!(
            executor.document.content_block_key_collection_count.get(),
            1
        );
    }
    let visible = lines
        .iter()
        .filter(|line| line.contains("│candidate_"))
        .count();
    assert!(
        visible > 0 && visible <= 10,
        "visible content-key rows: {visible}; {lines:?}"
    );
    for ch in "031".chars() {
        executor.execute(Command::InsertText {
            text: ch.to_string(),
        });
        lines =
            assert_split_render_contains(&mut executor, &mut runtime, &index, "│candidate_", "");
        assert_eq!(
            executor.document.content_block_key_collection_count.get(),
            1
        );
    }
    assert!(lines.iter().any(|line| line.contains("candidate_031")));
}

#[test]
fn content_key_dispatch_navigation_enter_and_escape_suppression() {
    let (mut executor, mut runtime, index) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let source = executor.document.create_block_with_text(
        "Source\ntags:: used\nalias:: used\nid:: hidden\ncollapsed:: hidden",
    );
    executor.document.add_root_block_to_page(&page, source);
    let target = executor.document.create_block_with_text("Heading\n\nTail");
    executor.document.add_root_block_to_page(&page, target);
    crate::core::commands::test_helpers::set_cursor(&mut executor, target, "Heading\n".len());
    for ch in "::".chars() {
        executor.execute(Command::InsertText {
            text: ch.to_string(),
        });
    }
    let suggestions = super::content_block_key_suggestions_for_state(
        &executor,
        executor.content_block_key_autocomplete.as_ref().unwrap(),
    );
    assert!(suggestions.contains(&"tags".to_owned()));
    assert!(suggestions.contains(&"alias".to_owned()));
    assert!(
        !suggestions
            .iter()
            .any(|key| key == "id" || key == "collapsed")
    );
    let mut popup = PageLinkAutocompleteUiState::new();
    let mut render = false;
    for code in [
        NormalizedKeyCode::Down,
        NormalizedKeyCode::Up,
        NormalizedKeyCode::Up,
        NormalizedKeyCode::Enter,
    ] {
        assert!(dispatch_page_link_autocomplete_key_event(
            &NormalizedKey::bare(code),
            &mut executor,
            &mut runtime,
            &index,
            &mut popup,
            &mut render
        ));
    }
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        "Heading\ntemplate:: \nTail"
    );
    let (mut executor, mut runtime, index) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let source = executor
        .document
        .create_block_with_text("Source\ntags:: used\nalias:: used");
    executor.document.add_root_block_to_page(&page, source);
    let target = executor.document.create_block_with_text("Heading\n\nTail");
    executor.document.add_root_block_to_page(&page, target);
    crate::core::commands::test_helpers::set_cursor(&mut executor, target, "Heading\n".len());
    for ch in "::ta".chars() {
        executor.execute(Command::InsertText {
            text: ch.to_string(),
        });
    }
    assert!(dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &index,
        &mut popup,
        &mut render,
    ));
    assert!(
        executor
            .document
            .get_block(&target)
            .unwrap()
            .text_content()
            .contains("tags:: ")
    );

    let (mut executor, mut runtime, index) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let target = executor.document.create_block_with_text("Heading\n\nTail");
    executor.document.add_root_block_to_page(&page, target);
    crate::core::commands::test_helpers::set_cursor(&mut executor, target, "Heading\n".len());
    for ch in "::".chars() {
        executor.execute(Command::InsertText {
            text: ch.to_string(),
        });
    }
    let mut popup = PageLinkAutocompleteUiState::new();
    let mut render = false;
    assert!(dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Escape),
        &mut executor,
        &mut runtime,
        &index,
        &mut popup,
        &mut render
    ));
    executor.execute(Command::InsertText { text: "x".into() });
    assert!(executor.content_block_key_autocomplete.is_none());
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        "Heading\n::x\nTail"
    );
}

#[test]
fn content_key_dispatch_offers_task_keys_only_on_task_continuations() {
    for status in ["TODO", "DOING", "DONE"] {
        for property in ["due", "priority"] {
            let (mut executor, mut runtime, index) = test_runtime_state_and_executor();
            let page = PageKey::from_name("default");
            let target = executor
                .document
                .create_block_with_text(&format!("{status} task\n\nTail"));
            executor.document.add_root_block_to_page(&page, target);
            crate::core::commands::test_helpers::set_cursor(
                &mut executor,
                target,
                format!("{status} task\n").len(),
            );
            for ch in format!("::{property}").chars() {
                executor.execute(Command::InsertText {
                    text: ch.to_string(),
                });
            }
            let mut popup = PageLinkAutocompleteUiState::new();
            let mut render = false;
            assert!(dispatch_page_link_autocomplete_key_event(
                &NormalizedKey::bare(NormalizedKeyCode::Enter),
                &mut executor,
                &mut runtime,
                &index,
                &mut popup,
                &mut render
            ));
            assert!(
                executor
                    .document
                    .get_block(&target)
                    .unwrap()
                    .text_content()
                    .contains(&format!("{property}:: "))
            );
        }
    }
    let (mut executor, mut runtime, index) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let target = executor.document.create_block_with_text("Heading\n\nTail");
    executor.document.add_root_block_to_page(&page, target);
    crate::core::commands::test_helpers::set_cursor(&mut executor, target, "Heading\n".len());
    for ch in "::due".chars() {
        executor.execute(Command::InsertText {
            text: ch.to_string(),
        });
    }
    let before = executor.document.get_block(&target).unwrap().text_content();
    let mut popup = PageLinkAutocompleteUiState::new();
    let mut render = false;
    assert!(dispatch_page_link_autocomplete_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &index,
        &mut popup,
        &mut render
    ));
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        before
    );
}

#[test]
fn quick_open_of_an_existing_page_leaves_it_clean() {
    let (mut executor, mut runtime, index, workspace, mut picker) = stale_scroll_quick_open_setup();
    executor.document.clear_all_dirty_flags();
    picker.set_input_with_index("Beta".into(), &executor.document, Some(&index.borrow()));

    open_selected_quick_open(
        &mut executor,
        &mut runtime,
        &index,
        &mut picker,
        workspace.path(),
    );

    assert_eq!(
        executor.current_view_target(),
        ViewTarget::SinglePage(PageKey::from_name("Beta"))
    );
    assert_eq!(executor.document.dirty_page_count(), 0);
}
