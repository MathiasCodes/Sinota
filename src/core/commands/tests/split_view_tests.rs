use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::cursor::Cursor;
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
use crate::core::view_mode::{DateRange, SinglePageCursorContext, StreamCursorContext, ViewMode};
use crate::core::view_state::{JournalStreamViewState, PaneId, ViewState, ViewTarget};
use chrono::{NaiveDate, TimeZone, Utc};
use std::cell::RefCell;
use std::rc::Rc;

fn split_view_executor() -> CommandExecutor {
    CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000)
}

fn primary_stream_context(executor: &CommandExecutor) -> StreamCursorContext {
    executor
        .pane_state
        .primary()
        .state
        .journal_stream_state
        .as_ref()
        .unwrap()
        .stream_cursor_context
        .clone()
}

fn open_primary_page(executor: &mut CommandExecutor, name: &str) {
    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: name.to_string(),
            })
            .success
    );
}

fn actionable_single_page_backlink_executor() -> (
    CommandExecutor,
    PageKey,
    PageKey,
    crate::core::document::BlockId,
) {
    let mut executor = split_view_executor();
    let host = PageKey::from_name("Host");
    let source = PageKey::from_name("Source");
    executor.document.get_or_create_page("Host".to_string());
    executor.document.get_or_create_page("Source".to_string());
    let host_block = executor.document.create_block_with_text("host");
    executor.document.add_root_block_to_page(&host, host_block);
    let source_block = executor.document.create_block_with_text("See [[Host]]");
    executor
        .document
        .add_root_block_to_page(&source, source_block);
    executor.rebuild_link_index();
    open_primary_page(&mut executor, "Host");
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(source_block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    executor.set_single_page_cursor_context(SinglePageCursorContext::Backlinks);
    executor.save_current_view_state(7);
    (executor, host, source, source_block)
}

#[test]
fn pck11a_reference_single_page_backlink_reveals_exact_source() {
    let (mut legacy_executor, host, source, source_block) =
        actionable_single_page_backlink_executor();
    let host_block = legacy_executor
        .document
        .get_page(&host)
        .unwrap()
        .root_blocks[0];
    legacy_executor.editor_mode = EditorMode::Select {
        selected_block: Some(host_block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    legacy_executor.set_single_page_cursor_context(SinglePageCursorContext::MainContent);
    let unchanged_target = legacy_executor.current_view_target();
    let unchanged_history = legacy_executor.navigation_history.clone();
    assert!(!legacy_executor.has_pane_capable_selected_source());
    assert!(
        !legacy_executor
            .execute(Command::OpenSelectedSourceInReferencePane)
            .success
    );
    assert_eq!(legacy_executor.current_view_target(), unchanged_target);
    assert_eq!(legacy_executor.navigation_history, unchanged_history);
    assert!(legacy_executor.pane_state.reference().is_none());
    assert_eq!(legacy_executor.selected_block(), Some(host_block));
    assert_eq!(
        legacy_executor.single_page_cursor_context(),
        SinglePageCursorContext::MainContent
    );

    legacy_executor.editor_mode = EditorMode::Select {
        selected_block: Some(source_block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    legacy_executor.set_single_page_cursor_context(SinglePageCursorContext::MainContent);
    assert!(legacy_executor.has_pane_capable_selected_source());
    assert!(
        legacy_executor
            .execute(Command::OpenSelectedSourceInReferencePane)
            .success
    );
    assert_eq!(
        legacy_executor.pane_state.reference().unwrap().target,
        ViewTarget::SinglePage(source)
    );

    let (mut executor, host, source, source_block) = actionable_single_page_backlink_executor();
    let history = executor.navigation_history.clone();
    let result = executor.execute(Command::OpenActionableTargetInReferencePane);
    assert!(result.success);
    assert_eq!(executor.current_view_target(), ViewTarget::SinglePage(host));
    assert_eq!(executor.navigation_history, history);
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::Backlinks
    );
    let reference = executor.pane_state.reference().unwrap();
    assert_eq!(reference.target, ViewTarget::SinglePage(source));
    assert_eq!(reference.state.source_reveal_block, Some(source_block));
    assert_eq!(reference.state.editor_mode.selected_block(), None);
}

#[test]
fn pck11a_reference_journal_stream_backlink_preserves_active_stream() {
    let (mut executor, host, source, source_block) = actionable_single_page_backlink_executor();
    let date = NaiveDate::from_ymd_opt(2026, 1, 2).unwrap();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: date,
        loaded_range: DateRange::new(date, date),
    };
    executor.set_stream_cursor_context(StreamCursorContext::Backlinks {
        host_page_key: host.clone(),
    });
    let active_mode = executor.editor_mode().clone();
    assert!(
        executor
            .execute(Command::OpenActionableTargetInReferencePane)
            .success
    );
    assert_eq!(executor.editor_mode(), active_mode);
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::Backlinks {
            host_page_key: host
        }
    );
    let reference = executor.pane_state.reference().unwrap();
    assert_eq!(reference.target, ViewTarget::SinglePage(source));
    assert_eq!(reference.state.source_reveal_block, Some(source_block));
}

#[test]
fn pck11a_reference_journal_source_uses_reference_stream() {
    let (mut executor, host, _, _) = actionable_single_page_backlink_executor();
    let source_date = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    let source = PageKey::from_name(&crate::core::journal::format_journal_filename(source_date));
    executor
        .document
        .get_or_create_page(source.as_str().to_string());
    let source_block = executor.document.create_block_with_text("See [[Host]]");
    executor
        .document
        .add_root_block_to_page(&source, source_block);
    executor.rebuild_link_index();
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(source_block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    executor.set_single_page_cursor_context(SinglePageCursorContext::Backlinks);
    assert!(
        executor
            .execute(Command::OpenActionableTargetInReferencePane)
            .success
    );
    assert_eq!(executor.current_view_target(), ViewTarget::SinglePage(host));
    let reference = executor.pane_state.reference().unwrap();
    assert_eq!(reference.target, ViewTarget::JournalStream);
    assert_eq!(reference.state.source_reveal_block, Some(source_block));
}

#[test]
fn pck11a_reference_after_focus_switch_updates_only_inactive_pane() {
    let (mut executor, host, source, source_block) = actionable_single_page_backlink_executor();
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    assert!(executor.execute(Command::FocusOtherPane).success);
    assert_eq!(executor.pane_state.active_pane(), PaneId::Reference);
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::SinglePage(host.clone())
    );
    assert!(executor.execute(Command::End).success);
    assert_eq!(executor.selected_block(), Some(source_block));
    assert_eq!(
        executor.single_page_cursor_context(),
        SinglePageCursorContext::Backlinks
    );
    assert!(executor.has_actionable_target());
    assert!(
        executor
            .execute(Command::OpenActionableTargetInReferencePane)
            .success
    );
    assert_eq!(executor.pane_state.active_pane(), PaneId::Reference);
    assert_eq!(executor.current_view_target(), ViewTarget::SinglePage(host));
    assert_eq!(
        executor.pane_state.primary().target,
        ViewTarget::SinglePage(source)
    );
    assert_eq!(
        executor.pane_state.primary().state.source_reveal_block,
        Some(source_block)
    );
}

#[test]
fn reference_opening_preserves_active_focus_and_updates_only_reference_history() {
    let mut executor = split_view_executor();
    open_primary_page(&mut executor, "Primary");
    let primary_target = executor.current_view_target();
    let primary_history = executor.navigation_history.clone();

    assert!(
        executor
            .execute(Command::OpenInReferencePane {
                target: ViewTarget::SinglePage(PageKey::from_name("Reference A")),
            })
            .success
    );
    assert_eq!(executor.pane_state.active_pane(), PaneId::Primary);
    assert_eq!(executor.current_view_target(), primary_target);
    assert_eq!(executor.navigation_history, primary_history);

    assert!(
        executor
            .execute(Command::OpenInReferencePane {
                target: ViewTarget::SinglePage(PageKey::from_name("Reference B")),
            })
            .success
    );
    let reference = executor.pane_state.reference().unwrap();
    assert_eq!(
        reference.target,
        ViewTarget::SinglePage(PageKey::from_name("Reference B"))
    );
    assert!(reference.navigation_history.can_go_back());
    assert_eq!(executor.current_view_target(), primary_target);
    assert_eq!(executor.navigation_history, primary_history);
}

#[test]
fn reference_scroll_commands_change_only_the_inactive_pane_scroll() {
    let mut executor = split_view_executor();
    open_primary_page(&mut executor, "Primary");
    executor.execute(Command::OpenInReferencePane {
        target: ViewTarget::SinglePage(PageKey::from_name("Reference")),
    });
    let active_target = executor.current_view_target();
    let active_mode = executor.editor_mode().clone();

    assert!(executor.execute(Command::ScrollReferencePaneDown).success);
    assert_eq!(executor.pane_state.reference().unwrap().state.scroll_top, 3);
    assert_eq!(executor.current_view_target(), active_target);
    assert_eq!(executor.editor_mode(), active_mode.clone());

    assert!(executor.execute(Command::ScrollReferencePaneUp).success);
    assert_eq!(executor.pane_state.reference().unwrap().state.scroll_top, 0);
    assert_eq!(executor.current_view_target(), active_target);
    assert_eq!(executor.editor_mode(), active_mode);
}

#[test]
fn inactive_journal_stream_boundary_loading_extends_only_reference_pane_in_both_directions() {
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 31, 12, 0, 0).unwrap()
    }

    let mut executor = split_view_executor();
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();
    open_primary_page(&mut executor, "Primary");
    let primary_target = executor.current_view_target();
    let primary_mode = executor.editor_mode().clone();
    let old_date = NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
    let start = NaiveDate::from_ymd_opt(2025, 12, 10).unwrap();
    let end = NaiveDate::from_ymd_opt(2025, 12, 11).unwrap();
    for date in [old_date, start, end] {
        executor
            .document
            .get_or_create_page(crate::core::journal::format_journal_filename(date));
    }
    executor.execute(Command::OpenInReferencePane {
        target: ViewTarget::JournalStream,
    });
    let mut reference = executor.pane_state.reference().unwrap().clone();
    reference.state = ViewState::new(reference.state.editor_mode.clone(), 0, None)
        .with_journal_stream_state(Some(JournalStreamViewState {
            anchor_date: end,
            loaded_range: DateRange::new(start, end),
            stream_cursor_context: crate::core::view_mode::StreamCursorContext::MainContent,
        }));
    assert!(executor.pane_state.set_pane(PaneId::Reference, reference));

    assert!(
        executor
            .extend_inactive_stream_for_viewport(
                0,
                10,
                100,
                crate::core::commands::types::BoundaryDirection::Newest,
            )
            .success
    );
    let reference_range = executor
        .pane_state
        .reference()
        .unwrap()
        .state
        .journal_stream_state
        .as_ref()
        .unwrap()
        .loaded_range
        .clone();
    assert!(reference_range.end > end);
    assert_eq!(executor.current_view_target(), primary_target);
    assert_eq!(executor.editor_mode(), primary_mode);

    assert!(
        executor
            .extend_inactive_stream_for_viewport(
                90,
                10,
                100,
                crate::core::commands::types::BoundaryDirection::Oldest,
            )
            .success
    );
    let reference_range = &executor
        .pane_state
        .reference()
        .unwrap()
        .state
        .journal_stream_state
        .as_ref()
        .unwrap()
        .loaded_range;
    assert_eq!(reference_range.start, old_date);
    assert_eq!(executor.current_view_target(), primary_target);
    assert_eq!(executor.editor_mode(), primary_mode);
}

