use std::path::Path;

use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;
use crate::core::document::Document;
use crate::core::logging::LogLevel;
use crate::core::persistence::{
    PersistenceError, SaveConflictKind, SaveReport, is_new_page_without_text, save_dirty_pages,
    write_recovery_artifact_excluding,
};

use super::save_pipeline::flush_autosave_pipeline;

type ShutdownSaveDirtyPagesFn =
    fn(&mut Document, &Path, &AppConfig) -> Result<SaveReport, PersistenceError>;

pub(crate) fn process_shutdown(
    config: &AppConfig,
    workspace_dir: &Path,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) {
    process_shutdown_with_save_dirty_pages(
        config,
        workspace_dir,
        executor,
        runtime_state,
        save_dirty_pages,
    );
}

fn process_shutdown_with_save_dirty_pages(
    config: &AppConfig,
    workspace_dir: &Path,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    save_dirty_pages_fn: ShutdownSaveDirtyPagesFn,
) {
    #[cfg(feature = "perf")]
    crate::log_event!(
        LogLevel::Warn,
        "PERF_SUMMARY",
        "general" => crate::core::perf::stats().summary(),
        "inline_images" => crate::core::perf::stats().inline_image_summary()
    );

    flush_autosave_pipeline(config, executor, runtime_state, None);

    let excluded = super::conflict_resolution::pages_covered_by_conflict_copy(
        config,
        workspace_dir,
        executor,
        runtime_state,
    );
    if executor.document.dirty_page_count() > 0 {
        match write_recovery_artifact_excluding(&executor.document, workspace_dir, &excluded) {
            Ok(_) => {
                runtime_state.last_recovery_snapshot_time = Some(std::time::Instant::now());
            }
            Err(e) => {
                crate::log_event!(
                    LogLevel::Warn,
                    "RECOVERY_WRITE_FAILED",
                    "error" => e.to_string()
                );
            }
        }
    }

    // Shutdown: Save dirty pages before exiting (spec 4.1)
    match save_dirty_pages_fn(&mut executor.document, workspace_dir, config) {
        Ok(report) => {
            // Pages whose file changed on disk keep both versions: the local
            // edits become a conflict copy (spec/96-file-reload.md section 4.3).
            // The recovery artifact leaves out `settled_pages`.
            let mut settled_pages = excluded.clone();
            for conflict in &report.conflicts {
                if excluded.contains(&conflict.page_key) {
                    // Its local version is already in a conflict copy.
                    continue;
                }
                if conflict.kind == SaveConflictKind::Modified
                    && is_new_page_without_text(&executor.document, &conflict.page_key)
                {
                    // Nothing to keep: the file is left alone.
                    settled_pages.insert(conflict.page_key.clone());
                    continue;
                }
                match crate::core::reload::resolve_conflict_headless(
                    &mut executor.document,
                    &conflict.page_key,
                    conflict.kind,
                    workspace_dir,
                    config,
                    chrono::Local::now().naive_local(),
                ) {
                    Ok(copy) => {
                        if executor
                            .document
                            .get_page(&conflict.page_key)
                            .is_some_and(|page| page.dirty)
                        {
                            // The copy exists but the disk version could not
                            // be loaded: never recover the page over the file.
                            settled_pages.insert(conflict.page_key.clone());
                        }
                        crate::log_event!(
                            LogLevel::Warn,
                            "SAVE_CONFLICT_RESOLVED",
                            "page" => conflict.page_key.as_str(),
                            "kind" => format!("{:?}", conflict.kind),
                            "copy" => copy.display_name
                        );
                    }
                    Err(error) => crate::log_event!(
                        LogLevel::Error,
                        "SAVE_CONFLICT_COPY_FAILED",
                        "page" => conflict.page_key.as_str(),
                        "error" => error.to_string()
                    ),
                }
            }
            if report.saved_pages > 0 {
                crate::log_event!(
                    LogLevel::Info,
                    "SHUTDOWN_SAVE_COMPLETED",
                    "saved_pages" => report.saved_pages
                );
            }
            if !report.warnings.is_empty() {
                crate::log_event!(
                    LogLevel::Warn,
                    "SHUTDOWN_SAVE_REPAIRED_FRONTMATTER",
                    "warning_count" => report.warnings.len()
                );
            }
            for failure in &report.failed {
                crate::log_event!(
                    LogLevel::Warn,
                    "SHUTDOWN_SAVE_FAILED",
                    "page" => failure.page_key.as_str(),
                    "error" => failure.error.as_str()
                );
            }
            // Keep exactly the pages which are still unsaved and not settled;
            // with none left, this removes the artifact.
            match write_recovery_artifact_excluding(
                &executor.document,
                workspace_dir,
                &settled_pages,
            ) {
                Ok(0) => runtime_state.last_recovery_snapshot_time = None,
                Ok(_) => {}
                Err(e) => crate::log_event!(
                    LogLevel::Warn,
                    "RECOVERY_WRITE_FAILED",
                    "error" => e.to_string()
                ),
            }
        }
        Err(e) => {
            crate::log_event!(
                LogLevel::Warn,
                "SHUTDOWN_SAVE_FAILED",
                "error" => e.to_string()
            );
            // Continue with shutdown - don't prevent exit
        }
    }

    // Shutdown: Stop file watcher thread (PERF-6)
    if let Some(watcher) = runtime_state.file_watcher.take() {
        watcher.shutdown();
    }

    runtime_state.save_pipeline.shutdown();
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use tempfile::TempDir;

    use super::*;
    use crate::app::runtime::state::AppRuntimeState;
    use crate::core::config::AppConfig;
    use crate::core::document::{Document, PageKey};
    use crate::core::index::LinkIndex;
    use crate::core::persistence::{
        PersistenceError, SaveReport, recover_dirty_pages, recovery_artifact_path_for_tests,
        write_recovery_artifact,
    };

    fn setup_dirty_runtime(
        page_name: &str,
        block_text: &str,
    ) -> (
        TempDir,
        AppConfig,
        CommandExecutor,
        AppRuntimeState,
        PageKey,
    ) {
        let workspace = tempfile::tempdir().unwrap();
        let mut config = AppConfig::default();
        config.reload.enabled = false;

        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        let page_key = executor
            .document
            .get_or_create_page(page_name.to_string())
            .key
            .clone();
        let block_id = executor.document.create_block_with_text(block_text);
        assert!(
            executor
                .document
                .add_root_block_to_page(&page_key, block_id)
        );
        executor.document.mark_page_dirty(&page_key);

        let runtime_state = AppRuntimeState::new_with_workspace_watch(
            &config,
            config.visual.clone(),
            workspace.path(),
            &executor,
            false,
        );

        (workspace, config, executor, runtime_state, page_key)
    }

    fn recovered_root_text(workspace: &TempDir, page_key: &PageKey) -> String {
        let texts = recovered_root_texts(workspace);
        texts.get(page_key).unwrap().clone()
    }

    fn recovered_root_texts(workspace: &TempDir) -> std::collections::HashMap<PageKey, String> {
        let mut recovered = Document::new();
        recover_dirty_pages(&mut recovered, workspace.path()).unwrap();
        recovered
            .pages()
            .map(|page| {
                let block_id = page.root_blocks[0];
                let text = recovered
                    .get_block(&block_id)
                    .unwrap()
                    .text_content()
                    .to_string();
                (page.key.clone(), text)
            })
            .collect()
    }

    fn simulated_partial_shutdown_save_failure(
        document: &mut Document,
        _workspace_dir: &Path,
        _config: &AppConfig,
    ) -> Result<SaveReport, PersistenceError> {
        document.mark_page_clean(&PageKey::from_name("Partial Saved"));
        Err(PersistenceError::Io(std::io::Error::other(
            "simulated partial shutdown save failure",
        )))
    }

    #[test]
    fn shutdown_save_failure_after_immediate_dirty_edit_leaves_latest_recovery_artifact() {
        let (workspace, config, mut executor, mut runtime_state, page_key) =
            setup_dirty_runtime("Immediate Dirty", "latest unsaved shutdown edit");
        std::fs::write(
            workspace.path().join(&config.persistence.pages_directory),
            b"not a dir",
        )
        .unwrap();

        process_shutdown(&config, workspace.path(), &mut executor, &mut runtime_state);

        let artifact_path = recovery_artifact_path_for_tests(workspace.path());
        assert!(
            artifact_path.exists(),
            "failed shutdown save must preserve a recovery artifact"
        );
        assert_eq!(
            recovered_root_text(&workspace, &page_key),
            "latest unsaved shutdown edit"
        );
        assert!(
            executor.document.get_page(&page_key).unwrap().dirty,
            "failed shutdown save must leave the in-memory page dirty"
        );
    }

    #[test]
    fn simulated_partial_shutdown_save_failure_preserves_recovery_for_unsaved_pages() {
        let (workspace, config, mut executor, mut runtime_state, saved_key) =
            setup_dirty_runtime("Partial Saved", "content saved before failure");
        let unsaved_key = executor
            .document
            .get_or_create_page("Partial Unsaved".to_string())
            .key
            .clone();
        let unsaved_block = executor
            .document
            .create_block_with_text("content still unsaved after failure");
        assert!(
            executor
                .document
                .add_root_block_to_page(&unsaved_key, unsaved_block)
        );
        executor.document.mark_page_dirty(&unsaved_key);

        process_shutdown_with_save_dirty_pages(
            &config,
            workspace.path(),
            &mut executor,
            &mut runtime_state,
            simulated_partial_shutdown_save_failure,
        );

        assert!(
            recovery_artifact_path_for_tests(workspace.path()).exists(),
            "partial shutdown save failure must not clear recovery"
        );
        assert!(
            !executor.document.get_page(&saved_key).unwrap().dirty,
            "the simulated successful page should be clean"
        );
        assert!(
            executor.document.get_page(&unsaved_key).unwrap().dirty,
            "the unsaved page must remain dirty"
        );
        let recovered_texts = recovered_root_texts(&workspace);
        assert_eq!(
            recovered_texts.get(&unsaved_key).unwrap(),
            "content still unsaved after failure"
        );
    }

    #[test]
    fn shutdown_keeps_a_foreign_file_of_a_new_page() {
        for (text, copies) in [("local", 1), ("", 0)] {
            let (workspace, config, mut executor, mut runtime_state, page_key) =
                setup_dirty_runtime("Foreign", text);
            let pages = workspace.path().join(&config.persistence.pages_directory);
            std::fs::create_dir_all(&pages).unwrap();
            let file = pages.join("Foreign.md");
            std::fs::write(&file, "- foreign\n").unwrap();

            process_shutdown(&config, workspace.path(), &mut executor, &mut runtime_state);

            assert_eq!(std::fs::read_to_string(&file).unwrap(), "- foreign\n");
            let files = std::fs::read_dir(&pages).unwrap().count();
            assert_eq!(files, 1 + copies, "{text:?}");
            assert!(
                !recovery_artifact_path_for_tests(workspace.path()).exists(),
                "{text:?}: {page_key:?} leaves nothing to recover"
            );
        }
    }

    #[test]
    fn successful_shutdown_save_clears_recovery_artifact() {
        let (workspace, config, mut executor, mut runtime_state, page_key) =
            setup_dirty_runtime("Clean Shutdown", "saved content");
        write_recovery_artifact(&executor.document, workspace.path()).unwrap();
        assert!(recovery_artifact_path_for_tests(workspace.path()).exists());

        process_shutdown(&config, workspace.path(), &mut executor, &mut runtime_state);

        assert!(
            !recovery_artifact_path_for_tests(workspace.path()).exists(),
            "successful shutdown save must clear the recovery artifact"
        );
        assert!(
            !executor.document.get_page(&page_key).unwrap().dirty,
            "successful shutdown save must mark the page clean"
        );
    }
}
