//! Alerts of a save reach the screen while the user is idle
//! (`spec/96-file-reload.md` §4.4).

use std::fs;
use std::time::{Duration, Instant};

use ratatui::Terminal;
use ratatui::backend::TestBackend;

use super::*;
use crate::app::runtime::command_execution::integrate_follow_up_command;
use crate::app::runtime::persistence_tick::process_persistence_tick;
use crate::app::runtime::render_cycle::{RenderCycleContext, process_render_cycle};
use crate::app::runtime::save_alert::{end_conflict, show_conflict_error, show_notice};
use crate::core::commands::{Command, StatusAlertLevel};
use crate::core::document::{Block, BlockId, PageKey, PageOrigin};
use crate::core::persistence::load_document;
use crate::ui::inline_images::{InlineImageBgLoader, InlineImageProtocolCache};

const WIDTH: u16 = 300;
const HEIGHT: u16 = 30;

/// The main loop without input: persistence tick, gate and, if asked for, a
/// frame.
struct Idle {
    workspace: tempfile::TempDir,
    config: AppConfig,
    executor: CommandExecutor,
    runtime_state: AppRuntimeState,
    link_index: Rc<RefCell<LinkIndex>>,
    terminal: Terminal<TestBackend>,
}

impl Idle {
    fn new(names: &[&str]) -> Self {
        let workspace = tempfile::tempdir().unwrap();
        fs::create_dir_all(workspace.path().join("pages")).unwrap();
        for name in names {
            let path = workspace.path().join("pages").join(format!("{name}.md"));
            fs::write(path, format!("- {name}\n")).unwrap();
        }
        let mut config = AppConfig::default();
        config.reload.enabled = false;
        config.git.enabled = false;
        config.editor.auto_save_idle_seconds = 0;
        let document = load_document(workspace.path(), &config).unwrap();
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
        executor.document = document;
        executor
            .set_persistence_context(workspace.path().to_path_buf(), config.persistence.clone());
        let mut runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), workspace.path(), &executor);
        runtime_state.workspace_ready = true;
        let mut idle = Idle {
            workspace,
            config,
            executor,
            runtime_state,
            link_index,
            terminal: Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap(),
        };
        idle.draw();
        idle
    }

    fn edit(&mut self, name: &str) {
        let key = PageKey::from_name(name);
        let block = self.executor.document.get_page(&key).unwrap().root_blocks[0];
        let block = self.executor.document.get_block_mut(&block).unwrap();
        block.insert_text(0, "edited ");
        self.executor.document.mark_page_dirty(&key);
        self.runtime_state.last_change_time = Some(Instant::now());
    }

    fn set_origin(&mut self, name: &str, origin: PageOrigin) {
        let key = PageKey::from_name(name);
        self.executor.document.get_page_mut(&key).unwrap().origin = origin;
    }

    /// Make preparing the page fail.
    fn remove_mount_of(&mut self, name: &str) {
        self.set_origin(
            name,
            PageOrigin::Mounted {
                mount_alias: "gone".to_string(),
                relative_path: format!("{name}.md").into(),
            },
        );
    }

    fn draw(&mut self) -> String {
        process_render_cycle(
            &mut self.terminal,
            RenderCycleContext {
                config: &self.config,
                workspace_dir: self.workspace.path(),
                current_wrap_width: WIDTH as usize,
                inline_image_machine: &InlineImageRenderMachine::Disabled,
                inline_image_protocol_cache: &mut InlineImageProtocolCache::new(),
                inline_image_bg_loader: &mut InlineImageBgLoader::new(),
                last_inline_image_commands: &mut Vec::new(),
                link_index: &self.link_index,
                executor: &mut self.executor,
                runtime_state: &mut self.runtime_state,
                keymap: &crate::ui::tui::Keymap::arrow_first(),
                quick_open: &mut Default::default(),
                command_list: &mut crate::ui::command_list::CommandListState::new(),
                table_editor: None,
                workspace_switcher: &crate::ui::workspace_switcher::WorkspaceSwitcherState::new(),
                rename_page_dialog: &crate::ui::page_lifecycle_dialog::RenamePageDialogState::new(),
                delete_page_dialog: &crate::ui::page_lifecycle_dialog::DeletePageDialogState::new(),
                move_page_dialog:
                    &crate::ui::page_lifecycle_dialog::MovePageToWorkspaceDialogState::new(),
                autocomplete_ui: &Default::default(),
                git_worker: None,
            },
        )
        .unwrap();
        self.terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    /// One pass of the main loop. Returns the frame, if one was drawn.
    fn pass(&mut self) -> Option<String> {
        self.pass_until_frame().then(|| self.draw())
    }

    /// One pass of the main loop up to its frame. Returns whether it is due.
    fn pass_until_frame(&mut self) -> bool {
        process_persistence_tick(
            &self.config,
            self.workspace.path(),
            &mut self.executor,
            &mut self.runtime_state,
            None,
        );
        let gate = poll_event_gate_with_event_source(
            &mut self.config,
            self.workspace.path(),
            &mut self.executor,
            &mut self.runtime_state,
            &self.link_index,
            None,
            &mut None,
            Duration::from_millis(100),
            true,
            &InlineImageRenderMachine::Disabled,
            |_| Ok(false),
            || unreachable!(),
        )
        .unwrap();
        let render = !gate.should_continue_without_render
            && crate::app::runtime::runner::should_render_after_gate(
                true,
                false,
                gate.file_events_processed,
                gate.git_status_updated,
                false,
                false,
                gate.duration_repaint_requested || gate.alert_repaint_requested,
            );
        std::thread::sleep(Duration::from_millis(5));
        render
    }

    /// Run passes until every text has been on screen. Returns the frames.
    fn frames_showing(&mut self, texts: &[&str]) -> Vec<String> {
        let start = Instant::now();
        let mut frames: Vec<String> = Vec::new();
        while !texts
            .iter()
            .all(|text| frames.iter().any(|frame| frame.contains(text)))
        {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "not all of {texts:?} shown: {:?}",
                self.executor.status_alert()
            );
            frames.extend(self.pass());
        }
        frames
    }

    /// Let the failed pages be tried again and wait for it. Returns the frames.
    fn retry(&mut self) -> Vec<String> {
        for failure in self.runtime_state.save_failures.values_mut() {
            failure.retry_at = Instant::now();
        }
        let before = self.runtime_state.save_failures.clone();
        let start = Instant::now();
        let mut frames = Vec::new();
        while self.runtime_state.save_failures == before {
            assert!(start.elapsed() < Duration::from_secs(10));
            frames.extend(self.pass());
        }
        for _ in 0..3 {
            frames.extend(self.pass());
        }
        frames
    }
}