#[test]
fn dual_journal_stream_panes_restore_independent_runtime_ranges_scrolls_and_contexts() {
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 31, 12, 0, 0).unwrap()
    }

    let mut executor = split_view_executor();
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();
    let primary_anchor = NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let reference_anchor = NaiveDate::from_ymd_opt(2025, 12, 10).unwrap();
    let primary_range = DateRange::new(
        NaiveDate::from_ymd_opt(2025, 12, 15).unwrap(),
        primary_anchor,
    );
    let reference_range = DateRange::new(
        NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(),
        reference_anchor,
    );
    let backlink_host = PageKey::from_name("2025_12_20");
    executor
        .document
        .get_or_create_page(crate::core::journal::format_journal_filename(
            NaiveDate::from_ymd_opt(2025, 11, 30).unwrap(),
        ));

    executor.view_mode = ViewMode::JournalStream {
        anchor_date: primary_anchor,
        loaded_range: primary_range.clone(),
    };
    let backlink_source = PageKey::from_name("2025_11_30");
    let backlink_block = executor
        .document
        .create_block_with_text("See [[2025_12_20]]");
    executor
        .document
        .add_root_block_to_page(&backlink_source, backlink_block);
    executor.rebuild_link_index();
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(backlink_block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    executor.set_stream_cursor_context(StreamCursorContext::Backlinks {
        host_page_key: backlink_host.clone(),
    });
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    executor.save_current_view_state(17);
    let mut primary = executor.pane_state.primary().clone();
    primary.state.scroll_top = 17;
    assert!(executor.pane_state.set_pane(PaneId::Primary, primary));
    let mut reference = executor.pane_state.reference().unwrap().clone();
    reference.state.scroll_top = 41;
    reference.state.journal_stream_state = Some(JournalStreamViewState {
        anchor_date: reference_anchor,
        loaded_range: reference_range.clone(),
        stream_cursor_context: StreamCursorContext::MainContent,
    });
    assert!(executor.pane_state.set_pane(PaneId::Reference, reference));

    assert!(
        executor
            .extend_inactive_stream_for_viewport(
                90,
                10,
                100,
                crate::core::commands::types::BoundaryDirection::Oldest
            )
            .success
    );
    let primary = executor.pane_state.primary();
    assert_eq!(primary.state.scroll_top, 17);
    assert_eq!(
        primary
            .state
            .journal_stream_state
            .as_ref()
            .unwrap()
            .loaded_range,
        primary_range
    );
    assert_eq!(
        primary
            .state
            .journal_stream_state
            .as_ref()
            .unwrap()
            .stream_cursor_context,
        StreamCursorContext::Backlinks {
            host_page_key: backlink_host.clone()
        }
    );

    assert!(executor.execute(Command::FocusOtherPane).success);
    assert_eq!(executor.current_view_target(), ViewTarget::JournalStream);
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );
    assert_eq!(
        executor.view_mode,
        ViewMode::JournalStream {
            anchor_date: reference_anchor,
            loaded_range: DateRange::new(
                NaiveDate::from_ymd_opt(2025, 11, 30).unwrap(),
                reference_anchor,
            ),
        }
    );
    // Focus moved away, so `set_active_pane` cleared the primary pane's
    // selection; its stored stream context is still its own.
    assert_eq!(
        primary_stream_context(&executor),
        StreamCursorContext::Backlinks {
            host_page_key: backlink_host.clone(),
        }
    );
    assert!(executor.execute(Command::FocusOtherPane).success);
    assert_eq!(executor.pane_state.primary().state.scroll_top, 17);
    // Returning with no selected block leaves the Backlinks context without a
    // rendered backlink row, so restore resets it to MainContent.
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );
}

