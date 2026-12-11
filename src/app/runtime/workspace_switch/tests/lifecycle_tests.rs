use std::fs;
use std::path::Path;

use super::super::*;
use super::SwitchContext;

fn dispatch_content_completion_key(
    key: crossterm::event::KeyEvent,
    context: &mut SwitchContext,
    keymap: &mut crate::ui::tui::Keymap,
) {
    let mut width = 80;
    let mut should_render = false;
    let root = crate::app::runtime::input_dispatch::dispatch_root_input_event(
        crossterm::event::Event::Key(key),
        &context.config,
        &mut context.executor,
        &mut context.runtime_state,
        &mut width,
        &mut should_render,
    );
    let crate::app::runtime::input_dispatch::RootInputEvent::KeyPress(key) = root else {
        panic!("root dispatcher did not classify keypress");
    };
    let normalized = crate::ui::input::NormalizedKey::from_crossterm(key);
    let link_index = context.executor.link_index().clone();
    if crate::app::runtime::input_dispatch::autocomplete::dispatch_page_link_autocomplete_key_event(
        &normalized,
        &mut context.executor,
        &mut context.runtime_state,
        &link_index,
        &mut context.autocomplete_ui,
        &mut should_render,
    ) {
        return;
    }
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = crate::ui::page_lifecycle_dialog::RenamePageDialogState::new();
    let mut delete_page_dialog = crate::ui::page_lifecycle_dialog::DeletePageDialogState::new();
    let mut move_page_dialog =
        crate::ui::page_lifecycle_dialog::MovePageToWorkspaceDialogState::new();
    assert!(matches!(
        crate::app::runtime::input_dispatch::commands::dispatch_command_key_event(
            &normalized,
            keymap,
            &mut context.executor,
            &mut context.runtime_state,
            &mut quick_open,
            &mut command_list,
            &mut workspace_switcher,
            &mut rename_page_dialog,
            &mut delete_page_dialog,
            &mut move_page_dialog,
            &[],
            context.workspace_dir.as_path(),
            &context.config,
            None,
            width,
            &mut should_render,
        ),
        crate::app::runtime::input_dispatch::commands::CommandDispatchOutcome::Handled
    ));
}

fn init_git_repo(path: &Path) {
    let repo = git2::Repository::init(path).unwrap();
    let mut config = repo.config().unwrap();
    config.set_str("user.name", "Test User").unwrap();
    config.set_str("user.email", "test@example.com").unwrap();
    config.set_bool("core.autocrlf", false).unwrap();
    fs::write(path.join("seed.md"), "seed").unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("seed.md")).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let signature = git2::Signature::now("Test User", "test@example.com").unwrap();
    repo.commit(Some("HEAD"), &signature, &signature, "seed", &tree, &[])
        .unwrap();
}

#[test]
fn workspace_switch_is_a_noop_without_a_pending_target() {
    let workspace = tempfile::tempdir().unwrap();
    let mut context = SwitchContext::new(workspace.path(), AppConfig::default());
    let mut pending_workspace_switch = None;

    process_pending_workspace_switch(
        &mut pending_workspace_switch,
        &context.config,
        &mut context.workspace_state,
        &context.workspace_state_path,
        &mut context.workspace_dir,
        &mut context.git_worker,
        80,
        &mut context.link_index,
        &mut context.executor,
        &mut context.runtime_state,
        WorkspaceUiState {
            quick_open: &mut context.quick_open,
            command_list: &mut context.command_list,
            workspace_switcher: &mut context.workspace_switcher,
            rename_page_dialog: &mut context.rename_page_dialog,
            delete_page_dialog: &mut context.delete_page_dialog,
            move_page_dialog: &mut context.move_page_dialog,
            autocomplete_ui: &mut context.autocomplete_ui,
        },
    );

    assert_eq!(context.workspace_dir, workspace.path());
    assert!(context.runtime_state.flash_message.is_none());
}

#[test]
fn workspace_switch_persists_target_to_context_state_file() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let mut context = SwitchContext::new(source.path(), AppConfig::default());

    context.switch_to(target.path());

    let persisted = WorkspaceState::load_from_path(&context.workspace_state_path);
    assert_eq!(persisted.last_opened, Some(target.path().to_path_buf()));
    assert_eq!(persisted.recent.first(), Some(&target.path().to_path_buf()));
}

