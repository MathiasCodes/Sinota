use super::*;

#[test]
fn toggle_journal_stream_without_stored_state_resets_scroll_top() {
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 19, 10, 0, 0).unwrap()
    }

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.now_fn = fixed_now;
    executor.journal_tz = FixedOffset::east_opt(0).unwrap();
    let page_key = PageKey::from_name("notes");
    executor.document.get_or_create_page("notes".to_string());
    executor.view_mode = ViewMode::single_page(page_key);
    executor.save_current_view_state(42);

    let enter = executor.execute(Command::ToggleJournalStream);
    assert!(enter.success);
    assert!(matches!(executor.view_mode, ViewMode::JournalStream { .. }));
    assert_eq!(enter.restored_scroll_top, Some(0));

    // A stored Journal Stream state still restores its own scroll_top.
    executor.save_current_view_state(13);
    let leave = executor.execute(Command::ToggleJournalStream);
    assert!(leave.success);
    executor.save_current_view_state(42);
    let reenter = executor.execute(Command::ToggleJournalStream);
    assert!(reenter.success);
    assert_eq!(reenter.restored_scroll_top, Some(13));
}

#[test]
fn leaving_journal_stream_resets_scroll_top_unless_page_state_is_stored() {
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 19, 10, 0, 0).unwrap()
    }

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.now_fn = fixed_now;
    executor.journal_tz = FixedOffset::east_opt(0).unwrap();
    let page_key = PageKey::from_name("notes");
    executor.document.get_or_create_page("notes".to_string());
    executor.view_mode = ViewMode::single_page(page_key);

    // Stream scrolled to 42; the anchor page has no stored state.
    assert!(executor.execute(Command::ToggleJournalStream).success);
    executor.save_current_view_state(42);
    let leave = executor.execute(Command::ToggleJournalStream);
    assert!(leave.success);
    assert!(matches!(executor.view_mode, ViewMode::SinglePage(_)));
    assert_eq!(leave.restored_scroll_top, Some(0));

    // With stored state on the anchor page, that value is restored.
    executor.save_current_view_state(7);
    assert!(executor.execute(Command::ToggleJournalStream).success);
    executor.save_current_view_state(42);
    let leave = executor.execute(Command::ToggleJournalStream);
    assert!(leave.success);
    assert_eq!(leave.restored_scroll_top, Some(7));
}

#[test]
fn journal_navigation_reports_shared_document_mutation_only_when_materialising() {
    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 19, 10, 0, 0).unwrap()
    }

    let date = NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();
    let mut existing = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    existing.now_fn = fixed_now;
    existing.journal_tz = FixedOffset::east_opt(0).unwrap();
    let (existing_key, _) = add_journal_page(&mut existing.document, date);
    existing.document.clear_all_dirty_flags();

    let open_existing = existing.execute(Command::OpenTodayJournal);
    assert_eq!(open_existing.shared_document_mutation, Some(false));
    let enter_existing_stream = existing.execute(Command::ToggleJournalStream);
    assert_eq!(enter_existing_stream.shared_document_mutation, Some(false));
    assert!(!existing.document.get_page(&existing_key).unwrap().dirty);

    let empty_root_key = PageKey::from_name("2025_12_19");
    let mut open_empty_root = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    open_empty_root.now_fn = fixed_now;
    open_empty_root.journal_tz = FixedOffset::east_opt(0).unwrap();
    open_empty_root
        .document
        .get_or_create_page("2025_12_19".to_string());
    open_empty_root.document.clear_all_dirty_flags();

    let open_existing_empty_root = open_empty_root.execute(Command::OpenTodayJournal);
    assert_eq!(
        open_existing_empty_root.shared_document_mutation,
        Some(true)
    );
    let page = open_empty_root.document.get_page(&empty_root_key).unwrap();
    assert_eq!(page.root_blocks.len(), 1);
    assert!(page.dirty);

    let mut stream_empty_root = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    stream_empty_root.now_fn = fixed_now;
    stream_empty_root.journal_tz = FixedOffset::east_opt(0).unwrap();
    stream_empty_root
        .document
        .get_or_create_page("2025_12_19".to_string());
    stream_empty_root.document.clear_all_dirty_flags();

    let enter_existing_empty_root_stream = stream_empty_root.execute(Command::ToggleJournalStream);
    assert_eq!(
        enter_existing_empty_root_stream.shared_document_mutation,
        Some(true)
    );
    let page = stream_empty_root
        .document
        .get_page(&empty_root_key)
        .unwrap();
    assert_eq!(page.root_blocks.len(), 1);
    assert!(page.dirty);

    let mut materialising = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    materialising.now_fn = fixed_now;
    materialising.journal_tz = FixedOffset::east_opt(0).unwrap();
    let materialised_key = PageKey::from_name(&crate::core::journal::format_journal_filename(date));

    let open_new = materialising.execute(Command::OpenTodayJournal);
    assert_eq!(open_new.shared_document_mutation, Some(true));
    assert!(
        materialising
            .document
            .get_page(&materialised_key)
            .unwrap()
            .dirty
    );

    let mut stream_materialising =
        CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    stream_materialising.now_fn = fixed_now;
    stream_materialising.journal_tz = FixedOffset::east_opt(0).unwrap();
    let enter_new_stream = stream_materialising.execute(Command::ToggleJournalStream);
    assert_eq!(enter_new_stream.shared_document_mutation, Some(true));
    assert!(
        stream_materialising
            .document
            .get_page(&materialised_key)
            .unwrap()
            .dirty
    );
}