#[test]
fn toggle_journal_stream_restores_only_the_active_panes_saved_stream_state() {
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 31, 12, 0, 0).unwrap()
    }

    let mut executor = split_view_executor();
    executor.now_fn = fixed_now;
    executor.journal_tz = chrono::FixedOffset::east_opt(0).unwrap();
    let primary_anchor = NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let reference_anchor = NaiveDate::from_ymd_opt(2025, 12, 10).unwrap();
    let primary_range = DateRange::new(
        NaiveDate::from_ymd_opt(2025, 12, 15).unwrap(),
        primary_anchor,
    );
    let reference_range = DateRange::new(
        NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(),
        reference_anchor,
    );
    let primary_page = PageKey::from_name(&crate::core::journal::format_journal_filename(
        primary_anchor,
    ));
    let primary_block = executor.document.create_block();
    executor
        .document
        .get_or_create_page(primary_page.as_str().to_string());
    assert!(
        executor
            .document
            .add_root_block_to_page(&primary_page, primary_block)
    );

    executor.view_mode = ViewMode::JournalStream {
        anchor_date: primary_anchor,
        loaded_range: primary_range.clone(),
    };
    let backlink_source = PageKey::from_name("2025_12_01");
    executor
        .document
        .get_or_create_page(backlink_source.as_str().to_string());
    let primary_backlink = executor
        .document
        .create_block_with_text(&format!("See [[{}]]", primary_page.as_str()));
    executor
        .document
        .add_root_block_to_page(&backlink_source, primary_backlink);
    let reference_host = PageKey::from_name(&crate::core::journal::format_journal_filename(
        reference_anchor,
    ));
    let reference_backlink = executor
        .document
        .create_block_with_text(&format!("See [[{}]]", reference_host.as_str()));
    executor
        .document
        .add_root_block_to_page(&backlink_source, reference_backlink);
    executor.rebuild_link_index();
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(primary_backlink),
        multi_block_selection: None,
        table_row_selection: None,
    };
    executor.set_stream_cursor_context(StreamCursorContext::Backlinks {
        host_page_key: primary_page.clone(),
    });
    executor.save_current_view_state(17);

    // Leave the primary stream through the real toggle so its stream state is
    // saved in the primary pane's history while its active target becomes normal.
    assert!(executor.execute(Command::ToggleJournalStream).success);
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::SinglePage(primary_page.clone())
    );

    assert!(
        executor
            .execute(Command::OpenInReferencePane {
                target: ViewTarget::JournalStream,
            })
            .success
    );
    let mut reference = executor.pane_state.reference().unwrap().clone();
    let reference_mode = EditorMode::Select {
        selected_block: Some(reference_backlink),
        multi_block_selection: None,
        table_row_selection: None,
    };
    reference.state = ViewState::new(reference_mode, 41, None).with_journal_stream_state(Some(
        JournalStreamViewState {
            anchor_date: reference_anchor,
            loaded_range: reference_range.clone(),
            stream_cursor_context: StreamCursorContext::Backlinks {
                host_page_key: reference_host.clone(),
            },
        },
    ));
    assert!(
        executor
            .pane_state
            .set_pane(PaneId::Reference, reference.clone())
    );
    // This reproduces the legacy shared-target record that previously won the
    // active toggle restoration race.
    executor
        .view_state_store
        .insert(ViewTarget::JournalStream, reference.state.clone());

    let result = executor.execute(Command::ToggleJournalStream);
    assert!(result.success);
    assert_eq!(result.restored_scroll_top, Some(17));
    assert_eq!(
        executor.view_mode,
        ViewMode::JournalStream {
            anchor_date: primary_anchor,
            loaded_range: primary_range.clone(),
        }
    );
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::Backlinks {
            host_page_key: primary_page.clone(),
        }
    );
    assert_eq!(executor.pane_state.primary().state.scroll_top, 17);
    assert_eq!(
        executor
            .pane_state
            .reference()
            .unwrap()
            .state
            .journal_stream_state
            .as_ref()
            .unwrap()
            .loaded_range,
        reference_range
    );

    assert!(executor.execute(Command::FocusOtherPane).success);
    assert_eq!(executor.pane_state.active_pane(), PaneId::Reference);
    assert_eq!(executor.pane_state.primary().state.scroll_top, 17);
    assert_eq!(
        executor.pane_state.reference().unwrap().state.scroll_top,
        41
    );
    assert_eq!(
        executor.view_mode,
        ViewMode::JournalStream {
            anchor_date: reference_anchor,
            loaded_range: reference_range,
        }
    );
    // The reference pane was inactive, so `set_active_pane` cleared its
    // selection; with no backlink row selected its context is reset.
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );
    assert!(executor.execute(Command::FocusOtherPane).success);
    assert_eq!(executor.pane_state.active_pane(), PaneId::Primary);
    assert_eq!(executor.pane_state.primary().state.scroll_top, 17);
    // Same for the primary pane after it was inactive.
    assert_eq!(
        executor.stream_cursor_context(),
        &StreamCursorContext::MainContent
    );
    assert_eq!(
        executor.pane_state.reference().unwrap().state.scroll_top,
        41
    );
}

