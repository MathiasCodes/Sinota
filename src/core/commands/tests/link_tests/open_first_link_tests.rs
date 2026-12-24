use super::*;
use crate::core::document::PageOrigin;

// ===== OpenFirstLink Command Tests (MD-5) =====

#[test]
fn test_open_first_link_page_link() {
    // MD-5: OpenFirstLink with page link navigates to page
    let mut document = Document::new();

    // Create source page with a page link
    let source_page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, block_id);

    // Set block text with page link
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "See [[Target Page]] for details");

    // Create executor in Select mode with block selected
    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_page_key.clone());

    // Switch to Select mode
    executor.execute(Command::EnterSelectionMode);

    // Execute OpenFirstLink
    let result = executor.execute(Command::OpenFirstLink);

    // Should succeed
    assert!(result.success);

    // Should switch to SinglePage view for target page
    let target_key = PageKey::from_name("Target Page");
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(target_key.clone())
    );

    // Target page should exist
    assert!(executor.document.get_page(&target_key).is_some());

    // Link-target page destinations default to Select with no selection.
    let target_page = executor.document.get_page(&target_key).unwrap();
    assert!(!target_page.root_blocks.is_empty());

    match &executor.editor_mode {
        crate::core::commands::EditorMode::Select { selected_block, .. } => {
            assert_eq!(*selected_block, None);
        }
        _ => panic!("Should be in unselected Select mode after page-link navigation"),
    }

    // Undo/redo stacks should be cleared
    assert!(executor.undo_stack.is_empty());
    assert!(executor.redo_stack.is_empty());
}

#[test]
fn test_open_first_link_page_link_in_table_cell() {
    let mut document = Document::new();

    let source_page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, block_id);

    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(
        0,
        "| Name | Link |\n| --- | --- |\n| Core | [[Target Page]] |",
    );

    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_page_key);
    executor.execute(Command::EnterSelectionMode);

    let result = executor.execute(Command::OpenFirstLink);
    assert!(result.success);

    let target_key = PageKey::from_name("Target Page");
    assert_eq!(executor.view_mode, ViewMode::single_page(target_key));
}

#[test]
fn test_open_first_link_block_reference() {
    // MD-5: OpenFirstLink with block reference navigates to block
    let mut document = Document::new();

    // Create target page with a block
    let target_page_key = PageKey::from_name("target");
    document.get_or_create_page("target".to_string());
    let target_block_id = document.create_block();
    document.add_root_block_to_page(&target_page_key, target_block_id);

    // Set target block text
    let target_block = document.get_block_mut(&target_block_id).unwrap();
    target_block.insert_text(0, "This is the target block");

    // Create source page with block reference
    let source_page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let source_block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, source_block_id);

    // Set source block text with block reference
    let source_block = document.get_block_mut(&source_block_id).unwrap();
    let block_ref_text = format!("See (({}))", target_block_id);
    source_block.insert_text(0, &block_ref_text);

    // Create executor in Select mode
    let cursor = Cursor::new(source_block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_page_key.clone());

    // Switch to Select mode
    executor.execute(Command::EnterSelectionMode);

    // Execute OpenFirstLink
    let result = executor.execute(Command::OpenFirstLink);

    // Should succeed
    assert!(result.success);

    // Should switch to SinglePage view for target page
    assert_eq!(executor.view_mode, ViewMode::single_page(target_page_key));

    // Link-target block destinations enter Edit at byte offset zero.
    match &executor.editor_mode {
        crate::core::commands::EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, target_block_id);
            assert_eq!(cursor.byte_offset, 0);
        }
        _ => panic!("Should be in Edit mode after block-reference navigation"),
    }

    // Undo/redo stacks should be cleared
    assert!(executor.undo_stack.is_empty());
    assert!(executor.redo_stack.is_empty());
}

