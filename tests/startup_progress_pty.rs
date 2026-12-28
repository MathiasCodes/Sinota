#![cfg(target_os = "linux")]

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use tempfile::TempDir;

/// Only reached when the awaited event never happens; generous, so that machine
/// load cannot reach it.
const DEADLINE: Duration = Duration::from_secs(30);
const ALT_SCREEN: &[u8] = b"\x1b[?1049h";

#[derive(serde::Serialize)]
struct WorkspaceStateFixture {
    version: u32,
    last_opened: std::path::PathBuf,
    recent: Vec<std::path::PathBuf>,
}

struct PtyRun {
    temp: TempDir,
    _master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
    output: mpsc::Receiver<Vec<u8>>,
}

impl PtyRun {
    fn spawn(first_run: bool, language: &str, git_enabled: bool) -> Self {
        Self::spawn_config(first_run, language, git_enabled, !first_run, &[])
    }

    fn spawn_config(
        first_run: bool,
        language: &str,
        git_enabled: bool,
        create_repo: bool,
        args: &[&str],
    ) -> Self {
        Self::spawn_prepared(first_run, language, git_enabled, create_repo, args, |_| {})
    }

    /// `prepare` changes the test home before the binary starts.
    fn spawn_prepared(
        first_run: bool,
        language: &str,
        git_enabled: bool,
        create_repo: bool,
        args: &[&str],
        prepare: impl FnOnce(&std::path::Path),
    ) -> Self {
        let temp = tempfile::tempdir().expect("isolated test home");
        let home = temp.path().join("home");
        let config_home = temp.path().join("config");
        let workspace = temp.path().join("workspace");
        let second_workspace = temp.path().join("switch-target");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(config_home.join("sinota")).unwrap();
        std::fs::create_dir_all(&workspace).unwrap();
        std::fs::create_dir_all(&second_workspace).unwrap();
        // A known workspace without page files is asked about, not opened.
        for known in [&workspace, &second_workspace] {
            std::fs::write(known.join("Page.md"), "- text\n").unwrap();
        }
        std::fs::write(
            config_home.join("sinota/config.toml"),
            format!(
                "[locale]\nlanguage = \"{language}\"\n[git]\nenabled = {git_enabled}\n[visual.inline_images]\nenabled = false\n"
            ),
        )
        .unwrap();
        if !first_run && create_repo {
            let git = Command::new("git")
                .args(["init", "--quiet"])
                .current_dir(&workspace)
                .env_clear()
                .env("HOME", &home)
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .status()
                .expect("run git init");
            assert!(git.success(), "git init failed");
        }
        if !first_run {
            let state = WorkspaceStateFixture {
                version: 1,
                last_opened: workspace.clone(),
                recent: vec![workspace.clone(), second_workspace.clone()],
            };
            std::fs::write(
                config_home.join("sinota/workspaces.toml"),
                toml::to_string(&state).expect("serialize workspace fixture"),
            )
            .unwrap();
        }
        prepare(temp.path());

        let system = native_pty_system();
        let pair = system
            .openpty(PtySize {
                rows: 24,
                cols: 80,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("open PTY");
        let mut command = CommandBuilder::new(env!("CARGO_BIN_EXE_sinota"));
        command.cwd(temp.path());
        command.env_clear();
        command.env("HOME", &home);
        command.env("XDG_CONFIG_HOME", &config_home);
        command.env("TERM", "xterm-256color");
        command.env("LANG", "C.UTF-8");
        command.env("SINOTA_KEY_DEBUG", "1");
        command.env("SINOTA_KEY_DEBUG_FILE", temp.path().join("key-events.log"));
        for arg in args {
            command.arg(arg);
        }
        let child = pair
            .slave
            .spawn_command(command)
            .expect("launch production binary");
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader().expect("clone PTY reader");
        let writer = pair.master.take_writer().expect("clone PTY writer");
        let (sender, output) = mpsc::channel();
        std::thread::spawn(move || {
            let mut all = Vec::new();
            let mut chunk = [0_u8; 4096];
            loop {
                match reader.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(count) => {
                        all.extend_from_slice(&chunk[..count]);
                        if sender.send(all.clone()).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        Self {
            temp,
            _master: pair.master,
            writer,
            child,
            output,
        }
    }

    fn until(&self, needle: &[u8]) -> Vec<u8> {
        let deadline = Instant::now() + DEADLINE;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(
                !remaining.is_zero(),
                "PTY output timed out waiting for {:?}",
                String::from_utf8_lossy(needle)
            );
            let bytes = match self.output.recv_timeout(remaining) {
                Ok(bytes) => bytes,
                Err(error) => panic!(
                    "PTY output timed out waiting for {:?}: {}",
                    String::from_utf8_lossy(needle),
                    error
                ),
            };
            if bytes.windows(needle.len()).any(|window| window == needle) {
                return bytes;
            }
        }
    }

    fn stop(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        assert!(self.temp.path().exists());
    }

    fn send(&mut self, input: &[u8]) {
        self.writer.write_all(input).expect("write PTY input");
        self.writer.flush().expect("flush PTY input");
    }

    fn wait_exit(&mut self) {
        let deadline = Instant::now() + DEADLINE;
        loop {
            if self.child.try_wait().expect("poll PTY child").is_some() {
                return;
            }
            assert!(Instant::now() < deadline, "PTY child exit timed out");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn observe_frame(&self, mut bytes: Vec<u8>) -> Vec<u8> {
        let deadline = Instant::now() + Duration::from_millis(250);
        while Instant::now() < deadline {
            match self.output.recv_timeout(deadline - Instant::now()) {
                Ok(latest) => bytes = latest,
                Err(mpsc::RecvTimeoutError::Timeout | mpsc::RecvTimeoutError::Disconnected) => {
                    break;
                }
            }
        }
        bytes
    }
}

impl Drop for PtyRun {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

const PROGRESS_LINES: &[&str] = &[
    "Preparing workspace...",
    "Checking Git...",
    "Loading document...",
    "Preparing editor...",
    "Entering terminal interface...",
    "Arbeitsbereich wird vorbereitet...",
    "Git wird geprüft...",
    "Dokument wird geladen...",
    "Editor wird vorbereitet...",
    "Terminal-Oberfläche wird gestartet...",
];

fn ordered(bytes: &[u8], expected: &[&str]) {
    let boundary = bytes
        .windows(ALT_SCREEN.len())
        .position(|part| part == ALT_SCREEN)
        .expect("alternate-screen entry observed");
    let prefix = strip_set_title_osc(&bytes[..boundary]);
    let text = String::from_utf8_lossy(&prefix).replace("\r\n", "\n");
    let mut observed = Vec::new();

    for raw_line in text.split_inclusive('\n') {
        let (line, newline_terminated) = raw_line
            .strip_suffix('\n')
            .map_or((raw_line, false), |line| (line, true));
        if let Some(stage) = PROGRESS_LINES.iter().copied().find(|stage| line == *stage) {
            assert!(
                newline_terminated,
                "startup progress line is missing its newline: {line:?}"
            );
            observed.push(stage);
        } else if let Some(stage) = PROGRESS_LINES.iter().find(|stage| line.contains(**stage)) {
            panic!("startup progress must be an exact line, found {line:?} (contains {stage:?})");
        }
    }

    assert_eq!(
        observed, expected,
        "unexpected startup progress lines or order before terminal takeover; non-progress output is retained and not filtered"
    );
}

fn strip_set_title_osc(bytes: &[u8]) -> Vec<u8> {
    const SET_TITLE: &[u8] = b"\x1b]0;";
    const BEL: u8 = 0x07;
    const ST: &[u8] = b"\x1b\\";

    let mut visible = Vec::with_capacity(bytes.len());
    let mut cursor = 0;
    while cursor < bytes.len() {
        if bytes[cursor..].starts_with(SET_TITLE) {
            let content_start = cursor + SET_TITLE.len();
            let bel_end = bytes[content_start..]
                .iter()
                .position(|byte| *byte == BEL)
                .map(|position| content_start + position + 1);
            let st_end = bytes[content_start..]
                .windows(ST.len())
                .position(|sequence| sequence == ST)
                .map(|position| content_start + position + ST.len());
            let end = match (bel_end, st_end) {
                (Some(bel), Some(st)) => bel.min(st),
                (Some(end), None) | (None, Some(end)) => end,
                (None, None) => panic!("unterminated SetTitle OSC before terminal takeover"),
            };
            cursor = end;
        } else {
            visible.push(bytes[cursor]);
            cursor += 1;
        }
    }
    visible
}

#[test]
fn real_binary_first_run_progress_precedes_tui_and_omits_git_and_document() {
    let run = PtyRun::spawn(true, "en", false);
    let bytes = run.until(ALT_SCREEN);
    ordered(
        &bytes,
        &[
            "Preparing workspace...",
            "Preparing editor...",
            "Entering terminal interface...",
        ],
    );
    let before_tui = &bytes[..bytes
        .windows(ALT_SCREEN.len())
        .position(|part| part == ALT_SCREEN)
        .unwrap()];
    let text = String::from_utf8_lossy(before_tui);
    assert!(!text.contains("Checking Git..."));
    assert!(!text.contains("Loading document..."));
    run.stop();
}

#[test]
fn real_binary_first_run_with_git_enabled_omits_git_and_document() {
    let run = PtyRun::spawn_config(true, "en", true, false, &[]);
    let bytes = run.until(ALT_SCREEN);
    ordered(
        &bytes,
        &[
            "Preparing workspace...",
            "Preparing editor...",
            "Entering terminal interface...",
        ],
    );
    let prefix = String::from_utf8_lossy(
        &bytes[..bytes
            .windows(ALT_SCREEN.len())
            .position(|part| part == ALT_SCREEN)
            .unwrap()],
    );
    assert!(!prefix.contains("Checking Git..."));
    assert!(!prefix.contains("Loading document..."));
    run.stop();
}

#[test]
fn real_binary_resolved_german_workspace_shows_git_and_document_before_tui() {
    let mut run = PtyRun::spawn(false, "de", true);
    let bytes = run.until(ALT_SCREEN);
    ordered(
        &bytes,
        &[
            "Arbeitsbereich wird vorbereitet...",
            "Git wird geprüft...",
            "Dokument wird geladen...",
            "Editor wird vorbereitet...",
            "Terminal-Oberfläche wird gestartet...",
        ],
    );
    let prefix = String::from_utf8_lossy(
        &bytes[..bytes
            .windows(ALT_SCREEN.len())
            .position(|part| part == ALT_SCREEN)
            .unwrap()],
    );
    assert!(prefix.contains("Git wird geprüft..."), "{prefix}");
    let after_frame = run.observe_frame(bytes);
    let boundary = after_frame
        .windows(ALT_SCREEN.len())
        .position(|part| part == ALT_SCREEN)
        .unwrap();
    let key_debug_path = run.temp.path().join("key-events.log");
    let post_takeover = String::from_utf8_lossy(&after_frame[boundary..]);
    for line in [
        "Arbeitsbereich wird vorbereitet...",
        "Git wird geprüft...",
        "Dokument wird geladen...",
        "Editor wird vorbereitet...",
        "Terminal-Oberfläche wird gestartet...",
    ] {
        assert!(
            !post_takeover.contains(line),
            "progress reappeared after takeover: {post_takeover}"
        );
    }
    run.send(&[0x0b]);
    std::thread::sleep(Duration::from_millis(100));
    run.send(b"w");
    run.send(b"\x1b[B");
    run.send(b"\r");
    let deadline = Instant::now() + DEADLINE;
    let key_events = loop {
        let events = std::fs::read_to_string(&key_debug_path).unwrap_or_default();
        if [
            "code: Char('k')",
            "code: Char('w')",
            "code: Down",
            "code: Enter",
        ]
        .iter()
        .all(|event| events.contains(event))
        {
            break events;
        }
        if Instant::now() >= deadline {
            let state: toml::Value = toml::from_str(
                &std::fs::read_to_string(run.temp.path().join("config/sinota/workspaces.toml"))
                    .unwrap(),
            )
            .unwrap();
            panic!(
                "no expected TUI key events; observed: {events:?}; last_opened: {:?}; expected: {}",
                state["last_opened"].as_str(),
                run.temp.path().join("switch-target").display()
            );
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(
        key_events.contains("ctrl: true"),
        "Ctrl+K was not normalized: {key_events}"
    );
    // Keys are logged before they are handled. The new title is set after the
    // switch has been persisted, so it marks the end of the switch.
    let switched = run.until(b"switch-target - Sinota");
    let after_switch = run.observe_frame(switched);
    let state: toml::Value = toml::from_str(
        &std::fs::read_to_string(run.temp.path().join("config/sinota/workspaces.toml")).unwrap(),
    )
    .unwrap();
    let target_workspace = run.temp.path().join("switch-target");
    let expected_target = target_workspace.canonicalize().unwrap();
    assert_eq!(
        state["last_opened"]
            .as_str()
            .map(std::path::PathBuf::from)
            .as_deref(),
        Some(expected_target.as_path()),
        "TUI processed keys but did not persist the target workspace; events: {key_events}"
    );
    assert_no_progress(&after_switch[boundary..]);
    run.stop();
}

#[test]
fn real_binary_asks_before_creating_a_missing_workspace_anew() {
    let mut state = Vec::new();
    let mut run = PtyRun::spawn_prepared(false, "en", false, false, &[], |home| {
        std::fs::remove_dir_all(home.join("workspace")).unwrap();
        state = std::fs::read(home.join("config/sinota/workspaces.toml")).unwrap();
    });
    run.until(b"Create a new workspace?");
    run.send(b"\x1b");
    // The help text shows that the dialog is back. Sent together, both keys
    // would be read as one.
    run.until(b"Enter the path to an existing");
    run.send(b"\x1b");
    run.wait_exit();

    assert!(!run.temp.path().join("workspace").exists());
    assert_eq!(
        std::fs::read(run.temp.path().join("config/sinota/workspaces.toml")).unwrap(),
        state
    );
}

#[test]
fn resolved_workspace_omits_git_when_disabled_or_repository_missing() {
    for (enabled, repository) in [(false, true), (true, false)] {
        let run = PtyRun::spawn_config(false, "en", enabled, repository, &[]);
        let bytes = run.until(ALT_SCREEN);
        ordered(
            &bytes,
            &[
                "Preparing workspace...",
                "Loading document...",
                "Preparing editor...",
                "Entering terminal interface...",
            ],
        );
        let prefix = String::from_utf8_lossy(
            &bytes[..bytes
                .windows(ALT_SCREEN.len())
                .position(|part| part == ALT_SCREEN)
                .unwrap()],
        );
        assert!(
            !prefix.contains("Checking Git..."),
            "enabled={enabled}, repository={repository}: {prefix}"
        );
        run.stop();
    }
}

#[test]
fn redirected_and_utility_entry_points_do_not_emit_progress() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home");
    let config_home = temp.path().join("config");
    let workspace = temp.path().join("workspace");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(config_home.join("sinota")).unwrap();
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::write(
        config_home.join("sinota/config.toml"),
        "[git]\nenabled = false\n",
    )
    .unwrap();
    std::fs::write(
        config_home.join("sinota/workspaces.toml"),
        format!(
            "version = 1\nlast_opened = \"{}\"\nrecent = []\n",
            workspace.display()
        ),
    )
    .unwrap();
    let mut help_command = isolated_command(temp.path(), &home, &config_home);
    help_command.arg("--help");
    let help = run_bounded(help_command);
    assert!(help.status.success());
    assert_no_progress(&help.stdout);

    let mut utility = PtyRun::spawn_config(true, "en", false, false, &["--key-debug"]);
    let utility_output = utility.until(b"Sinota Key Debug");
    assert_no_progress(&utility_output);
    utility.send(&[3]);
    utility.wait_exit();
    assert_no_progress(&utility.observe_frame(utility_output));
    utility.stop();

    let redirected_command = isolated_command(temp.path(), &home, &config_home);
    let output = run_bounded(redirected_command);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "stdout must stay empty");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("stdout is not a terminal"),
        "unexpected stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        !workspace.join("journals").exists(),
        "redirected start must not touch the workspace"
    );
}

#[test]
fn key_debug_reports_workspace_switch_pty_inputs() {
    let mut run = PtyRun::spawn_config(true, "en", false, false, &["--key-debug"]);
    run.until(b"Sinota Key Debug");
    std::thread::sleep(Duration::from_millis(250));
    for (input, token) in [
        (&[0x0b][..], b"keymap token: Ctrl+k".as_slice()),
        (b"w", b"keymap token: w".as_slice()),
        (b"\x1b[B", b"keymap token: Down".as_slice()),
        (b"\r", b"keymap token: Enter".as_slice()),
    ] {
        run.send(input);
        run.until(token);
    }
    run.send(&[3]);
    run.wait_exit();
    run.stop();
}

fn isolated_command(
    cwd: &std::path::Path,
    home: &std::path::Path,
    config: &std::path::Path,
) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_sinota"));
    command
        .current_dir(cwd)
        .env_clear()
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", config)
        .env("TERM", "xterm-256color")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn run_bounded(mut command: Command) -> std::process::Output {
    let mut child = command.spawn().expect("spawn subprocess");
    let deadline = Instant::now() + DEADLINE;
    loop {
        if child.try_wait().expect("poll subprocess").is_some() {
            return child.wait_with_output().expect("collect subprocess output");
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("subprocess timed out");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn assert_no_progress(bytes: &[u8]) {
    for line in [
        "Preparing workspace...",
        "Checking Git...",
        "Loading document...",
        "Preparing editor...",
        "Entering terminal interface...",
        "Arbeitsbereich wird vorbereitet...",
        "Git wird geprüft...",
        "Dokument wird geladen...",
        "Editor wird vorbereitet...",
        "Terminal-Oberfläche wird gestartet...",
    ] {
        assert!(
            !String::from_utf8_lossy(bytes).contains(line),
            "unexpected progress output {line:?}"
        );
    }
}

#[test]
fn resolved_workspace_appends_startup_timing_line_after_first_frame() {
    let run = PtyRun::spawn_config(false, "en", true, true, &[]);
    run.until(ALT_SCREEN);
    let path = run
        .temp
        .path()
        .join("workspace/.sinota/log/startup-timing.log");
    let deadline = Instant::now() + DEADLINE;
    let content = loop {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        if content.ends_with('\n') {
            break content;
        }
        assert!(Instant::now() < deadline, "no startup timing line written");
        std::thread::sleep(Duration::from_millis(10));
    };
    let lines: Vec<&str> = content.lines().collect();
    assert_eq!(lines.len(), 1, "{content}");
    let fields: Vec<&str> = lines[0].split(' ').collect();
    let keys: Vec<&str> = fields[1..]
        .iter()
        .map(|field| field.split_once('=').expect("key=value field").0)
        .collect();
    assert_eq!(
        keys,
        [
            "version",
            "workspace_ms",
            "git_ms",
            "document_ms",
            "editor_ms",
            "tui_ms",
            "total_ms",
            "pages"
        ],
        "{content}"
    );
    assert!(fields[0].ends_with('Z'), "{content}");
    assert!(
        !content.contains(&run.temp.path().display().to_string()),
        "{content}"
    );
    run.stop();
}

#[test]
fn first_run_without_workspace_writes_no_startup_timing_line() {
    let run = PtyRun::spawn(true, "en", false);
    let bytes = run.until(ALT_SCREEN);
    run.observe_frame(bytes);
    assert!(
        !run.temp
            .path()
            .join("workspace/.sinota/log/startup-timing.log")
            .exists()
    );
    run.stop();
}