#[test]
fn focus_switch_keeps_targets_and_histories_then_navigation_is_pane_local() {
    let mut executor = split_view_executor();
    open_primary_page(&mut executor, "Primary");
    let primary_target = executor.current_view_target();
    let primary_history = executor.navigation_history.clone();
    executor.execute(Command::OpenInReferencePane {
        target: ViewTarget::SinglePage(PageKey::from_name("Reference A")),
    });
    executor.execute(Command::OpenInReferencePane {
        target: ViewTarget::SinglePage(PageKey::from_name("Reference B")),
    });
    let reference_target = executor.pane_state.reference().unwrap().target.clone();
    let reference_history = executor
        .pane_state
        .reference()
        .unwrap()
        .navigation_history
        .clone();

    assert!(executor.execute(Command::FocusOtherPane).success);
    assert_eq!(executor.pane_state.active_pane(), PaneId::Reference);
    assert_eq!(executor.current_view_target(), reference_target);
    assert_eq!(executor.navigation_history, reference_history);
    assert!(matches!(executor.editor_mode(), EditorMode::Select { .. }));
    assert_eq!(executor.pane_state.primary().target, primary_target);
    assert_eq!(
        executor.pane_state.primary().navigation_history,
        primary_history
    );

    assert!(executor.execute(Command::NavigateBack).success);
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::SinglePage(PageKey::from_name("Reference A"))
    );
    assert!(executor.execute(Command::NavigateForward).success);
    assert_eq!(executor.current_view_target(), reference_target);

    assert!(executor.execute(Command::FocusOtherPane).success);
    assert_eq!(executor.pane_state.active_pane(), PaneId::Primary);
    assert_eq!(executor.current_view_target(), primary_target);
    assert_eq!(executor.navigation_history, primary_history);
}