#[test]
fn test_open_link_at_index_opens_second_link_in_selected_block() {
    let mut document = Document::new();

    let source_page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, block_id);

    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "See [[Page A]] and [[Page B]]");

    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_page_key);
    executor.execute(Command::EnterSelectionMode);

    let result = executor.execute(Command::OpenLinkAtIndex { index: 1 });
    assert!(result.success);
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(PageKey::from_name("Page B"))
    );
}

#[test]
fn test_open_link_at_index_from_mounted_page_creates_missing_page_in_same_mount() {
    let mut document = Document::new();

    let source_page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let source_block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, source_block_id);

    let source_block = document.get_block_mut(&source_block_id).unwrap();
    source_block.insert_text(0, "See [[Missing Target]]");

    {
        let source_page = document.get_page_mut(&source_page_key).unwrap();
        source_page.origin = PageOrigin::Mounted {
            mount_alias: "kb".to_string(),
            relative_path: std::path::PathBuf::from("source.md"),
        };
    }

    let cursor = Cursor::new(source_block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_page_key);
    executor.execute(Command::EnterSelectionMode);

    let result = executor.execute(Command::OpenLinkAtIndex { index: 0 });
    assert!(result.success);

    let target_key = PageKey::from_name("Missing Target");
    let target_page = executor.document.get_page(&target_key).unwrap();
    match &target_page.origin {
        PageOrigin::Mounted {
            mount_alias,
            relative_path,
        } => {
            assert_eq!(mount_alias, "kb");
            assert_eq!(
                relative_path,
                &std::path::PathBuf::from("Missing Target.md")
            );
        }
        _ => panic!("expected mounted origin"),
    };
}

#[test]
fn test_open_link_at_index_from_local_page_creates_missing_page_locally() {
    let mut document = Document::new();

    let source_page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let source_block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, source_block_id);

    let source_block = document.get_block_mut(&source_block_id).unwrap();
    source_block.insert_text(0, "See [[Local Missing]]");

    let cursor = Cursor::new(source_block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_page_key);
    executor.execute(Command::EnterSelectionMode);

    let result = executor.execute(Command::OpenLinkAtIndex { index: 0 });
    assert!(result.success);

    let target_key = PageKey::from_name("Local Missing");
    let target_page = executor.document.get_page(&target_key).unwrap();
    assert!(matches!(target_page.origin, PageOrigin::LocalNormal));
}

#[test]
fn test_open_link_at_index_out_of_range_is_noop_success() {
    let mut document = Document::new();

    let source_page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, block_id);

    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "See [[Only Link]]");

    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_page_key.clone());
    executor.execute(Command::EnterSelectionMode);

    let result = executor.execute(Command::OpenLinkAtIndex { index: 9 });
    assert!(result.success);
    assert_eq!(executor.view_mode, ViewMode::single_page(source_page_key));
}

#[test]
fn test_open_link_at_index_uses_active_table_row_scope() {
    let mut document = Document::new();

    let source_page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, block_id);

    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(
        0,
        "| Name | Link |\n| --- | --- |\n| One | [[Page A]] |\n| Two | [[Page B]] |",
    );

    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_page_key);
    executor.execute(Command::EnterSelectionMode);
    executor
        .editor_mode
        .set_table_row_selection(TableRowSelection {
            table_start_offset: 0,
            anchor_row_index: 1,
            head_row_index: 1,
            source_page_key: None,
            source_block_id: None,
        });

    let result = executor.execute(Command::OpenLinkAtIndex { index: 0 });
    assert!(result.success);
    assert_eq!(
        executor.view_mode,
        ViewMode::single_page(PageKey::from_name("Page B"))
    );
}

#[test]
fn test_open_first_link_http_link() {
    // MD-5: OpenFirstLink with HTTP link does not navigate in Sinota
    let mut document = Document::new();

    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    // Set block text with HTTP link
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "Check https://example.com for info");

    // Create executor in Select mode
    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key.clone());

    // Switch to Select mode
    executor.execute(Command::EnterSelectionMode);

    // Execute OpenFirstLink
    let result = executor.execute(Command::OpenFirstLink);

    // Should succeed (even if browser open fails)
    assert!(result.success);

    // Should stay on same page (no navigation in Sinota)
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key));

    // Should stay in Select mode (HTTP links don't navigate)
    match &executor.editor_mode {
        crate::core::commands::EditorMode::Select { selected_block, .. } => {
            assert_eq!(*selected_block, Some(block_id));
        }
        _ => panic!("Should still be in Select mode"),
    }

    // Undo/redo stacks should NOT be cleared (no page navigation)
}