#[test]
fn workspace_switch_indexes_tags_with_effective_configured_schemes() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    fs::create_dir_all(target.path().join("pages")).unwrap();
    fs::write(
        target.path().join("pages/Tags.md"),
        "- [Meeting #weekly](onenote:x)\n- #outside\n",
    )
    .unwrap();
    let mut config = AppConfig::default();
    config
        .links
        .schemes
        .insert("onenote".to_string(), "📓".to_string());
    config.resolve_link_schemes();
    let mut context = SwitchContext::new(source.path(), config);

    context.switch_to(target.path());

    let index = context.link_index.borrow();
    assert!(index.blocks_by_tag("weekly").is_empty());
    assert_eq!(index.tag_targets(), vec!["outside"]);
    let suggestions = crate::core::autocomplete::tag_suggestions(&index, "week");
    assert!(suggestions.is_empty());
    let outside_suggestions = crate::core::autocomplete::tag_suggestions(&index, "out");
    assert_eq!(
        outside_suggestions
            .iter()
            .map(|suggestion| suggestion.tag.as_str())
            .collect::<Vec<_>>(),
        vec!["outside"]
    );
}

#[test]
fn workspace_switch_clears_source_git_status_and_worker_for_non_git_target() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    init_git_repo(source.path());
    fs::create_dir_all(target.path().join("pages")).unwrap();
    let mut config = AppConfig::default();
    config.git.enabled = true;
    let mut context = SwitchContext::new(source.path(), config);
    context.git_worker = GitWorker::new(
        source.path().to_path_buf(),
        context.config.git.poll_interval_seconds,
    )
    .ok();
    context.runtime_state.last_git_status = Some(crate::ui::status_bar::GitStatusDisplay {
        text: "Git: *1".to_string(),
        color: Some(ratatui::style::Color::Yellow),
    });
    context.runtime_state.last_git_running = true;

    context.switch_to(target.path());

    assert_eq!(context.workspace_dir, target.path());
    assert!(context.runtime_state.last_git_status.is_none());
    assert!(!context.runtime_state.last_git_running);
    assert!(context.git_worker.is_none());
}

#[test]
fn workspace_switch_creates_a_worker_for_mount_only_git_target() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let mount = tempfile::tempdir().unwrap();
    init_git_repo(mount.path());
    fs::create_dir_all(target.path().join(".sinota")).unwrap();
    fs::write(
        target.path().join(".sinota/mounts.toml"),
        format!(
            "version = 1\n[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount.path())
        ),
    )
    .unwrap();
    let mut config = AppConfig::default();
    config.git.enabled = true;
    let mut context = SwitchContext::new(source.path(), config);

    context.switch_to(target.path());

    assert_eq!(context.workspace_dir, target.path());
    assert!(context.git_worker.is_some());
    if let Some(worker) = context.git_worker.take() {
        worker.shutdown();
    }
}

#[test]
fn workspace_switch_discards_split_view_runtime_state_without_skipping_dirty_save() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    fs::create_dir_all(target.path().join("pages")).unwrap();
    fs::write(target.path().join("pages/Target.md"), "- target\n").unwrap();
    let mut context = SwitchContext::new(source.path(), AppConfig::default());
    let source_key = context
        .executor
        .document
        .get_or_create_page("Source".to_string())
        .key
        .clone();
    let source_block = context.executor.document.create_block_with_text("source");
    assert!(
        context
            .executor
            .document
            .add_root_block_to_page(&source_key, source_block)
    );
    assert!(
        context
            .executor
            .execute(crate::core::commands::Command::OpenPageByName {
                query: "Source".to_string(),
            })
            .success
    );
    let reference_key = context
        .executor
        .document
        .get_or_create_page("Reference".to_string())
        .key
        .clone();
    assert!(
        context
            .executor
            .execute(crate::core::commands::Command::OpenInReferencePane {
                target: crate::core::view_state::ViewTarget::SinglePage(reference_key),
            })
            .success
    );
    context.executor.document.mark_page_dirty(&source_key);
    context.runtime_state.reference_pane_visible = true;
    context
        .runtime_state
        .reference_pane_render
        .viewport
        .set_scroll_offset(29);

    context.switch_to(target.path());

    assert!(source.path().join("pages/Source.md").exists());
    assert!(context.executor.pane_state.reference().is_none());
    assert_eq!(
        context.executor.pane_state.active_pane(),
        crate::core::view_state::PaneId::Primary
    );
    assert!(!context.runtime_state.reference_pane_visible);
    assert_eq!(
        context
            .runtime_state
            .reference_pane_render
            .viewport
            .scroll_offset(),
        0
    );
}