#[test]
fn focus_switch_returns_destination_pane_scroll_offset() {
    let mut executor = split_view_executor();
    open_primary_page(&mut executor, "Primary");
    executor.execute(Command::OpenInReferencePane {
        target: ViewTarget::SinglePage(PageKey::from_name("Reference")),
    });

    let mut primary = executor.pane_state.primary().clone();
    primary.state.scroll_top = 17;
    let primary_target = primary.target.clone();
    let primary_state = primary.state.clone();
    assert!(executor.pane_state.set_pane(PaneId::Primary, primary));
    executor
        .view_state_store
        .insert(primary_target, primary_state);
    let mut reference = executor.pane_state.reference().unwrap().clone();
    reference.state.scroll_top = 43;
    assert!(executor.pane_state.set_pane(PaneId::Reference, reference));

    let result = executor.execute(Command::FocusOtherPane);
    assert!(result.success);
    assert_eq!(result.restored_scroll_top, Some(43));

    let result = executor.execute(Command::FocusOtherPane);
    assert!(result.success);
    assert_eq!(result.restored_scroll_top, Some(17));
}

#[test]
fn close_reference_pane_retains_active_target_without_discarding_document_state() {
    let mut executor = split_view_executor();
    open_primary_page(&mut executor, "Primary");
    executor.execute(Command::OpenInReferencePane {
        target: ViewTarget::SinglePage(PageKey::from_name("Reference")),
    });
    assert!(executor.execute(Command::FocusOtherPane).success);
    let active_target = executor.current_view_target();
    let block_id = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&PageKey::from_name("Reference"), block_id);
    executor
        .document
        .get_block_mut(&block_id)
        .unwrap()
        .insert_text(0, "shared edit");

    assert!(executor.execute(Command::CloseReferencePane).success);
    assert_eq!(executor.pane_state.active_pane(), PaneId::Primary);
    assert!(executor.pane_state.reference().is_none());
    assert_eq!(executor.current_view_target(), active_target);
    assert_eq!(executor.pane_state.primary().target, active_target);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "shared edit"
    );
}