#[test]
fn failed_autosave_is_drawn_without_input_and_retried_silently() {
    let mut idle = Idle::new(&["Bad"]);
    idle.edit("Bad");
    idle.remove_mount_of("Bad");

    let frames = idle.frames_showing(&["Could not save \"Bad\""]);

    assert_eq!(frames.len(), 1);
    assert!(idle.retry().is_empty());
}

#[test]
fn frontmatter_repair_of_an_autosave_is_drawn_without_input() {
    let mut idle = Idle::new(&["Page"]);
    let key = PageKey::from_name("Page");
    let property = Block::new_property("title:: x");
    let child = Block::with_text("child");
    let (property_id, child_id): (BlockId, BlockId) = (property.id, child.id);
    idle.executor.document.insert_block(property);
    idle.executor.document.insert_block(child);
    let page = idle.executor.document.get_page_mut(&key).unwrap();
    page.root_blocks.insert(0, property_id);
    idle.executor
        .document
        .set_parent(&child_id, Some(property_id));
    idle.edit("Page");

    let warning = rust_i18n::t!("persistence.alert.frontmatter_children_repaired").to_string();
    idle.frames_showing(&[&warning]);
}

#[test]
fn failure_and_conflict_of_one_autosave_are_both_seen() {
    let mut idle = Idle::new(&["Bad", "Changed"]);
    idle.edit("Bad");
    idle.edit("Changed");
    idle.remove_mount_of("Bad");
    fs::write(
        idle.workspace.path().join("pages/Changed.md"),
        "- external\n",
    )
    .unwrap();

    idle.frames_showing(&["Could not save \"Bad\"", "(conflict "]);

    // Seen once, so neither comes back.
    let shown = idle.executor.status_alert().cloned();
    for _ in 0..3 {
        assert!(idle.retry().is_empty());
    }
    assert_eq!(idle.executor.status_alert().cloned(), shown);
}

