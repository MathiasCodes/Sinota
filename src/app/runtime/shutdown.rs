use std::collections::HashSet;
use std::path::Path;

use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;
use crate::core::document::{Document, PageKey};
use crate::core::logging::LogLevel;
use crate::core::persistence::{
    PersistenceError, RunningSaves, SaveConflictKind, SaveFailure, SaveReport,
    is_new_page_without_text, prepare_page_save, return_released_block_ids, save_dirty_pages,
    save_page,
};

use super::recovery_store::{
    RecoveryState, exit_message, prepare_dirty_saves, saved_contents, store_recovery,
};
use super::save_pipeline::flush_autosave_pipeline;

type ShutdownSaveDirtyPagesFn =
    fn(&mut Document, &Path, &AppConfig) -> Result<SaveReport, PersistenceError>;
pub(super) type ShutdownSavePageFn =
    fn(&mut Document, &PageKey, &Path, &AppConfig) -> Result<SaveReport, PersistenceError>;

/// Save what is unsaved. Returns what the user has to know after the terminal
/// is restored, if text could not be stored in the workspace.
pub(crate) fn process_shutdown(
    config: &AppConfig,
    workspace_dir: &Path,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) -> Option<String> {
    process_shutdown_with_save_dirty_pages(
        config,
        workspace_dir,
        executor,
        runtime_state,
        save_dirty_pages,
        save_page,
    )
}

/// [`process_shutdown`] with the two writes of pages given by the caller.
pub(super) fn process_shutdown_with_save_dirty_pages(
    config: &AppConfig,
    workspace_dir: &Path,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    save_dirty_pages_fn: ShutdownSaveDirtyPagesFn,
    save_page_fn: ShutdownSavePageFn,
) -> Option<String> {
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
    let mut message = None;
    let mut repairs = Vec::new();
    if executor.document.dirty_page_count() > 0 {
        // The repairs of the save are part of the stored text.
        let saves = prepare_dirty_saves(config, workspace_dir, &mut executor.document);
        message = exit_message(&store_recovery(
            config,
            workspace_dir,
            &executor.document,
            &mut runtime_state.recovery,
            &excluded,
            &saved_contents(&saves),
        ));
        repairs = saves.into_iter().flat_map(|save| save.warnings).collect();
    }

    // Shutdown: Save dirty pages before exiting (spec 4.1)
    match save_dirty_pages_fn(&mut executor.document, workspace_dir, config) {
        Ok(mut report) => {
            report.extend_warnings(repairs);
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
            save_returned_ids(
                &mut executor.document,
                workspace_dir,
                config,
                &mut runtime_state.recovery,
                &settled_pages,
                &mut report,
                save_page_fn,
            );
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
            message = exit_message(&store_recovery(
                config,
                workspace_dir,
                &executor.document,
                &mut runtime_state.recovery,
                &settled_pages,
                &RunningSaves::new(),
            ));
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
    message
}

/// Give back the IDs which the conflict resolutions have released and write
/// the pages which lack the `id::` line (spec/95-persistence.md section 10.3).
/// No other page is written again. As before any save, the artifact holds the
/// text of these writes first (section 10.4).
fn save_returned_ids(
    document: &mut Document,
    workspace_dir: &Path,
    config: &AppConfig,
    recovery: &mut RecoveryState,
    settled_pages: &HashSet<PageKey>,
    report: &mut SaveReport,
    save_page_fn: ShutdownSavePageFn,
) {
    let returned = return_released_block_ids(document, workspace_dir, &config.persistence);
    let pages: HashSet<PageKey> = returned
        .into_iter()
        .map(|id| id.page_key)
        .filter(|key| !settled_pages.contains(key))
        .filter(|key| document.get_page(key).is_some_and(|page| page.dirty))
        .collect();
    if pages.is_empty() {
        return;
    }
    // A page which cannot be prepared is reported by its save.
    let saves: Vec<_> = pages
        .iter()
        .filter_map(|key| prepare_page_save(document, key, workspace_dir, config).ok())
        .collect();
    // The result is left to the store after the writes, which also follows a
    // failure here.
    let _ = store_recovery(
        config,
        workspace_dir,
        document,
        recovery,
        settled_pages,
        &saved_contents(&saves),
    );
    report.extend_warnings(saves.into_iter().flat_map(|save| save.warnings).collect());
    for page_key in &pages {
        // A page which is not written stays dirty and goes into the artifact.
        let error = match save_page_fn(document, page_key, workspace_dir, config) {
            Ok(saved) if saved.conflicts.is_empty() => {
                document.mark_page_clean(page_key);
                report.saved_pages += 1;
                report.extend_warnings(saved.warnings);
                continue;
            }
            Ok(_) => "the page file changed on disk".to_string(),
            Err(error) => error.to_string(),
        };
        report.failed.push(SaveFailure {
            page_key: page_key.clone(),
            error,
        });
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use tempfile::TempDir;

    use super::*;
    use crate::app::runtime::state::AppRuntimeState;
    use crate::core::config::AppConfig;
    use crate::core::index::LinkIndex;
    use crate::core::persistence::{
        recover_dirty_pages, recovery_artifact_path_for_tests, write_recovery_artifact,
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

    /// Keep a copy of the artifact as it is when the pages are saved.
    fn keep_artifact_and_save(
        document: &mut Document,
        workspace_dir: &Path,
        config: &AppConfig,
    ) -> Result<SaveReport, PersistenceError> {
        std::fs::copy(
            recovery_artifact_path_for_tests(workspace_dir),
            workspace_dir.join("artifact-before-save.json"),
        )?;
        save_dirty_pages(document, workspace_dir, config)
    }

    #[test]
    fn shutdown_stores_the_repaired_text_which_it_saves() {
        let (workspace, config, mut executor, mut runtime_state, page_key) =
            setup_dirty_runtime("Page", "title:: Page");
        let document = &mut executor.document;
        let property = document.get_page(&page_key).unwrap().root_blocks[0];
        let child = document.create_block_with_text("child");
        document.get_block_mut(&child).unwrap().parent = Some(property);
        let property = document.get_block_mut(&property).unwrap();
        property.block_type = crate::core::document::BlockType::Property;
        property.children.push(child);

        process_shutdown_with_save_dirty_pages(
            &config,
            workspace.path(),
            &mut executor,
            &mut runtime_state,
            keep_artifact_and_save,
            save_page,
        );

        let stored = std::fs::read(workspace.path().join("artifact-before-save.json")).unwrap();
        let stored: serde_json::Value = serde_json::from_slice(&stored).unwrap();
        let file = std::fs::read_to_string(
            workspace
                .path()
                .join(&config.persistence.pages_directory)
                .join("Page.md"),
        )
        .unwrap();
        let page = &stored["pages"][0];
        assert_eq!(
            page["markdown"].as_str().unwrap(),
            file.replace("\r\n", "\n")
        );
        assert_eq!(page["saving"]["size_bytes"], file.len() as u64);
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
            save_page,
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