#[test]
fn opening_current_target_in_reference_pane_keeps_single_pane_history_behavior() {
    let mut executor = split_view_executor();
    open_primary_page(&mut executor, "Primary");
    let active_target = executor.current_view_target();
    let active_history = executor.navigation_history.clone();

    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    assert_eq!(executor.pane_state.active_pane(), PaneId::Primary);
    assert_eq!(executor.current_view_target(), active_target);
    assert_eq!(executor.navigation_history, active_history);
    assert_eq!(
        executor.pane_state.reference().unwrap().target,
        active_target
    );
}

#[test]
fn explicit_reference_open_on_backlink_reveals_source_without_active_input() {
    let mut executor = split_view_executor();
    open_primary_page(&mut executor, "Primary");
    let active_target = executor.current_view_target();
    let source_page = PageKey::from_name("Source");
    executor.document.get_or_create_page("Source".to_string());
    let source_block = executor.document.create_block_with_text("[[Primary]]");
    assert!(
        executor
            .document
            .add_root_block_to_page(&source_page, source_block)
    );
    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(source_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    executor.set_single_page_cursor_context(SinglePageCursorContext::Backlinks);

    assert!(
        executor
            .execute(Command::OpenSelectedSourceInReferencePane)
            .success
    );

    assert_eq!(executor.current_view_target(), active_target);
    let reference = executor.pane_state.reference().expect("reference pane");
    assert_eq!(reference.target, ViewTarget::SinglePage(source_page));
    assert_eq!(reference.state.source_reveal_block, Some(source_block));
    assert_eq!(reference.state.editor_mode.selected_block(), None);
}

#[test]
fn opening_target_in_reference_pane_after_focus_switch_updates_only_inactive_pane() {
    let mut executor = split_view_executor();
    open_primary_page(&mut executor, "Primary");
    executor.execute(Command::OpenInReferencePane {
        target: ViewTarget::SinglePage(PageKey::from_name("Reference")),
    });
    assert!(executor.execute(Command::FocusOtherPane).success);

    let active_target = executor.current_view_target();
    let active_history = executor.navigation_history.clone();
    let active_pane = executor.pane_state.reference().unwrap().clone();
    let inactive_pane = executor.pane_state.primary().clone();
    let target = ViewTarget::SinglePage(PageKey::from_name("New Primary"));

    assert!(
        executor
            .execute(Command::OpenInReferencePane {
                target: target.clone(),
            })
            .success
    );

    assert_eq!(executor.pane_state.active_pane(), PaneId::Reference);
    assert_eq!(executor.current_view_target(), active_target);
    assert_eq!(executor.navigation_history, active_history);
    assert_eq!(executor.pane_state.reference().unwrap(), &active_pane);
    assert_eq!(executor.pane_state.primary().target, target);
    assert_ne!(executor.pane_state.primary(), &inactive_pane);
    assert!(
        executor
            .pane_state
            .primary()
            .navigation_history
            .can_go_back()
    );
}

#[test]
fn rename_remaps_targets_and_navigation_history_in_both_panes() {
    let mut executor = split_view_executor();
    open_primary_page(&mut executor, "Primary");
    let old_key = PageKey::from_name("Primary");
    executor.execute(Command::OpenInReferencePane {
        target: ViewTarget::SinglePage(old_key.clone()),
    });
    executor.execute(Command::OpenInReferencePane {
        target: ViewTarget::SinglePage(PageKey::from_name("Reference")),
    });

    assert!(
        executor
            .execute(Command::ConfirmRenamePage {
                new_name: "Renamed Primary".to_string(),
            })
            .success
    );
    let renamed = PageKey::from_name("Renamed Primary");
    assert_eq!(
        executor.pane_state.primary().target,
        ViewTarget::SinglePage(renamed)
    );
    assert!(
        executor
            .pane_state
            .reference()
            .unwrap()
            .navigation_history
            .can_go_back()
    );
    assert!(executor.execute(Command::FocusOtherPane).success);
    assert!(executor.execute(Command::NavigateBack).success);
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::SinglePage(PageKey::from_name("Renamed Primary"))
    );
}

