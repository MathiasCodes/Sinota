use std::time::{Duration, Instant};

use crate::app::runtime::returned_ids::return_released_block_ids;
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::types::CommandResult;
use crate::core::commands::{Command, CommandExecutor, Invalidation};
use crate::core::logging::{
    log_command_end as write_command_end, log_command_start, log_slow_command as write_slow_command,
};
pub(crate) struct ExecutedCommand {
    pub(crate) command_name: String,
    pub(crate) result: CommandResult,
    duration: Duration,
}

pub(crate) fn execute_command(
    command: &Command,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) -> ExecutedCommand {
    let command_name = format!("{command:?}");
    log_command_start(&command_name);

    executor.save_current_view_state(runtime_state.viewport.scroll_offset());
    executor.set_selection_jump_viewport_rows(runtime_state.last_viewport_area.height as usize);

    let start = Instant::now();
    let result = executor.execute(command.clone());
    // A command which removes a page can release the ID of a copy.
    return_released_block_ids(executor, runtime_state);
    let duration = start.elapsed();

    ExecutedCommand {
        command_name,
        result,
        duration,
    }
}

pub(crate) fn log_command_end(execution: &ExecutedCommand) {
    let result = &execution.result;
    write_command_end(
        &execution.command_name,
        result.success,
        result.invalidations.invalidations.len(),
    );
}

pub(crate) fn log_slow_command(execution: &ExecutedCommand) {
    if execution.duration.as_millis() > 50 {
        write_slow_command(&execution.command_name, execution.duration.as_millis());
    }
}

pub(crate) fn integrate_follow_up_command(
    command: &Command,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) {
    let execution = execute_command(command, executor, runtime_state);
    log_command_end(&execution);
    integrate_command_result(command, &execution, executor, runtime_state);
    let mut should_render = false;
    complete_command(&execution, executor, runtime_state, &mut should_render);
    log_slow_command(&execution);
}

pub(crate) fn integrate_command_result(
    command: &Command,
    execution: &ExecutedCommand,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) {
    let result = &execution.result;

    if result.success && matches!(command, Command::DismissAlerts) {
        crate::app::runtime::save_alert::alerts_dismissed(executor, runtime_state);
    }

    if !result.success
        && result.failure_reason
            == Some(crate::core::commands::types::CommandFailureReason::InvalidTaskTrackingData)
    {
        runtime_state.flash_message =
            Some(rust_i18n::t!("time_tracking.invalid_entries").to_string());
        runtime_state.flash_pending_clear = true;
    }

    if result.success {
        runtime_state
            .wrap_cache
            .apply_invalidations(&result.invalidations);
        runtime_state
            .highlight_cache
            .apply_invalidations(&result.invalidations);
        runtime_state
            .stream_cache
            .apply_invalidations(&result.invalidations, &executor.document);
    }

    if should_reconcile_shared_document(command, result) {
        runtime_state.invalidate_pane_viewports_after_document_mutation();
        runtime_state.refresh_pane_searches_after_document_mutation(executor);
    }

    if result.success
        && result
            .invalidations
            .invalidations
            .iter()
            .any(|invalidation| matches!(invalidation, Invalidation::Viewport))
    {
        runtime_state.viewport.invalidate_cache();
    }

    if result.success
        && !matches!(command, Command::FocusOtherPane)
        && let Some(scroll_top) = result.restored_scroll_top
    {
        runtime_state.viewport.set_scroll_offset(scroll_top);
    }

    if result.success {
        runtime_state.page_search.sync_view(executor);
    }
}

fn should_reconcile_shared_document(command: &Command, result: &CommandResult) -> bool {
    result.success
        && result
            .shared_document_mutation
            .unwrap_or_else(|| command.mutates_shared_document())
}