#[test]
fn pck11a_active_journal_stream_backlink_opens_exact_source() {
    use crate::core::view_mode::{DateRange, StreamCursorContext};

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let host_date = NaiveDate::from_ymd_opt(2026, 1, 2).unwrap();
    let source_date = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    let host = PageKey::from_name(&crate::core::journal::format_journal_filename(host_date));
    let source = PageKey::from_name(&crate::core::journal::format_journal_filename(source_date));
    executor
        .document
        .get_or_create_page(host.as_str().to_string());
    executor
        .document
        .get_or_create_page(source.as_str().to_string());
    let host_block = executor.document.create_block_with_text("host");
    executor.document.add_root_block_to_page(&host, host_block);
    let source_block = executor
        .document
        .create_block_with_text(&format!("See [[{}]]", host.as_str()));
    executor
        .document
        .add_root_block_to_page(&source, source_block);
    executor.rebuild_link_index();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: host_date,
        loaded_range: DateRange::new(source_date, host_date),
    };
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(source_block),
        multi_block_selection: None,
        table_row_selection: None,
    };
    executor.set_stream_cursor_context(StreamCursorContext::Backlinks {
        host_page_key: host,
    });

    assert!(executor.execute(Command::OpenActionableTarget).success);
    assert_eq!(executor.view_mode, ViewMode::single_page(source));
    assert_eq!(executor.selected_block(), Some(source_block));
}

#[test]
fn stream_backlink_descendant_enter_opens_source_block() {
    use crate::core::view_mode::{DateRange, StreamCursorContext};

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let host_date = NaiveDate::from_ymd_opt(2026, 1, 2).unwrap();
    let source_date = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    let host = PageKey::from_name(&crate::core::journal::format_journal_filename(host_date));
    let source = PageKey::from_name(&crate::core::journal::format_journal_filename(source_date));
    executor
        .document
        .get_or_create_page(host.as_str().to_string());
    executor
        .document
        .get_or_create_page(source.as_str().to_string());
    let host_block = executor.document.create_block_with_text("host");
    executor.document.add_root_block_to_page(&host, host_block);
    let backlink = executor
        .document
        .create_block_with_text(&format!("See [[{}]]", host.as_str()));
    executor.document.add_root_block_to_page(&source, backlink);
    let child = executor.document.create_block_with_text("child");
    executor.document.set_parent(&child, Some(backlink));
    executor.rebuild_link_index();
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: host_date,
        loaded_range: DateRange::new(source_date, host_date),
    };
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(child),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let host_for_actionable = host.clone();
    executor.set_stream_cursor_context(StreamCursorContext::Backlinks {
        host_page_key: host,
    });

    assert!(executor.execute(Command::EnterEditFromSelection).success);
    assert_eq!(executor.view_mode, ViewMode::single_page(source.clone()));
    assert_eq!(executor.selected_block(), Some(child));
    assert!(!matches!(executor.editor_mode, EditorMode::Edit { .. }));

    // The same descendant resolves through OpenActionableTarget.
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: host_date,
        loaded_range: DateRange::new(source_date, host_date),
    };
    executor.editor_mode = EditorMode::Select {
        selected_block: Some(child),
        multi_block_selection: None,
        table_row_selection: None,
    };
    executor.set_stream_cursor_context(StreamCursorContext::Backlinks {
        host_page_key: host_for_actionable,
    });
    assert!(executor.execute(Command::OpenActionableTarget).success);
    assert_eq!(executor.view_mode, ViewMode::single_page(source));
    assert_eq!(executor.selected_block(), Some(child));
}