#[test]
fn shared_page_delete_undo_redo_normalizes_pane_references_deterministically() {
    let mut executor = split_view_executor();
    let shared_block = executor
        .editor_mode()
        .cursor()
        .expect("default page starts editable")
        .block_id;
    executor
        .document
        .get_block_mut(&shared_block)
        .expect("default block exists")
        .insert_text(0, "shared text");
    let shared_target = executor.current_view_target();
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );

    let mut reference = executor.pane_state.reference().unwrap().clone();
    reference.state.scroll_top = 23;
    reference.state.source_reveal_block = Some(shared_block);
    assert!(executor.pane_state.set_pane(PaneId::Reference, reference));
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(shared_block),
        multi_block_selection: None,
        table_row_selection: None,
    });

    assert!(executor.execute(Command::DeleteSelectionSubtree).success);
    assert_eq!(executor.current_view_target(), shared_target);
    assert_eq!(
        executor.pane_state.reference().unwrap().target,
        shared_target
    );
    let replacement_selection = executor.selected_block();
    assert_ne!(replacement_selection, Some(shared_block));
    assert!(
        replacement_selection
            .is_some_and(|block_id| executor.document.get_block(&block_id).is_some())
    );
    assert_eq!(
        executor
            .pane_state
            .reference()
            .unwrap()
            .state
            .source_reveal_block,
        None
    );
    assert_eq!(
        executor.pane_state.reference().unwrap().state.scroll_top,
        23
    );

    assert!(executor.execute(Command::Undo).success);
    assert!(executor.document.get_block(&shared_block).is_some());
    assert_eq!(executor.selected_block(), Some(shared_block));
    assert_eq!(
        executor
            .pane_state
            .reference()
            .unwrap()
            .state
            .source_reveal_block,
        None
    );
    assert_eq!(
        executor.pane_state.reference().unwrap().state.scroll_top,
        23
    );

    assert!(executor.execute(Command::Redo).success);
    assert!(executor.document.get_block(&shared_block).is_none());
    let redo_selection = executor.selected_block();
    assert_ne!(redo_selection, Some(shared_block));
    assert!(
        redo_selection.is_some_and(|block_id| executor.document.get_block(&block_id).is_some())
    );
    assert_eq!(
        executor
            .pane_state
            .reference()
            .unwrap()
            .state
            .source_reveal_block,
        None
    );
}