#[test]
fn workspace_switch_rebuilds_cockpit_from_target_workspace_and_mount_identity() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let mount = tempfile::tempdir().unwrap();
    fs::create_dir_all(target.path().join("pages")).unwrap();
    fs::create_dir_all(target.path().join(".sinota")).unwrap();
    fs::write(
        target.path().join("pages/Local.md"),
        "- TODO target local task\n",
    )
    .unwrap();
    fs::write(
        target.path().join(".sinota/mounts.toml"),
        format!(
            "version = 1\n[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount.path())
        ),
    )
    .unwrap();
    fs::write(mount.path().join("Mounted.md"), "- TODO mounted task\n").unwrap();

    let mut context = SwitchContext::new(source.path(), AppConfig::default());
    let old_page = context
        .executor
        .document
        .get_or_create_page("Old Workspace".to_string())
        .key
        .clone();
    let old_task = context
        .executor
        .document
        .create_block_with_text("TODO old workspace task");
    assert!(
        context
            .executor
            .document
            .add_root_block_to_page(&old_page, old_task)
    );
    assert!(
        context
            .executor
            .execute(crate::core::commands::Command::OpenTasksOverview)
            .success
    );
    assert!(
        context
            .executor
            .collect_tasks_overview_projection()
            .iter()
            .any(|row| row.source_block_id() == Some(old_task))
    );
    let rows_key = crate::app::runtime::state::TasksOverviewVisualRowsKey::new(
        crate::app::runtime::state::TasksOverviewVisualRowsInputs {
            document: &context.executor.document,
            options: context.executor.tasks_overview_options(),
            page_title: "Tasks Overview",
            wrap_width: 80,
            viewport_size: (80, 24),
            visual_config: &context.config.visual,
            inline_image_kind: crate::ui::inline_images::InlineImageMachineKind::Disabled,
            inline_image_cell_size: None,
            inline_image_dimensions:
                crate::app::runtime::state::inline_image_dimensions_fingerprint(
                    &context.runtime_state.inline_image_dimension_cache,
                ),
        },
    )
    .expect("disabled inline images should allow row caching");
    context.runtime_state.tasks_overview_visual_rows_cache = Some((
        rows_key,
        std::rc::Rc::from(Vec::<crate::ui::renderer::PageVisualRow>::new()),
        std::rc::Rc::new(std::collections::HashMap::new()),
        false,
    ));

    context.switch_to(target.path());
    assert_eq!(context.workspace_dir, target.path());
    assert!(
        context
            .runtime_state
            .tasks_overview_visual_rows_cache
            .is_none()
    );
    assert!(context.executor.document.get_page(&old_page).is_none());
    assert!(
        context
            .executor
            .execute(crate::core::commands::Command::OpenTasksOverview)
            .success
    );
    let projection = context.executor.collect_tasks_overview_projection();
    let task_rows: Vec<_> = projection
        .iter()
        .filter_map(|row| match row {
            crate::core::view_mode::TasksOverviewProjectionRow::Task {
                source_page_key,
                source_block_id,
                ..
            } => Some((source_page_key, source_block_id)),
            _ => None,
        })
        .collect();
    assert_eq!(task_rows.len(), 2);
    assert!(task_rows.iter().all(|(_, id)| **id != old_task));
    let local_page = crate::core::document::PageKey::from_name("Local");
    assert!(task_rows.iter().any(|(page, id)| {
        **page == local_page
            && context
                .executor
                .document
                .get_block(id)
                .unwrap()
                .text_content()
                == "TODO target local task"
    }));
    let mounted_page = crate::core::document::PageKey::from_name("Mounted");
    let mounted_source = task_rows
        .iter()
        .find(|(page, _)| **page == mounted_page)
        .expect("mounted task must retain its source page identity");
    assert_eq!(
        context
            .executor
            .document
            .get_block(mounted_source.1)
            .unwrap()
            .text_content(),
        "TODO mounted task"
    );
    assert!(matches!(
        context
            .executor
            .document
            .get_page(&mounted_page)
            .unwrap()
            .origin,
        crate::core::document::PageOrigin::Mounted { ref mount_alias, .. }
            if mount_alias == "kb"
    ));
}

