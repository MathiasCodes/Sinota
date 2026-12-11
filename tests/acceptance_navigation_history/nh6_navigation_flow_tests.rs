use super::*;

fn nh6_s1_navigate_forward_and_back() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create three pages
    let page_a = PageKey::from_name("PageA");
    let page_b = PageKey::from_name("PageB");
    let page_c = PageKey::from_name("PageC");

    exec.document.get_or_create_page("PageA".to_string());
    exec.document.get_or_create_page("PageB".to_string());
    exec.document.get_or_create_page("PageC".to_string());

    // Add blocks to each page
    for (key, name) in [(&page_a, "A"), (&page_b, "B"), (&page_c, "C")] {
        let block = exec.document.create_block();
        exec.document
            .get_block_mut(&block)
            .unwrap()
            .insert_text(0, &format!("Content of {}", name));
        exec.document.add_root_block_to_page(key, block);
    }

    // Navigate A → B → C
    exec.execute(Command::OpenPageByName {
        query: "PageA".to_string(),
    });
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &page_a));

    exec.save_current_view_state(0);
    exec.execute(Command::OpenPageByName {
        query: "PageB".to_string(),
    });
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &page_b));

    exec.save_current_view_state(0);
    exec.execute(Command::OpenPageByName {
        query: "PageC".to_string(),
    });
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &page_c));

    // Back to B (NavigateBack saves current state internally)
    let result = exec.execute(Command::NavigateBack);
    assert!(result.success);
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &page_b));

    // Back to A
    let result = exec.execute(Command::NavigateBack);
    assert!(result.success);
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &page_a));

    // Back to default (initial page)
    let default_key = PageKey::from_name("default");
    let result = exec.execute(Command::NavigateBack);
    assert!(result.success);
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &default_key));

    // Can't go back further
    let result = exec.execute(Command::NavigateBack);
    assert!(
        !result.success,
        "Should not be able to go back from initial page"
    );
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &default_key));
}

/// NH-6-S2: Navigate A → B → C, back to B, forward to C
/// AC-NH2: Navigate forward restores next page after navigating back
#[test]
fn nh6_s2_navigate_back_and_forward() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create three pages
    let page_a = PageKey::from_name("PageA");
    let page_b = PageKey::from_name("PageB");
    let page_c = PageKey::from_name("PageC");

    exec.document.get_or_create_page("PageA".to_string());
    exec.document.get_or_create_page("PageB".to_string());
    exec.document.get_or_create_page("PageC".to_string());

    // Add blocks to each page
    for (key, name) in [(&page_a, "A"), (&page_b, "B"), (&page_c, "C")] {
        let block = exec.document.create_block();
        exec.document
            .get_block_mut(&block)
            .unwrap()
            .insert_text(0, &format!("Content of {}", name));
        exec.document.add_root_block_to_page(key, block);
    }

    // Navigate A → B → C
    exec.execute(Command::OpenPageByName {
        query: "PageA".to_string(),
    });
    exec.save_current_view_state(0);
    exec.execute(Command::OpenPageByName {
        query: "PageB".to_string(),
    });
    exec.save_current_view_state(0);
    exec.execute(Command::OpenPageByName {
        query: "PageC".to_string(),
    });

    // Back to B (NavigateBack saves current state internally)
    exec.execute(Command::NavigateBack);
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &page_b));

    // Forward to C (NavigateForward saves current state internally)
    let result = exec.execute(Command::NavigateForward);
    assert!(result.success);
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &page_c));

    // Can't go forward further
    let result = exec.execute(Command::NavigateForward);
    assert!(!result.success);
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &page_c));
}

/// NH-6-S3: Navigate A → B → C, back to B, navigate to D (forward stack cleared)
/// AC-NH3: New navigation clears forward history
#[test]
fn nh6_s3_new_navigation_clears_forward_stack() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create four pages
    let page_a = PageKey::from_name("PageA");
    let page_b = PageKey::from_name("PageB");
    let page_c = PageKey::from_name("PageC");
    let page_d = PageKey::from_name("PageD");

    exec.document.get_or_create_page("PageA".to_string());
    exec.document.get_or_create_page("PageB".to_string());
    exec.document.get_or_create_page("PageC".to_string());
    exec.document.get_or_create_page("PageD".to_string());

    // Add blocks to each page
    for (key, name) in [
        (&page_a, "A"),
        (&page_b, "B"),
        (&page_c, "C"),
        (&page_d, "D"),
    ] {
        let block = exec.document.create_block();
        exec.document
            .get_block_mut(&block)
            .unwrap()
            .insert_text(0, &format!("Content of {}", name));
        exec.document.add_root_block_to_page(key, block);
    }

    // Navigate A → B → C
    exec.execute(Command::OpenPageByName {
        query: "PageA".to_string(),
    });
    exec.save_current_view_state(0);
    exec.execute(Command::OpenPageByName {
        query: "PageB".to_string(),
    });
    exec.save_current_view_state(0);
    exec.execute(Command::OpenPageByName {
        query: "PageC".to_string(),
    });

    // Back to B (NavigateBack saves current state internally)
    exec.execute(Command::NavigateBack);
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &page_b));

    // Navigate to D (should clear forward stack)
    exec.save_current_view_state(0);
    exec.execute(Command::OpenPageByName {
        query: "PageD".to_string(),
    });
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &page_d));

    // Forward should not work (forward stack was cleared)
    let result = exec.execute(Command::NavigateForward);
    assert!(!result.success);
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &page_d));

    // But back should work (B is in back stack)
    let result = exec.execute(Command::NavigateBack);
    assert!(result.success);
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &page_b));
}

/// NH-6-S4: History limit reached (51st entry removes oldest)
/// AC-NH4: History limit prevents unbounded growth (max 50 entries)
#[test]
fn nh6_s4_history_limit_removes_oldest() {
    let mut exec = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    // Create 52 pages
    let mut pages = Vec::new();
    for i in 0..52 {
        let page_name = format!("Page{:02}", i);
        let page_key = PageKey::from_name(&page_name);
        exec.document.get_or_create_page(page_name.clone());

        let block = exec.document.create_block();
        exec.document
            .get_block_mut(&block)
            .unwrap()
            .insert_text(0, &format!("Content {}", i));
        exec.document.add_root_block_to_page(&page_key, block);

        pages.push((page_key, page_name));
    }

    // Navigate through all 52 pages (Page00 → Page01 → ... → Page51)
    for (_, page_name) in &pages {
        exec.save_current_view_state(0);
        exec.execute(Command::OpenPageByName {
            query: page_name.clone(),
        });
    }

    // We're now on Page51
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &pages[51].0));

    // Navigate back 50 times (max history size is 50)
    // This should take us from Page51 back to Page01 (not Page00, because it was removed)
    for i in (1..=50).rev() {
        let result = exec.execute(Command::NavigateBack);
        assert!(result.success, "Should be able to go back {} times", 51 - i);
        assert!(
            matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &pages[i].0),
            "Should be on Page{:02} after {} back navigations",
            i,
            51 - i
        );
    }

    // We should be on Page01 now
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &pages[1].0));

    // One more back should fail (Page00 was removed due to history limit)
    let result = exec.execute(Command::NavigateBack);
    assert!(
        !result.success,
        "Should not be able to go back to Page00 (removed from history)"
    );
    assert!(matches!(exec.view_mode, ViewMode::SinglePage(ref k) if k == &pages[1].0));
}