#[test]
fn test_open_first_link_no_link() {
    // MD-5: OpenFirstLink with no link does nothing
    let mut document = Document::new();

    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    // Set block text without link
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "This is plain text");

    // Create executor in Select mode
    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key.clone());

    // Switch to Select mode
    executor.execute(Command::EnterSelectionMode);

    // Execute OpenFirstLink
    let result = executor.execute(Command::OpenFirstLink);

    // Should succeed (no action)
    assert!(result.success);

    // Should stay on same page
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key));

    // Should stay in Select mode
    match &executor.editor_mode {
        crate::core::commands::EditorMode::Select { selected_block, .. } => {
            assert_eq!(*selected_block, Some(block_id));
        }
        _ => panic!("Should still be in Select mode"),
    }
}

#[test]
fn test_open_first_link_fails_in_edit_mode() {
    // MD-5: OpenFirstLink only works in Select mode
    let mut document = Document::new();

    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    // Set block text with page link
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "See [[Target Page]] for details");

    // Create executor in Edit mode
    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key.clone());

    // Execute OpenFirstLink (should fail in Edit mode)
    let result = executor.execute(Command::OpenFirstLink);

    // Should fail
    assert!(!result.success);

    // Should stay on same page
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key));

    // Should stay in Edit mode
    match &executor.editor_mode {
        crate::core::commands::EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, block_id);
        }
        _ => panic!("Should still be in Edit mode"),
    }
}

#[test]
fn test_open_first_link_markdown_http_link() {
    // MD-5: OpenFirstLink with Markdown HTTP link
    let mut document = Document::new();

    let page_key = PageKey::from_name("test");
    document.get_or_create_page("test".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&page_key, block_id);

    // Set block text with Markdown HTTP link
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "Check [the docs](https://example.com) for help");

    // Create executor in Select mode
    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(page_key.clone());

    // Switch to Select mode
    executor.execute(Command::EnterSelectionMode);

    // Execute OpenFirstLink
    let result = executor.execute(Command::OpenFirstLink);

    // Should succeed
    assert!(result.success);

    // Should stay on same page (HTTP links don't navigate)
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key));
}

#[test]
fn test_open_first_link_markdown_page_link() {
    // MD-5: OpenFirstLink with Markdown page link
    let mut document = Document::new();

    let source_page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, block_id);

    // Set block text with Markdown page link
    let block = document.get_block_mut(&block_id).unwrap();
    block.insert_text(0, "See [my notes]([[Target Page]]) for context");

    // Create executor in Select mode
    let cursor = Cursor::new(block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_page_key.clone());

    // Switch to Select mode
    executor.execute(Command::EnterSelectionMode);

    // Execute OpenFirstLink
    let result = executor.execute(Command::OpenFirstLink);

    // Should succeed
    assert!(result.success);

    // Should switch to target page
    let target_key = PageKey::from_name("Target Page");
    assert_eq!(executor.view_mode, ViewMode::single_page(target_key));

    // Per spec §2.3.1 (c), carry-over from Select keeps Select.
    match &executor.editor_mode {
        crate::core::commands::EditorMode::Select { .. } => {}
        _ => panic!("Should be in Select mode after navigation (carry-over from Select)"),
    }
}