#[test]
fn alerts_shown_together_are_not_cut_off_in_a_narrow_terminal() {
    let changed = "A changed page with a rather long name";
    let mut idle = Idle::new(&["Bad", changed]);
    idle.terminal = Terminal::new(TestBackend::new(60, HEIGHT)).unwrap();
    idle.edit("Bad");
    idle.edit(changed);
    idle.remove_mount_of("Bad");
    let path = idle.workspace.path().join(format!("pages/{changed}.md"));
    fs::write(path, "- external\n").unwrap();

    // The end of the failure and, below it, of the conflict notice.
    idle.frames_showing(&["found).", ")\""]);
}

fn twenty_lines() -> String {
    (1..=20)
        .map(|n| format!("line{n:02}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn an_alert_of_many_lines_takes_four() {
    let mut idle = Idle::new(&["Page"]);
    idle.executor.set_status_error(twenty_lines());

    let frame = idle.draw();

    assert!(frame.contains("line04"));
    assert!(!frame.contains("line05"));
}

#[test]
fn alerts_sharing_the_box_take_four_lines_each() {
    let mut idle = Idle::new(&["Page"]);
    for message in [twenty_lines(), "second alert".to_string()] {
        show_notice(
            &mut idle.executor,
            &mut idle.runtime_state,
            StatusAlertLevel::Warning,
            message,
        );
    }

    let frame = idle.draw();

    assert!(frame.contains("line04") && frame.contains("second alert"));
    assert!(!frame.contains("line05"));
}

/// "Bad" fails in the autosave in which "Changed" conflicts, in a narrow
/// terminal of this height. Returns the loop after both alerts were drawn.
fn failure_and_conflict_in_height(height: u16) -> (Idle, Vec<String>) {
    let mut idle = Idle::new(&["Bad", "Changed"]);
    idle.terminal = Terminal::new(TestBackend::new(60, height)).unwrap();
    idle.edit("Bad");
    idle.edit("Changed");
    idle.remove_mount_of("Bad");
    fs::write(
        idle.workspace.path().join("pages/Changed.md"),
        "- external\n",
    )
    .unwrap();
    let frames = idle.frames_showing(&["Could not save \"Bad\""]);
    (idle, frames)
}

fn announced(idle: &Idle) -> bool {
    idle.runtime_state.save_failures[&PageKey::from_name("Bad")].announced
}

#[test]
fn failure_comes_first_when_the_viewport_cuts_the_box() {
    // Room for two lines: those of the failure.
    let (idle, frames) = failure_and_conflict_in_height(7);

    assert!(frames.iter().any(|frame| frame.contains("found).")));
    assert!(announced(&idle));
}

#[test]
fn failure_cut_off_by_the_viewport_is_not_announced() {
    // Room for one of its two lines.
    let (idle, frames) = failure_and_conflict_in_height(6);

    assert!(!frames.iter().any(|frame| frame.contains("found).")));
    assert!(!announced(&idle));
}

#[test]
fn failure_alert_replaced_before_it_was_drawn_is_shown_with_the_other() {
    let mut idle = Idle::new(&["Bad"]);
    idle.edit("Bad");
    idle.remove_mount_of("Bad");
    let start = Instant::now();
    while idle.runtime_state.save_failures.is_empty() {
        assert!(start.elapsed() < Duration::from_secs(10));
        process_persistence_tick(
            &idle.config,
            idle.workspace.path(),
            &mut idle.executor,
            &mut idle.runtime_state,
            None,
        );
    }
    idle.executor
        .set_status_warning("something else".to_string());
    let frame = idle.draw();

    assert!(frame.contains("something else") && frame.contains("Could not save \"Bad\""));
    assert!(announced(&idle));
    assert!(idle.retry().is_empty());
}

fn notice(idle: &mut Idle, message: &str) {
    show_notice(
        &mut idle.executor,
        &mut idle.runtime_state,
        StatusAlertLevel::Warning,
        message.to_string(),
    );
}

fn level(idle: &Idle) -> StatusAlertLevel {
    idle.executor.status_alert().unwrap().level
}

fn dismiss(idle: &mut Idle) {
    integrate_follow_up_command(
        &Command::DismissAlerts,
        &mut idle.executor,
        &mut idle.runtime_state,
    );
}

#[test]
fn conflict_notice_replaced_by_another_error_is_shown_with_it() {
    let mut idle = Idle::new(&["Changed"]);
    idle.edit("Changed");
    fs::write(
        idle.workspace.path().join("pages/Changed.md"),
        "- external\n",
    )
    .unwrap();
    let start = Instant::now();
    while idle.executor.status_alert().is_none() {
        assert!(start.elapsed() < Duration::from_secs(10));
        idle.pass_until_frame();
    }
    idle.executor.set_status_error("git failed".to_string());

    let frame = idle.pass().expect("a frame without input");

    assert!(frame.contains("git failed") && frame.contains("(conflict "));
    // Seen, so a later alert stands alone.
    idle.executor.set_status_warning("later".to_string());
    let frame = idle.draw();
    assert!(frame.contains("later") && !frame.contains("(conflict "));
}

#[test]
fn replacing_alert_takes_the_level_of_an_error() {
    for error_replaces in [true, false] {
        let mut idle = Idle::new(&["Page"]);
        if error_replaces {
            notice(&mut idle, "waiting");
            idle.executor.set_status_error("other".to_string());
        } else {
            show_notice(
                &mut idle.executor,
                &mut idle.runtime_state,
                StatusAlertLevel::Error,
                "waiting".to_string(),
            );
            idle.executor.set_status_warning("other".to_string());
        }

        let frame = idle.draw();

        assert!(frame.contains("waiting") && frame.contains("other"));
        assert_eq!(level(&idle), StatusAlertLevel::Error);
    }
}

#[test]
fn alert_without_a_waiting_notice_is_unchanged() {
    let mut idle = Idle::new(&["Page"]);
    notice(&mut idle, "seen");
    idle.draw();
    idle.executor.set_status_warning("other".to_string());

    let frame = idle.draw();

    assert!(!frame.contains("seen"));
    assert_eq!(idle.executor.status_alert().unwrap().message, "other");
}

#[test]
fn notice_without_room_is_shown_after_the_first_was_dismissed() {
    let mut idle = Idle::new(&["Page"]);
    // Room for one line.
    idle.terminal = Terminal::new(TestBackend::new(60, 6)).unwrap();
    notice(&mut idle, "first notice");
    notice(&mut idle, "second notice");

    let frame = idle.draw();
    assert!(frame.contains("first notice") && !frame.contains("second notice"));

    dismiss(&mut idle);
    let frame = idle.draw();
    assert!(frame.contains("second notice") && !frame.contains("first notice"));

    dismiss(&mut idle);
    idle.draw();
    assert!(idle.executor.status_alert().is_none());
}

#[test]
fn notice_without_room_counts_as_shown_once_there_is_room() {
    let mut idle = Idle::new(&["Page"]);
    idle.terminal = Terminal::new(TestBackend::new(60, 6)).unwrap();
    notice(&mut idle, "first notice");
    notice(&mut idle, "second notice");
    idle.draw();

    idle.terminal = Terminal::new(TestBackend::new(60, HEIGHT)).unwrap();
    let frame = idle.draw();
    assert!(frame.contains("first notice") && frame.contains("second notice"));

    notice(&mut idle, "third notice");
    let frame = idle.draw();
    assert!(frame.contains("third notice") && !frame.contains("second notice"));
}

#[test]
fn end_of_a_conflict_keeps_the_alert_and_flash_of_another_part() {
    for replaced in [true, false] {
        let mut idle = Idle::new(&["Page"]);
        let key = PageKey::from_name("Page");
        show_conflict_error(
            &mut idle.executor,
            &mut idle.runtime_state,
            &key,
            "cause".to_string(),
            "conflict".to_string(),
        );
        if replaced {
            idle.executor.set_status_warning("theme".to_string());
        }
        idle.runtime_state.flash_message = Some("[Theme Reloaded]".to_string());

        end_conflict(&mut idle.executor, &mut idle.runtime_state, &key);

        assert_eq!(
            idle.runtime_state.flash_message.as_deref(),
            Some("[Theme Reloaded]")
        );
        let alert = idle.executor.status_alert().map(|a| a.message.as_str());
        assert_eq!(alert, replaced.then_some("theme"));
    }
}