#[test]
fn test_open_journal_date_creates_page_and_root_block() {
    use crate::core::journal::format_journal_filename;

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let date = NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();

    let result = executor.execute(Command::OpenJournalDate { date });
    assert!(result.success);

    let page_name = format_journal_filename(date);
    let page = executor.document.get_page_by_name(&page_name).unwrap();
    assert_eq!(page.root_blocks.len(), 1);

    let first_block = page.root_blocks[0];
    assert_eq!(cursor_block_id(&executor), first_block);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_open_journal_date_idempotent() {
    use crate::core::journal::format_journal_filename;

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let date = NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();

    assert!(executor.execute(Command::OpenJournalDate { date }).success);
    assert!(executor.execute(Command::OpenJournalDate { date }).success);

    let page_name = format_journal_filename(date);
    let page = executor.document.get_page_by_name(&page_name).unwrap();
    assert_eq!(page.root_blocks.len(), 1);
}

#[test]
fn test_open_today_journal_uses_configured_timezone() {
    use crate::core::journal::format_journal_filename;

    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 19, 23, 30, 0).unwrap()
    }

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.now_fn = fixed_now;
    executor.journal_tz = FixedOffset::east_opt(2 * 3600).unwrap(); // UTC+2 -> next day

    let result = executor.execute(Command::OpenTodayJournal);
    assert!(result.success);

    let expected_date = NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let page_name = format_journal_filename(expected_date);
    let page = executor.document.get_page_by_name(&page_name).unwrap();
    assert_eq!(page.root_blocks.len(), 1);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_open_previous_day_from_journal_page() {
    use crate::core::journal::format_journal_filename;

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let date = NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();
    assert!(executor.execute(Command::OpenJournalDate { date }).success);

    let result = executor.execute(Command::OpenPreviousDay);
    assert!(result.success);

    let expected_date = NaiveDate::from_ymd_opt(2025, 12, 18).unwrap();
    let page_name = format_journal_filename(expected_date);
    let page = executor.document.get_page_by_name(&page_name).unwrap();
    assert_eq!(page.root_blocks.len(), 1);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_open_next_day_from_journal_page() {
    use crate::core::journal::format_journal_filename;

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    let date = NaiveDate::from_ymd_opt(2025, 12, 19).unwrap();
    assert!(executor.execute(Command::OpenJournalDate { date }).success);

    let result = executor.execute(Command::OpenNextDay);
    assert!(result.success);

    let expected_date = NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let page_name = format_journal_filename(expected_date);
    let page = executor.document.get_page_by_name(&page_name).unwrap();
    assert_eq!(page.root_blocks.len(), 1);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_open_next_day_from_non_journal_page_uses_today() {
    use crate::core::journal::format_journal_filename;

    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 19, 10, 0, 0).unwrap()
    }

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.now_fn = fixed_now;
    executor.journal_tz = FixedOffset::east_opt(0).unwrap();

    let result = executor.execute(Command::OpenNextDay);
    assert!(result.success);

    let expected_date = NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
    let page_name = format_journal_filename(expected_date);
    let page = executor.document.get_page_by_name(&page_name).unwrap();
    assert_eq!(page.root_blocks.len(), 1);
}

#[test]
fn test_open_previous_day_from_non_journal_page_uses_today() {
    use crate::core::journal::format_journal_filename;

    fn fixed_now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2025, 12, 19, 10, 0, 0).unwrap()
    }

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.now_fn = fixed_now;
    executor.journal_tz = FixedOffset::east_opt(0).unwrap();

    let result = executor.execute(Command::OpenPreviousDay);
    assert!(result.success);

    let expected_date = NaiveDate::from_ymd_opt(2025, 12, 18).unwrap();
    let page_name = format_journal_filename(expected_date);
    let page = executor.document.get_page_by_name(&page_name).unwrap();
    assert_eq!(page.root_blocks.len(), 1);
}