#[test]
fn test_open_first_link_markdown_block_reference() {
    // MD-5: OpenFirstLink with Markdown block reference
    let mut document = Document::new();

    // Create target page with a block
    let target_page_key = PageKey::from_name("target");
    document.get_or_create_page("target".to_string());
    let target_block_id = document.create_block();
    document.add_root_block_to_page(&target_page_key, target_block_id);

    // Create source page with Markdown block reference
    let source_page_key = PageKey::from_name("source");
    document.get_or_create_page("source".to_string());
    let source_block_id = document.create_block();
    document.add_root_block_to_page(&source_page_key, source_block_id);

    // Set source block text with Markdown block reference
    let source_block = document.get_block_mut(&source_block_id).unwrap();
    let block_ref_text = format!("Reference [important]((({}))) here", target_block_id);
    source_block.insert_text(0, &block_ref_text);

    // Create executor in Select mode
    let cursor = Cursor::new(source_block_id, 0);
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        cursor,
        Rc::new(RefCell::new(LinkIndex::new())),
        1000,
    );
    executor.view_mode = ViewMode::single_page(source_page_key.clone());

    // Switch to Select mode
    executor.execute(Command::EnterSelectionMode);

    // Execute OpenFirstLink
    let result = executor.execute(Command::OpenFirstLink);

    // Should succeed
    assert!(result.success);

    // Should switch to target page
    assert_eq!(executor.view_mode, ViewMode::single_page(target_page_key));

    // Link-target block destinations enter Edit at byte offset zero.
    match &executor.editor_mode {
        crate::core::commands::EditorMode::Edit { cursor, .. } => {
            assert_eq!(cursor.block_id, target_block_id);
            assert_eq!(cursor.byte_offset, 0);
        }
        _ => panic!("Should be in Edit mode after block-reference navigation"),
    }
}

#[cfg(target_os = "linux")]
#[test]
fn test_collect_linux_launch_attempts_non_wsl_keeps_linux_fallback_order() {
    let url = "https://example.com";
    let attempts =
        CommandExecutor::collect_linux_launch_attempts(url, Some("firefox".to_string()), false);

    let signatures: Vec<(String, Vec<String>)> = attempts
        .iter()
        .map(|attempt| (attempt.program.clone(), attempt.args.clone()))
        .collect();

    let expected = vec![
        ("firefox".to_string(), vec![url.to_string()]),
        ("sensible-browser".to_string(), vec![url.to_string()]),
        ("gio".to_string(), vec!["open".to_string(), url.to_string()]),
        ("xdg-open".to_string(), vec![url.to_string()]),
    ];

    assert_eq!(signatures, expected);
}

#[cfg(target_os = "linux")]
#[test]
fn test_collect_linux_launch_attempts_wsl_includes_windows_fallbacks_before_linux() {
    let url = "https://example.com";
    let attempts = CommandExecutor::collect_linux_launch_attempts(url, None, true);

    let signatures: Vec<(String, Vec<String>)> = attempts
        .iter()
        .map(|attempt| (attempt.program.clone(), attempt.args.clone()))
        .collect();

    let expected = vec![
        ("wslview".to_string(), vec![url.to_string()]),
        (
            "powershell.exe".to_string(),
            vec![
                "-NoProfile".to_string(),
                "-Command".to_string(),
                "Start-Process 'https://example.com'".to_string(),
            ],
        ),
        (
            "/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe".to_string(),
            vec![
                "-NoProfile".to_string(),
                "-Command".to_string(),
                "Start-Process 'https://example.com'".to_string(),
            ],
        ),
        ("sensible-browser".to_string(), vec![url.to_string()]),
        ("gio".to_string(), vec!["open".to_string(), url.to_string()]),
        ("xdg-open".to_string(), vec![url.to_string()]),
    ];

    assert_eq!(signatures, expected);
}