#[test]
fn workspace_switch_replaces_warmed_content_key_cache() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let mut context = SwitchContext::new(source.path(), AppConfig::default());
    let source_key = context
        .executor
        .document
        .get_or_create_page("Source".into())
        .key
        .clone();
    let source_seed = context
        .executor
        .document
        .create_block_with_text("Seed\nsource_only:: value");
    context
        .executor
        .document
        .add_root_block_to_page(&source_key, source_seed);
    let source_block = context
        .executor
        .document
        .create_block_with_text("Heading\n");
    context
        .executor
        .document
        .add_root_block_to_page(&source_key, source_block);
    context.executor.document.mark_page_dirty(&source_key);
    std::fs::create_dir_all(source.path().join("pages")).unwrap();
    crate::core::persistence::save_page(
        &mut context.executor.document,
        &source_key,
        source.path(),
        &context.config,
    )
    .unwrap();
    let source_keys = crate::core::autocomplete::content_block_keys(&context.executor.document);
    assert!(source_keys.iter().any(|key| key == "source_only"));
    context.executor.view_mode = crate::core::view_mode::ViewMode::single_page(source_key.clone());
    crate::core::commands::test_helpers::set_cursor(
        &mut context.executor,
        source_block,
        "Heading\n".len(),
    );
    let mut keymap = crate::ui::tui::Keymap::arrow_first();
    for ch in "::".chars() {
        dispatch_content_completion_key(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut context,
            &mut keymap,
        );
    }
    let stale_source_session = context
        .executor
        .content_block_key_autocomplete
        .clone()
        .expect("source workspace opens content-key completion");

    let mut target_doc = crate::core::document::Document::new();
    let target_key = target_doc.get_or_create_page("Target".into()).key.clone();
    let target_block = target_doc.create_block_with_text("Heading\n");
    let target_seed = target_doc.create_block_with_text("Seed\ntarget_only:: value");
    target_doc.add_root_block_to_page(&target_key, target_seed);
    target_doc.add_root_block_to_page(&target_key, target_block);
    target_doc.mark_page_dirty(&target_key);
    std::fs::create_dir_all(target.path().join("pages")).unwrap();
    crate::core::persistence::save_page(
        &mut target_doc,
        &target_key,
        target.path(),
        &context.config,
    )
    .unwrap();

    context.switch_to(target.path());
    assert!(context.executor.content_block_key_autocomplete.is_none());
    let loaded_target = context.executor.document.get_page(&target_key).unwrap();
    let loaded_target_block = loaded_target
        .root_blocks
        .iter()
        .copied()
        .find(|id| {
            context
                .executor
                .document
                .get_block(id)
                .unwrap()
                .text_content()
                == "Heading\n"
        })
        .unwrap();
    context.executor.view_mode = crate::core::view_mode::ViewMode::single_page(target_key.clone());
    crate::core::commands::test_helpers::set_cursor(
        &mut context.executor,
        loaded_target_block,
        "Heading\n".len(),
    );
    for ch in "::".chars() {
        dispatch_content_completion_key(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut context,
            &mut keymap,
        );
    }
    let target_session = context
        .executor
        .content_block_key_autocomplete
        .clone()
        .expect("target workspace opens completion after switch");

    let before_stale_attempt = context
        .executor
        .document
        .get_block(&loaded_target_block)
        .unwrap()
        .text_content();
    let mut colliding_stale_session = stale_source_session;
    colliding_stale_session.block_id = loaded_target_block;
    colliding_stale_session.workspace_generation = context.executor.document.workspace_generation();
    colliding_stale_session.line_start = target_session.line_start;
    colliding_stale_session.replace_end = target_session.replace_end;
    colliding_stale_session.query = target_session.query.clone();
    colliding_stale_session.line_snapshot = target_session.line_snapshot.clone();
    context.executor.content_block_key_autocomplete = Some(colliding_stale_session);
    let stale_result = context.executor.execute(
        crate::core::commands::Command::InsertContentBlockKeyAutocomplete {
            replacement: "source_only".into(),
        },
    );
    assert!(
        !stale_result.success,
        "source session must not edit target workspace"
    );
    assert_eq!(
        context
            .executor
            .document
            .get_block(&loaded_target_block)
            .unwrap()
            .text_content(),
        before_stale_attempt
    );
    context.executor.content_block_key_autocomplete = None;

    for _ in 0..2 {
        dispatch_content_completion_key(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Backspace,
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut context,
            &mut keymap,
        );
    }
    for ch in "::tar".chars() {
        dispatch_content_completion_key(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut context,
            &mut keymap,
        );
    }
    let active = context
        .executor
        .content_block_key_autocomplete
        .as_ref()
        .expect("target workspace opens completion through root dispatch");
    assert!(active.key_pool.iter().any(|key| key == "target_only"));
    assert!(!active.key_pool.iter().any(|key| key == "source_only"));
    let visible = crate::core::autocomplete::content_block_key_suggestions_from_pool(
        &active.key_pool,
        &active.query,
        false,
        true,
    );
    assert_eq!(visible, ["target_only"]);
    assert_eq!(context.autocomplete_ui.selected, 0);
    dispatch_content_completion_key(
        crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Enter,
            crossterm::event::KeyModifiers::NONE,
        ),
        &mut context,
        &mut keymap,
    );
    assert_eq!(
        context
            .executor
            .document
            .get_block(&loaded_target_block)
            .unwrap()
            .text_content(),
        "Heading\ntarget_only:: "
    );
    assert!(
        !context
            .executor
            .content_block_key_autocomplete
            .as_ref()
            .is_some_and(|state| state.key_pool.iter().any(|key| key == "source_only"))
    );
    crate::core::persistence::save_page(
        &mut context.executor.document,
        &target_key,
        target.path(),
        &context.config,
    )
    .unwrap();
    let saved = std::fs::read_to_string(target.path().join("pages/Target.md")).unwrap();
    assert_eq!(
        saved,
        crate::core::document::LineEnding::platform_native()
            .apply("- Seed\n  target_only:: value\n- Heading\n  target_only:: \n")
    );

    let target_keys = crate::core::autocomplete::content_block_keys(&context.executor.document);
    assert!(target_keys.iter().any(|key| key == "target_only"));
    assert!(!target_keys.iter().any(|key| key == "source_only"));
}

