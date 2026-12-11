use super::*;

fn nh6_s5_back_forward_in_journal_stream() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create a journal page
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 21).unwrap();
    let page_name = sinota::core::journal::format_journal_filename(date);
    let page_key = PageKey::from_name(&page_name);
    exec.document.get_or_create_page(page_name.clone());

    let block = exec.document.create_block();
    exec.document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, "Journal content");
    exec.document.add_root_block_to_page(&page_key, block);

    // Create a regular page
    let regular_page = PageKey::from_name("RegularPage");
    exec.document.get_or_create_page("RegularPage".to_string());
    let regular_block = exec.document.create_block();
    exec.document
        .get_block_mut(&regular_block)
        .unwrap()
        .insert_text(0, "Regular content");
    exec.document
        .add_root_block_to_page(&regular_page, regular_block);

    // Start on regular page
    exec.execute(Command::OpenPageByName {
        query: "RegularPage".to_string(),
    });
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &regular_page));

    // Open journal page
    exec.save_current_view_state(0);
    exec.execute(Command::OpenPageByName {
        query: page_name.clone(),
    });
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &page_key));

    // Toggle to JournalStream
    exec.save_current_view_state(0);
    exec.execute(Command::ToggleJournalStream);
    assert!(matches!(exec.view_mode, ViewMode::JournalStream { .. }));

    // Navigate back to journal SinglePage
    let result = exec.execute(Command::NavigateBack);
    assert!(result.success);
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &page_key));

    // Navigate back to regular page
    let result = exec.execute(Command::NavigateBack);
    assert!(result.success);
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &regular_page));

    // Navigate forward to journal page
    let result = exec.execute(Command::NavigateForward);
    assert!(result.success);
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &page_key));

    // Navigate forward to JournalStream
    let result = exec.execute(Command::NavigateForward);
    assert!(result.success);
    assert!(matches!(exec.view_mode, ViewMode::JournalStream { .. }));
}

/// NH-6-S6: Toggle between SinglePage and JournalStream preserves history
/// AC-NH5: Back/forward work in both SinglePage and JournalStream modes
#[test]
fn nh6_s6_toggle_preserves_history() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create two regular pages
    let page_a = PageKey::from_name("PageA");
    let page_b = PageKey::from_name("PageB");
    exec.document.get_or_create_page("PageA".to_string());
    exec.document.get_or_create_page("PageB".to_string());

    for (key, name) in [(&page_a, "A"), (&page_b, "B")] {
        let block = exec.document.create_block();
        exec.document
            .get_block_mut(&block)
            .unwrap()
            .insert_text(0, &format!("Content {}", name));
        exec.document.add_root_block_to_page(key, block);
    }

    // Create a journal page for today (toggle uses anchor_date which is today)
    let today = chrono::Local::now().date_naive();
    let page_name = sinota::core::journal::format_journal_filename(today);
    let page_key = PageKey::from_name(&page_name);
    exec.document.get_or_create_page(page_name.clone());

    let journal_block = exec.document.create_block();
    exec.document
        .get_block_mut(&journal_block)
        .unwrap()
        .insert_text(0, "Journal content");
    exec.document
        .add_root_block_to_page(&page_key, journal_block);

    // Navigate A → B → Journal
    exec.execute(Command::OpenPageByName {
        query: "PageA".to_string(),
    });
    exec.save_current_view_state(0);
    exec.execute(Command::OpenPageByName {
        query: "PageB".to_string(),
    });
    exec.save_current_view_state(0);
    exec.execute(Command::OpenPageByName {
        query: page_name.clone(),
    });

    // Toggle to JournalStream (anchor_date will be today)
    exec.save_current_view_state(0);
    exec.execute(Command::ToggleJournalStream);
    let anchor_date = match exec.view_mode {
        ViewMode::JournalStream { anchor_date, .. } => anchor_date,
        _ => panic!("Should be in JournalStream mode"),
    };
    assert_eq!(anchor_date, today);

    // Toggle back to SinglePage (will use anchor_date, which is today)
    exec.save_current_view_state(0);
    exec.execute(Command::ToggleJournalStream);
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &page_key));

    // History should still be intact
    // After toggle, back_stack = [Untitled, PageA, PageB, Journal, JournalStream]
    // Navigate back to JournalStream
    let result = exec.execute(Command::NavigateBack);
    assert!(result.success);
    assert!(matches!(exec.view_mode, ViewMode::JournalStream { .. }));

    // Navigate back to Journal
    let result = exec.execute(Command::NavigateBack);
    assert!(result.success);
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &page_key));

    // Navigate back to B
    let result = exec.execute(Command::NavigateBack);
    assert!(result.success);
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &page_b));

    // Navigate back to A
    let result = exec.execute(Command::NavigateBack);
    assert!(result.success);
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &page_a));
}