#[cfg(target_os = "linux")]
#[test]
fn test_collect_linux_launch_attempts_wsl_passes_shell_metacharacters_as_one_literal() {
    let url = "https://example.com/?a=1&b=2;x|y'z";
    let attempts =
        CommandExecutor::collect_linux_launch_attempts(url, Some("my-browser".to_string()), true);

    let programs: Vec<&str> = attempts.iter().map(|a| a.program.as_str()).collect();
    assert_eq!(
        programs,
        vec![
            "my-browser",
            "wslview",
            "powershell.exe",
            "/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe",
            "sensible-browser",
            "gio",
            "xdg-open",
        ]
    );
    assert!(
        attempts.iter().all(|a| !a.program.contains("cmd.exe")),
        "WSL attempts must not use cmd.exe"
    );

    let expected_powershell_args = vec![
        "-NoProfile".to_string(),
        "-Command".to_string(),
        "Start-Process 'https://example.com/?a=1&b=2;x|y''z'".to_string(),
    ];
    for attempt in attempts
        .iter()
        .filter(|a| a.program.ends_with("powershell.exe"))
    {
        assert_eq!(attempt.args, expected_powershell_args);
    }
    assert_eq!(attempts[0].args, vec![url.to_string()]);
    assert_eq!(attempts[1].args, vec![url.to_string()]);
}

#[cfg(target_os = "linux")]
#[test]
fn test_collect_linux_launch_attempts_wsl_doubles_typographic_single_quotes() {
    let url = "https://a.example/\u{2019};calc.exe;\u{2018}\u{201A}\u{201B}'";
    let attempts = CommandExecutor::collect_linux_launch_attempts(url, None, true);

    let expected_powershell_args = vec![
        "-NoProfile".to_string(),
        "-Command".to_string(),
        "Start-Process 'https://a.example/\u{2019}\u{2019};calc.exe;\u{2018}\u{2018}\u{201A}\u{201A}\u{201B}\u{201B}'''"
            .to_string(),
    ];
    let powershell_attempts: Vec<_> = attempts
        .iter()
        .filter(|a| a.program.ends_with("powershell.exe"))
        .collect();
    assert_eq!(powershell_attempts.len(), 2);
    for attempt in powershell_attempts {
        assert_eq!(attempt.args, expected_powershell_args);
    }
}

#[cfg(target_os = "windows")]
#[test]
fn test_shell_execute_params_for_url_keeps_ampersand_and_nul_terminates() {
    let url = "https://example.com/?a=1&b=2";
    let params = crate::core::commands::ShellExecuteParams::for_url(url);

    let mut expected_file: Vec<u16> = url.encode_utf16().collect();
    expected_file.push(0);
    let mut expected_operation: Vec<u16> = "open".encode_utf16().collect();
    expected_operation.push(0);

    assert_eq!(params.file, expected_file);
    assert_eq!(params.operation, expected_operation);
    assert_eq!(params.file.iter().filter(|&&unit| unit == 0).count(), 1);
    assert_eq!(
        String::from_utf16(&params.file[..params.file.len() - 1]).unwrap(),
        url
    );
}

#[cfg(target_os = "linux")]
#[test]
fn test_run_url_launch_attempts_web_tries_next_launcher_after_failed_start() {
    // The immediate check of web URIs sees an exit status only by chance, so
    // the failing launcher is one that cannot be started at all.
    let missing = || crate::core::commands::UrlLaunchAttempt {
        program: "/nonexistent/sinota-test-launcher".to_string(),
        args: vec![],
    };
    let wait = crate::core::commands::UrlSchemeKind::Web.launch_wait();

    let result = CommandExecutor::run_url_launch_attempts(&[missing(), missing()], wait);
    assert!(result.is_err());

    let result = CommandExecutor::run_url_launch_attempts(
        &[
            missing(),
            crate::core::commands::UrlLaunchAttempt {
                program: "true".to_string(),
                args: vec![],
            },
        ],
        wait,
    );
    assert!(result.is_ok());
}

#[test]
fn test_url_scheme_kind_waits_one_second_for_other_schemes_only() {
    use crate::core::commands::UrlSchemeKind;

    assert_eq!(UrlSchemeKind::Web.launch_wait(), None);
    assert_eq!(
        UrlSchemeKind::Other.launch_wait(),
        Some(std::time::Duration::from_secs(1))
    );
}