#[test]
fn pending_tracking_prefix_cannot_target_a_different_workspace() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let mut context = SwitchContext::new(source.path(), AppConfig::default());
    let source_page = context
        .executor
        .document
        .get_or_create_page("Source Tasks".into())
        .key
        .clone();
    let source_task = context
        .executor
        .document
        .create_block_with_text("TODO Source task");
    context
        .executor
        .document
        .add_root_block_to_page(&source_page, source_task);
    context.executor.document.mark_page_dirty(&source_page);
    fs::create_dir_all(source.path().join("pages")).unwrap();
    crate::core::persistence::save_page(
        &mut context.executor.document,
        &source_page,
        source.path(),
        &context.config,
    )
    .unwrap();
    context.executor.view_mode = crate::core::view_mode::ViewMode::single_page(source_page.clone());
    crate::core::commands::test_helpers::set_cursor(&mut context.executor, source_task, 4);

    let mut target_doc = crate::core::document::Document::new();
    let target_page = target_doc
        .get_or_create_page("Target Tasks".into())
        .key
        .clone();
    let target_task = target_doc.create_block_with_text("TODO Target task");
    target_doc.add_root_block_to_page(&target_page, target_task);
    target_doc.mark_page_dirty(&target_page);
    fs::create_dir_all(target.path().join("pages")).unwrap();
    crate::core::persistence::save_page(
        &mut target_doc,
        &target_page,
        target.path(),
        &context.config,
    )
    .unwrap();
    let source_file = crate::core::persistence::page_file_path(
        &source_page,
        &context
            .executor
            .document
            .get_page(&source_page)
            .unwrap()
            .display_name,
        source.path(),
        &context.config.persistence,
        false,
    )
    .unwrap();
    let source_disk_before = fs::read_to_string(&source_file).unwrap();
    let undo_before = context.executor.undo_stack_len();

    let mut keymap = crate::ui::tui::Keymap::arrow_first();
    for (code, modifiers) in [
        (
            crossterm::event::KeyCode::Char('k'),
            crossterm::event::KeyModifiers::CONTROL,
        ),
        (
            crossterm::event::KeyCode::Char('z'),
            crossterm::event::KeyModifiers::NONE,
        ),
    ] {
        dispatch_content_completion_key(
            crossterm::event::KeyEvent::new(code, modifiers),
            &mut context,
            &mut keymap,
        );
    }
    assert!(keymap.has_pending());

    context.switch_to(target.path());
    let loaded_target_page = context.executor.document.get_page(&target_page).unwrap();
    let loaded_target_task = loaded_target_page
        .root_blocks
        .iter()
        .copied()
        .find(|id| {
            context
                .executor
                .document
                .get_block(id)
                .unwrap()
                .text_content()
                == "TODO Target task"
        })
        .expect("target task loaded after workspace switch");
    let target_before = context
        .executor
        .document
        .get_block(&loaded_target_task)
        .unwrap()
        .text_content();

    dispatch_content_completion_key(
        crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('s'),
            crossterm::event::KeyModifiers::NONE,
        ),
        &mut context,
        &mut keymap,
    );

    assert_eq!(
        context
            .executor
            .document
            .get_block(&loaded_target_task)
            .unwrap()
            .text_content(),
        target_before
    );
    assert_eq!(context.executor.undo_stack_len(), undo_before);
    assert_eq!(
        fs::read_to_string(&source_file).unwrap(),
        source_disk_before
    );
}