#[test]
fn test_open_page_by_name_opens_existing_page_by_prefix() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // existing pages with root blocks
    let alpha_key = PageKey::from_name("Alpha Page");
    executor
        .document
        .get_or_create_page("Alpha Page".to_string());
    let alpha_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&alpha_key, alpha_block);

    let beta_key = PageKey::from_name("Beta Note");
    executor
        .document
        .get_or_create_page("Beta Note".to_string());
    let _beta_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&beta_key, _beta_block);

    let result = executor.execute(Command::OpenPageByName {
        query: "  al".to_string(), // leading spaces to verify canonicalization
    });

    assert!(result.success);
    // Switching to a different page causes a viewport invalidation
    assert!(
        result
            .invalidations
            .invalidations
            .iter()
            .any(|inv| { matches!(inv, Invalidation::Viewport) })
    );
    assert_eq!(cursor_block_id(&executor), alpha_block);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_open_page_by_name_creates_page_when_missing() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let result = executor.execute(Command::OpenPageByName {
        query: "Zeta".to_string(),
    });

    assert!(result.success);

    let page_key = PageKey::from_name("Zeta");
    let page = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page.display_name, "Zeta");
    assert_eq!(page.root_blocks.len(), 1);

    let created_block = page.root_blocks[0];
    let has_block_invalidation = result
        .invalidations
        .invalidations
        .iter()
        .any(|inv| matches!(inv, Invalidation::Block(id) if *id == created_block));
    let has_viewport = result
        .invalidations
        .invalidations
        .iter()
        .any(|inv| matches!(inv, Invalidation::Viewport));

    assert!(has_block_invalidation);
    assert!(has_viewport);
    assert_eq!(cursor_block_id(&executor), created_block);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_open_page_by_name_idempotent_create_then_open() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let first = executor.execute(Command::OpenPageByName {
        query: "New Page".to_string(),
    });
    assert!(first.success);

    let page_key = PageKey::from_name("New Page");
    let page = executor.document.get_page(&page_key).unwrap();
    let root_block = page.root_blocks[0];

    let second = executor.execute(Command::OpenPageByName {
        query: "new page".to_string(), // different case should resolve same page
    });
    assert!(second.success);
    assert!(second.invalidations.invalidations.is_empty());

    let page_after = executor.document.get_page(&page_key).unwrap();
    assert_eq!(page_after.root_blocks.len(), 1);
    assert_eq!(page_after.root_blocks[0], root_block);
    assert_eq!(cursor_block_id(&executor), root_block);
    assert_eq!(cursor_byte_offset(&executor), 0);
}

#[test]
fn test_open_page_by_name_namespace_target_opens_virtual_namespace_view() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    executor
        .document
        .get_or_create_page("Project/Alpha".to_string());
    executor
        .document
        .get_or_create_page("Project/Beta/Notes".to_string());
    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    let result = executor.execute(Command::OpenPageByName {
        query: "Project".to_string(),
    });
    assert!(result.success);
    assert!(matches!(
        executor.view_mode,
        ViewMode::NamespaceTarget { .. }
    ));
    assert!(
        executor
            .document
            .get_page(&PageKey::from_name("Project"))
            .is_none()
    );
    assert!(
        result
            .invalidations
            .invalidations
            .iter()
            .any(|inv| matches!(inv, Invalidation::Viewport))
    );
}

#[test]
fn test_open_page_by_name_resolves_alias() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let target_key = PageKey::from_name("Project Alpha");
    executor
        .document
        .get_or_create_page("Project Alpha".to_string());
    executor
        .document
        .add_property_block(&target_key, "alias:: Alpha, Legacy Alpha");
    let _target_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&target_key, _target_block);

    let result = executor.execute(Command::OpenPageByName {
        query: "alpha".to_string(),
    });

    assert!(result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(target_key));
    assert_eq!(cursor_block_id(&executor), _target_block);
    assert!(executor.status_alert().is_none());
}

#[test]
fn test_open_page_by_name_ambiguous_alias_sets_warning_and_tiebreaks() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let alpha_key = PageKey::from_name("Alpha Page");
    executor
        .document
        .get_or_create_page("Alpha Page".to_string());
    executor
        .document
        .add_property_block(&alpha_key, "alias:: Shared");
    let _alpha_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&alpha_key, _alpha_block);

    let beta_key = PageKey::from_name("Beta Page");
    executor
        .document
        .get_or_create_page("Beta Page".to_string());
    executor
        .document
        .add_property_block(&beta_key, "alias:: Shared");
    let _beta_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&beta_key, _beta_block);

    let result = executor.execute(Command::OpenPageByName {
        query: "shared".to_string(),
    });

    assert!(result.success);
    // Deterministic tie-break by display name => Alpha Page before Beta Page.
    assert_eq!(executor.view_mode, ViewMode::single_page(alpha_key));
    assert_eq!(cursor_block_id(&executor), _alpha_block);

    let warning = executor.status_alert();
    assert!(warning.is_some());
    let warning = warning.unwrap();
    assert_eq!(warning.level, StatusAlertLevel::Warning);
    assert!(warning.message.contains("Ambiguous page match"));
}