/// Launch wait that a launcher ending on its own never reaches, not even on
/// an overloaded machine.
#[cfg(target_os = "linux")]
const AMPLE_LAUNCH_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// Launches a program that runs for 30 s and returns the time until the launch
/// reported success. `wait` must be far below the 20 s bound, which only
/// detects waiting for the program to exit and leaves room for machine load.
#[cfg(target_os = "linux")]
fn launch_long_running(wait: Option<std::time::Duration>) -> std::time::Duration {
    let attempts = [crate::core::commands::UrlLaunchAttempt {
        program: "sleep".to_string(),
        args: vec!["30".to_string()],
    }];

    let start = std::time::Instant::now();
    let result = CommandExecutor::run_url_launch_attempts(&attempts, wait);
    let elapsed = start.elapsed();

    assert!(result.is_ok());
    assert!(
        elapsed < std::time::Duration::from_secs(20),
        "launch unexpectedly blocked for {elapsed:?}"
    );
    elapsed
}

#[cfg(target_os = "linux")]
#[test]
fn test_run_url_launch_attempts_nonblocking_for_running_launcher() {
    launch_long_running(None);
}

#[test]
fn test_url_scheme_kind_classifies_http_and_https_case_insensitively_as_web() {
    use crate::core::commands::UrlSchemeKind;

    assert_eq!(UrlSchemeKind::of("https://example.com"), UrlSchemeKind::Web);
    assert_eq!(UrlSchemeKind::of("http://example.com"), UrlSchemeKind::Web);
    assert_eq!(UrlSchemeKind::of("HTTPS://example.com"), UrlSchemeKind::Web);
    assert_eq!(
        UrlSchemeKind::of("mailto:a@example.com"),
        UrlSchemeKind::Other
    );
    assert_eq!(UrlSchemeKind::of("tel:+491234"), UrlSchemeKind::Other);
    assert_eq!(
        UrlSchemeKind::of("onenote:https://example.com/x"),
        UrlSchemeKind::Other
    );
    assert_eq!(UrlSchemeKind::of("ftp://example.com"), UrlSchemeKind::Other);
    assert_eq!(
        UrlSchemeKind::of("httpx://example.com"),
        UrlSchemeKind::Other
    );
}

#[test]
fn test_browser_launcher_uses_browser_env_for_web_uris_only() {
    use crate::core::commands::UrlSchemeKind;

    let browser = || Some("firefox".to_string());
    assert_eq!(
        UrlSchemeKind::of("https://example.com").browser_launcher(browser()),
        Some("firefox".to_string())
    );
    assert_eq!(
        UrlSchemeKind::of("mailto:a@example.com").browser_launcher(browser()),
        None
    );
    assert_eq!(
        UrlSchemeKind::of("onenote:https://example.com/x").browser_launcher(browser()),
        None
    );
    assert_eq!(
        UrlSchemeKind::of("https://example.com").browser_launcher(None),
        None
    );
}

#[cfg(target_os = "linux")]
fn launch_signatures(
    attempts: &[crate::core::commands::UrlLaunchAttempt],
) -> Vec<(String, Vec<String>)> {
    attempts
        .iter()
        .map(|attempt| (attempt.program.clone(), attempt.args.clone()))
        .collect()
}