pub(crate) fn complete_command(
    execution: &ExecutedCommand,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    should_render: &mut bool,
) {
    let result = &execution.result;
    std::mem::swap(&mut executor.wrap_cache, &mut runtime_state.wrap_cache);

    let has_changes = result
        .invalidations
        .invalidations
        .iter()
        .any(|invalidation| {
            matches!(
                invalidation,
                Invalidation::Block(_) | Invalidation::Viewport
            )
        });
    if result.success
        || result.failure_reason
            == Some(crate::core::commands::types::CommandFailureReason::InvalidTaskTrackingData)
    {
        *should_render = true;
    }
    if has_changes && result.success {
        runtime_state.last_change_time = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::commands::types::InvalidationSet;

    use std::collections::BTreeMap;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn audited_sources(root: &Path, source_root: &Path, files: &mut BTreeMap<String, String>) {
        for entry in fs::read_dir(root).expect("runtime source directory") {
            let entry = entry.expect("runtime source entry");
            let path = entry.path();
            if path.is_dir() {
                audited_sources(&path, source_root, files);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                let relative = path
                    .strip_prefix(source_root)
                    .expect("runtime path")
                    .to_string_lossy()
                    .replace('\\', "/");
                files.insert(relative, fs::read_to_string(path).expect("Rust source"));
            }
        }
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    struct SourceToken {
        text: String,
    }

    fn rust_tokens(source: &str) -> Vec<SourceToken> {
        let bytes = source.as_bytes();
        let mut tokens = Vec::new();
        let mut index = 0;
        while index < bytes.len() {
            if bytes[index].is_ascii_whitespace() {
                index += 1;
                continue;
            }
            if bytes[index..].starts_with(b"//") {
                while index < bytes.len() && bytes[index] != b'\n' {
                    index += 1;
                }
                continue;
            }
            if bytes[index..].starts_with(b"/*") {
                index += 2;
                let mut depth = 1usize;
                while index < bytes.len() && depth > 0 {
                    if bytes[index..].starts_with(b"/*") {
                        depth += 1;
                        index += 2;
                    } else if bytes[index..].starts_with(b"*/") {
                        depth -= 1;
                        index += 2;
                    } else {
                        index += 1;
                    }
                }
                continue;
            }

            let raw_prefix = if bytes[index..].starts_with(b"br") {
                index + 1
            } else if bytes[index] == b'r' {
                index
            } else {
                usize::MAX
            };
            if raw_prefix != usize::MAX {
                let mut quote = raw_prefix + 1;
                while quote < bytes.len() && bytes[quote] == b'#' {
                    quote += 1;
                }
                if quote < bytes.len() && bytes[quote] == b'"' {
                    let hashes = quote - raw_prefix - 1;
                    let terminator = format!("\"{}", "#".repeat(hashes));
                    let content_start = quote + 1;
                    let end = source[content_start..]
                        .find(&terminator)
                        .map(|relative| content_start + relative + terminator.len())
                        .unwrap_or(bytes.len());
                    tokens.push(SourceToken {
                        text: "<literal>".into(),
                    });
                    index = end;
                    continue;
                }
            }

            let quote_index = if (bytes[index] == b'b' || bytes[index] == b'c')
                && bytes.get(index + 1) == Some(&b'"')
            {
                Some(index + 1)
            } else if bytes[index] == b'"' {
                Some(index)
            } else {
                None
            };
            if let Some(quote_index) = quote_index {
                index = quote_index + 1;
                let mut escaped = false;
                while index < bytes.len() {
                    let byte = bytes[index];
                    index += 1;
                    if escaped {
                        escaped = false;
                    } else if byte == b'\\' {
                        escaped = true;
                    } else if byte == b'"' {
                        break;
                    }
                }
                tokens.push(SourceToken {
                    text: "<literal>".into(),
                });
                continue;
            }

            if bytes[index] == b'\'' {
                let content_start = index + 1;
                let content_end = if bytes.get(content_start) == Some(&b'\\') {
                    let escaped = content_start + 1;
                    if bytes.get(escaped) == Some(&b'u') && bytes.get(escaped + 1) == Some(&b'{') {
                        bytes[escaped + 2..]
                            .iter()
                            .position(|byte| *byte == b'}')
                            .map(|relative| escaped + 2 + relative + 1)
                    } else {
                        source.get(escaped..).and_then(|tail| {
                            tail.chars()
                                .next()
                                .map(|character| escaped + character.len_utf8())
                        })
                    }
                } else {
                    source
                        .get(content_start..)
                        .and_then(|tail| tail.chars().next())
                        .map(|character| content_start + character.len_utf8())
                };
                if content_end.is_some_and(|end| bytes.get(end) == Some(&b'\'')) {
                    tokens.push(SourceToken {
                        text: "<literal>".into(),
                    });
                    index = content_end.unwrap() + 1;
                } else {
                    tokens.push(SourceToken { text: "'".into() });
                    index += 1;
                }
                continue;
            }

            if bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_' {
                let start = index;
                index += 1;
                while index < bytes.len()
                    && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_')
                {
                    index += 1;
                }
                tokens.push(SourceToken {
                    text: source[start..index].into(),
                });
                continue;
            }

            let text = if bytes[index..].starts_with(b"::") {
                index += 2;
                "::".to_string()
            } else {
                let character = source[index..].chars().next().expect("UTF-8 source");
                index += character.len_utf8();
                character.to_string()
            };
            tokens.push(SourceToken { text });
        }
        tokens
    }

    fn matching_brace_end(tokens: &[SourceToken], open: usize) -> usize {
        let mut depth = 1usize;
        let mut index = open + 1;
        while index < tokens.len() && depth > 0 {
            match tokens[index].text.as_str() {
                "{" => depth += 1,
                "}" => depth -= 1,
                _ => {}
            }
            index += 1;
        }
        index
    }

    fn cfg_test_attribute_end(tokens: &[SourceToken], start: usize) -> Option<(usize, bool)> {
        if tokens.get(start)?.text != "#" {
            return None;
        }
        let inner = tokens.get(start + 1)?.text == "!";
        let open = start + if inner { 2 } else { 1 };
        if tokens.get(open)?.text != "[" {
            return None;
        }
        let mut depth = 1usize;
        let mut end = open + 1;
        while end < tokens.len() && depth > 0 {
            match tokens[end].text.as_str() {
                "[" => depth += 1,
                "]" => depth -= 1,
                _ => {}
            }
            end += 1;
        }
        if depth != 0
            || tokens[open + 1..end - 1]
                .iter()
                .map(|token| token.text.as_str())
                .collect::<Vec<_>>()
                != ["cfg", "(", "test", ")"]
        {
            return None;
        }
        Some((end, inner))
    }

    fn cfg_test_item_end(tokens: &[SourceToken], mut item: usize) -> usize {
        while item < tokens.len() && tokens[item].text == "#" {
            let Some((end, inner)) = cfg_test_attribute_end(tokens, item) else {
                break;
            };
            if inner {
                return tokens.len();
            }
            item = end;
        }
        let (mut parens, mut brackets) = (0usize, 0usize);
        let mut index = item;
        while index < tokens.len() {
            match tokens[index].text.as_str() {
                "(" => parens += 1,
                ")" => parens = parens.saturating_sub(1),
                "[" => brackets += 1,
                "]" => brackets = brackets.saturating_sub(1),
                "{" if parens == 0 && brackets == 0 => {
                    index = matching_brace_end(tokens, index);
                    if tokens.get(index).is_some_and(|token| token.text == ";") {
                        index += 1;
                    }
                    return index;
                }
                ";" if parens == 0 && brackets == 0 => return index + 1,
                _ => {}
            }
            index += 1;
        }
        tokens.len()
    }

    fn production_tokens(source: &str) -> Vec<SourceToken> {
        let tokens = rust_tokens(source);
        let mut production = Vec::new();
        let mut index = 0;
        let mut scopes = Vec::new();
        while index < tokens.len() {
            if let Some((attribute_end, inner)) = cfg_test_attribute_end(&tokens, index) {
                if inner {
                    if let Some(open) = scopes.pop() {
                        let end = matching_brace_end(&tokens, open);
                        if end > open + 1 && tokens[end - 1].text == "}" {
                            production.push(tokens[end - 1].clone());
                            index = end;
                            continue;
                        }
                    }
                    break;
                }
                index = cfg_test_item_end(&tokens, attribute_end);
            } else {
                match tokens[index].text.as_str() {
                    "{" => scopes.push(index),
                    "}" => {
                        scopes.pop();
                    }
                    _ => {}
                }
                production.push(tokens[index].clone());
                index += 1;
            }
        }
        production
    }

    fn production_execute_sites(files: &BTreeMap<String, String>) -> Vec<(String, String)> {
        let mut sites = Vec::new();
        for (path, source) in files {
            if path.ends_with("_tests.rs") || path.contains("/tests/") {
                continue;
            }
            let tokens = production_tokens(source);
            let mut function_stack: Vec<(usize, String)> = Vec::new();
            let mut pending_function = None;
            let mut brace_depth = 0usize;
            for (index, token) in tokens.iter().enumerate() {
                if token.text == "fn" {
                    pending_function = tokens.get(index + 1).map(|name| name.text.clone());
                }
                let method_call = token.text == "execute"
                    && index >= 1
                    && tokens[index - 1].text == "."
                    && tokens.get(index + 1).is_some_and(|next| next.text == "(");
                let ufcs_call = token.text == "CommandExecutor"
                    && tokens.get(index + 1).is_some_and(|next| next.text == "::")
                    && tokens
                        .get(index + 2)
                        .is_some_and(|next| next.text == "execute")
                    && tokens.get(index + 3).is_some_and(|next| next.text == "(");
                if method_call || ufcs_call {
                    sites.push((
                        path.clone(),
                        function_stack
                            .last()
                            .map(|(_, name)| name.clone())
                            .unwrap_or_default(),
                    ));
                }
                match token.text.as_str() {
                    "{" => {
                        brace_depth += 1;
                        if let Some(name) = pending_function.take() {
                            function_stack.push((brace_depth, name));
                        }
                    }
                    "}" => {
                        if function_stack
                            .last()
                            .is_some_and(|(depth, _)| *depth == brace_depth)
                        {
                            function_stack.pop();
                        }
                        brace_depth = brace_depth.saturating_sub(1);
                    }
                    ";" => pending_function = None,
                    _ => {}
                }
            }
        }
        sites
    }

    fn unallowlisted_execute_sites(files: &BTreeMap<String, String>) -> Vec<(String, String)> {
        // These are the only production contexts where UI runtime integration
        // is not the owner: the boundary itself, external watcher handling,
        // and startup initialization before the runtime is integrated.
        const ALLOWLIST: &[(&str, &str, usize)] = &[
            ("app/runtime/command_execution.rs", "execute_command", 1),
            (
                "app/runtime/background_tick.rs",
                "handle_deleted_page_event",
                1,
            ),
            ("app/bootstrap.rs", "initialize_startup_mode", 4),
        ];
        let mut remaining = ALLOWLIST.to_vec();
        let mut unallowlisted = Vec::new();
        for site in production_execute_sites(files) {
            if let Some(exception) = remaining
                .iter_mut()
                .find(|exception| exception.0 == site.0 && exception.1 == site.1 && exception.2 > 0)
            {
                exception.2 -= 1;
            } else {
                unallowlisted.push(site);
            }
        }
        unallowlisted
    }

    #[test]
    fn productive_direct_execute_calls_have_only_justified_exceptions() {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let src = manifest.join("src");
        let runtime = src.join("app/runtime");
        let mut files = BTreeMap::new();
        audited_sources(&runtime, &src, &mut files);
        files.insert(
            "app/bootstrap.rs".into(),
            fs::read_to_string(src.join("app/bootstrap.rs")).expect("bootstrap source"),
        );

        assert!(
            unallowlisted_execute_sites(&files).is_empty(),
            "unrouted productive direct execute calls: {:?}",
            unallowlisted_execute_sites(&files)
        );
        let production_calls = production_execute_sites(&files);
        assert_eq!(production_calls.len(), 6);
        assert!(production_calls.contains(&(
            "app/runtime/command_execution.rs".into(),
            "execute_command".into()
        )));
        assert!(production_calls.contains(&(
            "app/runtime/background_tick.rs".into(),
            "handle_deleted_page_event".into()
        )));
        assert_eq!(
            production_calls
                .iter()
                .filter(|(path, function)| {
                    path == "app/bootstrap.rs" && function == "initialize_startup_mode"
                })
                .count(),
            4
        );

        let mut mutated = files.clone();
        let commands = mutated
            .get_mut("app/runtime/input_dispatch/commands.rs")
            .unwrap();
        let test_module = commands
            .find("#[cfg(test)]")
            .expect("commands test module marker");
        commands.insert_str(
            test_module,
            "fn unreviewed_ui_entry(executor: &mut CommandExecutor, command: Command) {\n    executor.execute(command);\n}\n\n",
        );
        assert_eq!(
            unallowlisted_execute_sites(&mutated),
            vec![(
                "app/runtime/input_dispatch/commands.rs".to_string(),
                "unreviewed_ui_entry".to_string()
            )],
            "variable-driven direct execution must be caught"
        );

        let mut multiline_mutation = files.clone();
        let commands = multiline_mutation
            .get_mut("app/runtime/input_dispatch/commands.rs")
            .unwrap();
        commands.insert_str(
            commands.find("#[cfg(test)]").unwrap(),
            "fn unreviewed_multiline(executor: &mut CommandExecutor, command: Command) {\n    executor.execute\n        (\n            command,\n        );\n}\n\n",
        );
        assert_eq!(unallowlisted_execute_sites(&multiline_mutation).len(), 1);

        let mut ufcs_mutation = files.clone();
        let commands = ufcs_mutation
            .get_mut("app/runtime/input_dispatch/commands.rs")
            .unwrap();
        commands.insert_str(
            commands.find("#[cfg(test)]").unwrap(),
            "fn unreviewed_ufcs(executor: &mut CommandExecutor, command: Command) {\n    CommandExecutor::execute(executor, command);\n}\n\n",
        );
        assert_eq!(
            unallowlisted_execute_sites(&ufcs_mutation),
            vec![(
                "app/runtime/input_dispatch/commands.rs".to_string(),
                "unreviewed_ufcs".to_string()
            )],
            "UFCS direct execution must be caught"
        );

        let mut after_test_module = files.clone();
        after_test_module.insert(
            "app/runtime/source_guard_fixture.rs".into(),
            "#[cfg(test)]\nmod tests {\n    fn test_setup(executor: &mut CommandExecutor, command: Command) {\n        executor.execute(command.clone());\n        CommandExecutor::execute(executor, command);\n    }\n}\n\n#[cfg(test)]\nfn test_only_item(executor: &mut CommandExecutor, command: Command) {\n    executor.execute(command);\n}\n\nmod inner_test_scope {\n    #![cfg(test)]\n    fn setup(executor: &mut CommandExecutor, command: Command) {\n        executor.execute(command);\n    }\n}\n\nfn production_after_test_items(executor: &mut CommandExecutor, command: Command) {\n    CommandExecutor\n        ::\n        execute(executor, command);\n}\n\nfn production_after_inner_test_scope(executor: &mut CommandExecutor, command: Command) {\n    executor.execute(command);\n}\n"
                .into(),
        );
        assert_eq!(
            unallowlisted_execute_sites(&after_test_module),
            vec![
                (
                    "app/runtime/source_guard_fixture.rs".to_string(),
                    "production_after_test_items".to_string()
                ),
                (
                    "app/runtime/source_guard_fixture.rs".to_string(),
                    "production_after_inner_test_scope".to_string()
                )
            ],
            "test-only modules/items are skipped without discarding later production"
        );

        let mut exception_mutation = files;
        let bootstrap = exception_mutation.get_mut("app/bootstrap.rs").unwrap();
        bootstrap.insert_str(
            bootstrap
                .find("let open_today_result = executor.execute(Command::OpenTodayJournal);")
                .unwrap(),
            "let _ = executor.execute(Command::ClearSelection);\n    ",
        );
        assert_eq!(
            unallowlisted_execute_sites(&exception_mutation),
            vec![(
                "app/bootstrap.rs".to_string(),
                "initialize_startup_mode".to_string()
            )],
            "a fifth call in an allowlisted context must not inherit its exception"
        );
    }

    #[test]
    fn mutation_result_overrides_static_command_classification() {
        let command = Command::OpenActionableTarget;
        let explicitly_unchanged =
            CommandResult::success(InvalidationSet::new()).with_shared_document_mutation(false);
        assert!(!should_reconcile_shared_document(
            &command,
            &explicitly_unchanged
        ));

        let conservative_noop = CommandResult::success(InvalidationSet::new());
        assert!(should_reconcile_shared_document(
            &Command::CollapseBlock,
            &conservative_noop
        ));

        let failed = CommandResult::failure();
        assert!(!should_reconcile_shared_document(&command, &failed));
    }
}