#[test]
fn boundary_delete_and_word_delete_merge_clear_removed_inactive_source_reveal() {
    for (command, deletes_backward) in [
        (Command::DeleteBackward, true),
        (Command::DeleteForward, false),
        (Command::DeleteWordBackward, true),
        (Command::DeleteWordForward, false),
    ] {
        let mut executor = split_view_executor();
        let first_block = executor
            .editor_mode()
            .cursor()
            .expect("default page starts editable")
            .block_id;
        executor
            .document
            .get_block_mut(&first_block)
            .expect("default block exists")
            .insert_text(0, "first");
        let second_block = executor.document.create_block_with_text(" second");
        let shared_target = executor.current_view_target();
        assert!(executor.document.add_root_block_to_page(
            match &shared_target {
                ViewTarget::SinglePage(page_key) => page_key,
                _ => unreachable!("default target is a page"),
            },
            second_block,
        ));
        assert!(
            executor
                .execute(Command::OpenCurrentTargetInReferencePane)
                .success
        );
        let mut reference = executor
            .pane_state
            .reference()
            .expect("reference pane")
            .clone();
        reference.state.scroll_top = 23;
        reference.state.source_reveal_block = Some(second_block);
        assert!(executor.pane_state.set_pane(PaneId::Reference, reference));

        let cursor = if deletes_backward {
            Cursor::new(second_block, 0)
        } else {
            Cursor::new(first_block, "first".len())
        };
        executor.set_editor_mode(EditorMode::Edit {
            cursor,
            char_selection: None,
        });

        assert!(executor.execute(command).success);
        assert!(executor.document.get_block(&second_block).is_none());
        assert_eq!(
            executor
                .pane_state
                .reference()
                .expect("reference pane")
                .state
                .source_reveal_block,
            None
        );
        assert_eq!(
            executor
                .pane_state
                .reference()
                .expect("reference pane")
                .state
                .scroll_top,
            23
        );
    }
}

#[test]
fn opening_current_target_in_reference_pane_after_focus_switch_updates_only_inactive_pane() {
    let mut executor = split_view_executor();
    open_primary_page(&mut executor, "Primary");
    executor.execute(Command::OpenInReferencePane {
        target: ViewTarget::SinglePage(PageKey::from_name("Reference")),
    });
    assert!(executor.execute(Command::FocusOtherPane).success);

    let active_target = executor.current_view_target();
    let active_history = executor.navigation_history.clone();
    let active_pane = executor.pane_state.reference().unwrap().clone();
    let inactive_pane = executor.pane_state.primary().clone();

    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );

    assert_eq!(executor.pane_state.active_pane(), PaneId::Reference);
    assert_eq!(executor.current_view_target(), active_target);
    assert_eq!(executor.navigation_history, active_history);
    assert_eq!(executor.pane_state.reference().unwrap(), &active_pane);
    assert_eq!(executor.pane_state.primary().target, active_target);
    assert_ne!(executor.pane_state.primary(), &inactive_pane);
    assert!(
        executor
            .pane_state
            .primary()
            .navigation_history
            .can_go_back()
    );
}