#[cfg(target_os = "linux")]
#[test]
fn test_collect_linux_launch_attempts_other_scheme_skips_browser_launchers() {
    for url in ["mailto:a@example.com", "onenote:https://example.com/x"] {
        for browser in [None, Some("firefox".to_string())] {
            let attempts = CommandExecutor::collect_linux_launch_attempts(url, browser, false);
            let expected = vec![
                ("xdg-open".to_string(), vec![url.to_string()]),
                ("gio".to_string(), vec!["open".to_string(), url.to_string()]),
            ];
            assert_eq!(launch_signatures(&attempts), expected, "url {url}");
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn test_collect_linux_launch_attempts_wsl_other_scheme_skips_browser_launchers() {
    for url in ["mailto:a@example.com", "onenote:https://example.com/x"] {
        for browser in [None, Some("firefox".to_string())] {
            let attempts = CommandExecutor::collect_linux_launch_attempts(url, browser, true);
            let powershell_args = vec![
                "-NoProfile".to_string(),
                "-Command".to_string(),
                format!("Start-Process '{url}'"),
            ];
            let expected = vec![
                ("wslview".to_string(), vec![url.to_string()]),
                ("powershell.exe".to_string(), powershell_args.clone()),
                (
                    "/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe".to_string(),
                    powershell_args,
                ),
                ("xdg-open".to_string(), vec![url.to_string()]),
                ("gio".to_string(), vec!["open".to_string(), url.to_string()]),
            ];
            assert_eq!(launch_signatures(&attempts), expected, "url {url}");
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn test_collect_linux_launch_attempts_web_without_browser_env() {
    let url = "https://example.com";
    let attempts = CommandExecutor::collect_linux_launch_attempts(url, None, false);
    let expected = vec![
        ("sensible-browser".to_string(), vec![url.to_string()]),
        ("gio".to_string(), vec!["open".to_string(), url.to_string()]),
        ("xdg-open".to_string(), vec![url.to_string()]),
    ];
    assert_eq!(launch_signatures(&attempts), expected);
}

#[cfg(target_os = "linux")]
#[test]
fn test_run_url_launch_attempts_other_scheme_succeeds_on_exit_zero() {
    let attempts = vec![crate::core::commands::UrlLaunchAttempt {
        program: "true".to_string(),
        args: vec![],
    }];

    let result = CommandExecutor::run_url_launch_attempts(&attempts, Some(AMPLE_LAUNCH_WAIT));
    assert!(result.is_ok());
}

#[cfg(target_os = "linux")]
#[test]
fn test_run_url_launch_attempts_other_scheme_treats_nonzero_exit_as_failure() {
    let failing = || crate::core::commands::UrlLaunchAttempt {
        program: "sh".to_string(),
        args: vec!["-c".to_string(), "sleep 0.1; exit 3".to_string()],
    };

    let result =
        CommandExecutor::run_url_launch_attempts(&[failing(), failing()], Some(AMPLE_LAUNCH_WAIT));
    assert!(result.is_err());

    let result = CommandExecutor::run_url_launch_attempts(
        &[
            failing(),
            crate::core::commands::UrlLaunchAttempt {
                program: "true".to_string(),
                args: vec![],
            },
        ],
        Some(AMPLE_LAUNCH_WAIT),
    );
    assert!(result.is_ok());
}

#[cfg(target_os = "linux")]
#[test]
fn test_run_url_launch_attempts_other_scheme_succeeds_after_wait_for_running_launcher() {
    let wait = std::time::Duration::from_millis(200);
    let elapsed = launch_long_running(Some(wait));

    assert!(elapsed >= wait, "launch waited only {elapsed:?}");
}

#[test]
fn test_http_link_open_failure_sets_persistent_error_alert() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

    let result = executor.handle_http_link_open_result(
        "https://example.com",
        Err(std::io::Error::other("launcher failed")),
    );

    assert!(result.success);
    assert!(
        result
            .invalidations
            .invalidations
            .iter()
            .any(|invalidation| matches!(
                invalidation,
                crate::core::commands::Invalidation::Layout
            ))
    );

    let alert = executor.status_alert().expect("error alert should be set");
    assert_eq!(alert.level, crate::core::commands::StatusAlertLevel::Error);
    assert_eq!(alert.message, "Failed to open URL");
}

#[test]
fn test_http_link_open_success_keeps_existing_alert_state() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.set_status_warning("existing warning".to_string());

    let result = executor.handle_http_link_open_result("https://example.com", Ok(()));
    assert!(result.success);
    assert!(result.invalidations.invalidations.is_empty());

    let alert = executor
        .status_alert()
        .expect("existing alert should remain unchanged");
    assert_eq!(
        alert.level,
        crate::core::commands::StatusAlertLevel::Warning
    );
    assert_eq!(alert.message, "existing warning");
}