#[test]
fn test_open_page_by_name_tag_target_opens_virtual_tag_view() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let source_key = PageKey::from_name("Notes");
    executor.document.get_or_create_page("Notes".to_string());
    let source_block = executor.document.create_block();
    assert!(
        executor
            .document
            .add_root_block_to_page(&source_key, source_block)
    );
    if let Some(block) = executor.document.get_block_mut(&source_block) {
        block.insert_text(0, "#Meeting [[Meeting]]");
    }

    let meeting_key = PageKey::from_name("Meeting");
    executor.document.get_or_create_page("Meeting".to_string());
    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    let result = executor.execute(Command::OpenPageByName {
        query: "TaG:Meeting".to_string(),
    });
    assert!(result.success);
    assert_eq!(
        executor.view_mode,
        ViewMode::TagTarget {
            tag_key: "meeting".to_string()
        }
    );

    let tag_backlinks = executor.link_index.borrow().blocks_by_tag("meeting");
    assert_eq!(tag_backlinks, vec![source_block]);

    let page_backlinks = executor
        .link_index
        .borrow()
        .get_page_backlinks(&meeting_key);
    assert_eq!(page_backlinks, vec![source_block]);

    assert!(
        executor
            .document
            .get_page(&PageKey::from_name("tag:meeting"))
            .is_none()
    );
    assert!(
        result
            .invalidations
            .invalidations
            .iter()
            .any(|inv| matches!(inv, Invalidation::Viewport))
    );
}

#[test]
fn current_target_reference_open_preserves_active_namespace_and_tag_targets() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor
        .document
        .get_or_create_page("Project/Alpha".to_string());
    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "Project".to_string(),
            })
            .success
    );
    let namespace_target = executor.current_view_target();
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    assert_eq!(executor.current_view_target(), namespace_target);
    assert_eq!(
        executor
            .pane_state
            .reference()
            .expect("reference pane")
            .target,
        namespace_target
    );

    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "tag:meeting".to_string(),
            })
            .success
    );
    let tag_target = executor.current_view_target();
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    assert_eq!(executor.current_view_target(), tag_target);
    let reference = executor.pane_state.reference().expect("reference pane");
    assert_eq!(reference.target, tag_target);
    assert!(reference.navigation_history.can_go_back());
}

#[test]
fn test_open_page_by_name_tag_target_without_matches_stays_virtual() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    executor.document.get_or_create_page("Notes".to_string());
    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    let result = executor.execute(Command::OpenPageByName {
        query: "tag:unmatched".to_string(),
    });
    assert!(result.success);
    assert_eq!(
        executor.view_mode,
        ViewMode::TagTarget {
            tag_key: "unmatched".to_string()
        }
    );
    assert_eq!(
        executor.link_index.borrow().blocks_by_tag("unmatched"),
        Vec::<BlockId>::new()
    );
    assert!(
        executor
            .document
            .get_page(&PageKey::from_name("tag:unmatched"))
            .is_none()
    );
}

#[test]
fn test_open_page_by_name_property_key_target_opens_virtual_view() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let source_key = PageKey::from_name("Notes");
    executor.document.get_or_create_page("Notes".to_string());
    executor
        .document
        .add_property_block(&source_key, "status:: Open");
    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    let result = executor.execute(Command::OpenPageByName {
        query: "PrOpErTy:STATUS".to_string(),
    });

    assert!(result.success);
    assert_eq!(
        executor.view_mode,
        ViewMode::PropertyKeyTarget {
            property_key: "status".to_string(),
        }
    );
    assert!(
        executor
            .document
            .get_page(&PageKey::from_name("property:status"))
            .is_none()
    );
}

#[test]
fn test_open_page_by_name_property_value_target_without_matches_stays_virtual() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    executor.document.get_or_create_page("Notes".to_string());
    executor
        .link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    let result = executor.execute(Command::OpenPageByName {
        query: "property:status/open".to_string(),
    });

    assert!(result.success);
    assert_eq!(
        executor.view_mode,
        ViewMode::PropertyValueTarget {
            property_key: "status".to_string(),
            property_value: "open".to_string(),
        }
    );
    assert!(
        executor
            .document
            .get_page(&PageKey::from_name("property:status/open"))
            .is_none()
    );
}
