use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use portable_pty::{Child, CommandBuilder, ExitStatus, MasterPty, PtySize, native_pty_system};
use serde::Deserialize;
use sinota::core::commands::{Command, EditorMode};
use sinota::core::cursor::Cursor;
use sinota::core::document::{BlockId, PageKey};
use sinota::core::view_mode::ViewMode;
use sinota::ui::input::{
    NormalizedKey, NormalizedKeyCode, NormalizedModifiers, format_key_for_keymap,
};
use sinota::ui::tui::{KeyAction, Keymap};
use tempfile::TempDir;

const FIXTURE_BYTES: &[u8] = include_bytes!("fixtures/keymap_pty_167.toml");
const ORACLE_BYTES: &[u8] = include_bytes!("../spec/tasks/fixtures/keymap-pty-167.toml");
const SETUP_MARKER: &[u8] = b"\x1b[>1u";
const OUTPUT_LIMIT: usize = 64 * 1024;
const READ_CHUNK: usize = 4 * 1024;
const SESSION_TIMEOUT: Duration = Duration::from_secs(10);
const CLEANUP_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Deserialize)]
struct Oracle {
    schema_version: u32,
    expected_case_count: usize,
    cases: Vec<OracleCase>,
}

#[derive(Debug, Deserialize)]
struct OracleCase {
    id: String,
    bytes: Vec<u8>,
    tokens: Vec<String>,
}

fn oracle() -> Oracle {
    toml::from_str(std::str::from_utf8(FIXTURE_BYTES).expect("fixture must be UTF-8"))
        .expect("fixture must match schema")
}

fn normalised_token(token: &str) -> NormalizedKey {
    match token {
        "Ctrl+p" => NormalizedKey::new(NormalizedKeyCode::Char('p'), NormalizedModifiers::ctrl()),
        "Ctrl+k" => NormalizedKey::new(NormalizedKeyCode::Char('k'), NormalizedModifiers::ctrl()),
        "Ctrl+h" => NormalizedKey::new(NormalizedKeyCode::Char('h'), NormalizedModifiers::ctrl()),
        "a" => NormalizedKey::char('a'),
        "g" => NormalizedKey::char('g'),
        "c" => NormalizedKey::char('c'),
        "Backspace" => NormalizedKey::bare(NormalizedKeyCode::Backspace),
        "Esc" => NormalizedKey::bare(NormalizedKeyCode::Escape),
        other => panic!("unsupported fixture token: {other}"),
    }
}

fn edit_mode() -> EditorMode {
    EditorMode::Edit {
        cursor: Cursor::new(BlockId::new(), 0),
        char_selection: None,
    }
}

fn select_mode() -> EditorMode {
    EditorMode::Select {
        selected_block: Some(BlockId::new()),
        multi_block_selection: None,
        table_row_selection: None,
    }
}

fn single_page() -> ViewMode {
    ViewMode::single_page(PageKey::from_name("pck14-test"))
}

fn dispatch_sequence(
    tokens: &[String],
    mode: EditorMode,
    expected_actions: &[KeyAction],
    expected_pending: &[bool],
) {
    let mut keymap = Keymap::arrow_first();
    let view = single_page();
    for ((token, expected_action), expected_is_pending) in
        tokens.iter().zip(expected_actions).zip(expected_pending)
    {
        let action = keymap.map(&normalised_token(token), mode.clone(), true, &view);
        assert_eq!(&action, expected_action, "unexpected action for {token}");
        assert_eq!(
            keymap.has_pending(),
            *expected_is_pending,
            "unexpected pending state for {token}"
        );
    }
}

#[test]
fn pck14_oracle_is_complete_and_byte_identical() {
    assert_eq!(FIXTURE_BYTES, ORACLE_BYTES);
    let oracle = oracle();
    assert_eq!(oracle.schema_version, 1);
    assert_eq!(oracle.expected_case_count, 6);
    assert_eq!(oracle.cases.len(), oracle.expected_case_count);

    let expected_ids = [
        "direct_ctrl_p",
        "two_key_alert",
        "three_key_git",
        "legacy_control_h",
        "legacy_backspace",
        "escape",
    ];
    let ids = oracle
        .cases
        .iter()
        .map(|case| case.id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(ids, expected_ids);
    let unique_ids = ids
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(unique_ids.len(), expected_ids.len());
    for case in oracle.cases {
        assert!(!case.bytes.is_empty(), "{} has no bytes", case.id);
        assert!(!case.tokens.is_empty(), "{} has no tokens", case.id);
        assert_eq!(case.bytes.len(), case.tokens.len(), "{} length", case.id);
        assert!(case.tokens.iter().all(|token| !token.is_empty()));
    }
}

#[test]
fn pck14_canonical_tokens_dispatch_through_standard_keymap() {
    let oracle = oracle();
    for case in &oracle.cases {
        match case.id.as_str() {
            "direct_ctrl_p" => {
                let actions = [KeyAction::OpenQuickOpen];
                dispatch_sequence(&case.tokens, edit_mode(), &actions, &[false]);
                dispatch_sequence(&case.tokens, select_mode(), &actions, &[false]);
            }
            "two_key_alert" => {
                let actions = [KeyAction::None, KeyAction::Command(Command::DismissAlerts)];
                dispatch_sequence(&case.tokens, edit_mode(), &actions, &[true, false]);
                dispatch_sequence(&case.tokens, select_mode(), &actions, &[true, false]);
            }
            "three_key_git" => {
                let actions = [
                    KeyAction::None,
                    KeyAction::None,
                    KeyAction::Command(Command::GitCommit),
                ];
                dispatch_sequence(&case.tokens, edit_mode(), &actions, &[true, true, false]);
                dispatch_sequence(&case.tokens, select_mode(), &actions, &[true, true, false]);
            }
            "legacy_control_h" => {
                dispatch_sequence(&case.tokens, edit_mode(), &[KeyAction::None], &[false]);
                dispatch_sequence(&case.tokens, select_mode(), &[KeyAction::None], &[false]);
            }
            "legacy_backspace" => {
                dispatch_sequence(
                    &case.tokens,
                    edit_mode(),
                    &[KeyAction::Command(Command::DeleteBackward)],
                    &[false],
                );
                dispatch_sequence(&case.tokens, select_mode(), &[KeyAction::None], &[false]);
            }
            "escape" => {
                for mode in [edit_mode(), select_mode()] {
                    let mut keymap = Keymap::arrow_first();
                    let view = single_page();
                    assert_eq!(
                        keymap.map(&normalised_token("Ctrl+k"), mode.clone(), true, &view),
                        KeyAction::None
                    );
                    assert!(keymap.has_pending());
                    assert_eq!(
                        keymap.map(&normalised_token(&case.tokens[0]), mode, true, &view),
                        KeyAction::None
                    );
                    assert!(!keymap.has_pending());
                }
            }
            other => panic!("unhandled fixture case: {other}"),
        }
    }
}

#[test]
fn pck14_control_event_normalisation_preserves_distinctions() {
    for code in [
        KeyCode::Char('\u{8}'),
        KeyCode::Char('\u{7f}'),
        KeyCode::Backspace,
    ] {
        for (modifiers, expected) in [
            (KeyModifiers::NONE, "Backspace"),
            (KeyModifiers::CONTROL, "Ctrl+Backspace"),
        ] {
            let key = NormalizedKey::from_crossterm(KeyEvent::new(code, modifiers));
            assert_eq!(format_key_for_keymap(&key), expected);
        }
    }

    let explicit_ctrl_h =
        NormalizedKey::from_crossterm(KeyEvent::new(KeyCode::Char('h'), KeyModifiers::CONTROL));
    assert_eq!(format_key_for_keymap(&explicit_ctrl_h), "Ctrl+h");
    assert_eq!(explicit_ctrl_h.code, NormalizedKeyCode::Char('h'));
}

#[derive(Default)]
struct OutputParser {
    bytes: Vec<u8>,
    parsed_through: usize,
    tokens: Vec<String>,
}

impl OutputParser {
    fn push(&mut self, chunk: &[u8]) -> Result<(), String> {
        if self.bytes.len() + chunk.len() > OUTPUT_LIMIT {
            return Err(format!("PTY output exceeded {OUTPUT_LIMIT} bytes"));
        }
        self.bytes.extend_from_slice(chunk);
        while let Some(relative_end) = self.bytes[self.parsed_through..]
            .iter()
            .position(|byte| *byte == b'\n')
        {
            let end = self.parsed_through + relative_end;
            self.parse_line(self.parsed_through, end, true)?;
            self.parsed_through = end + 1;
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<(), String> {
        if self.parsed_through < self.bytes.len() {
            self.parse_line(self.parsed_through, self.bytes.len(), false)?;
            self.parsed_through = self.bytes.len();
        }
        Ok(())
    }

    fn parse_line(&mut self, start: usize, end: usize, terminated: bool) -> Result<(), String> {
        let mut line = &self.bytes[start..end];
        if line.last() == Some(&b'\r') {
            line = &line[..line.len() - 1];
        }
        line = strip_control_framing(line)?;
        if line.is_empty() || is_known_diagnostic_line(line) {
            return Ok(());
        }
        let Some(value) = line.strip_prefix(b"keymap token: ") else {
            return Err(format!(
                "unexpected or malformed key-debug line: {:?}",
                String::from_utf8_lossy(line)
            ));
        };
        if !terminated {
            return Err("incomplete trailing keymap token record".to_string());
        }
        if value.is_empty() {
            return Err("empty keymap token record".to_string());
        }
        let token =
            std::str::from_utf8(value).map_err(|_| "non-UTF-8 keymap token record".to_string())?;
        if token.chars().any(char::is_control) {
            return Err("control character in keymap token record".to_string());
        }
        self.tokens.push(token.to_string());
        Ok(())
    }

    fn is_ready(&self) -> bool {
        self.bytes
            .windows(SETUP_MARKER.len())
            .any(|part| part == SETUP_MARKER)
    }
}

fn strip_control_framing(mut line: &[u8]) -> Result<&[u8], String> {
    const FRAMES: [&[u8]; 10] = [
        b"\x1b[>1u",
        b"\x1b[<1u",
        b"\x1b[?25h",
        b"\x1b[?1015l",
        b"\x1b[?1006l",
        b"\x1b[?1003l",
        b"\x1b[?1002l",
        b"\x1b[?1000l",
        b"\x1b[?1049l",
        b"\x1b[?2004l",
    ];
    while line.starts_with(b"\x1b[") {
        let Some(frame) = FRAMES.iter().find(|frame| line.starts_with(frame)) else {
            return Err("unrecognised terminal control framing".to_string());
        };
        line = &line[frame.len()..];
    }
    Ok(line)
}

fn is_known_diagnostic_line(line: &[u8]) -> bool {
    const STARTUP_LINES: [&[u8]; 7] = [
        b"Sinota Key Debug",
        b"Press keys to inspect how Sinota sees them.",
        b"Press Esc or Ctrl+C to exit.",
        b"For each key press, Sinota prints:",
        b"- the raw terminal event",
        b"- the normalized Sinota key",
        b"- the key token you can use in keymap.toml",
    ];
    STARTUP_LINES.contains(&line)
        || [b"raw: ".as_slice(), b"normalized: "]
            .iter()
            .any(|prefix| line.starts_with(prefix) && line.len() > prefix.len())
        || line.strip_prefix(b"resize: ").is_some_and(|size| {
            size.contains(&b'x') && size.iter().all(|b| b.is_ascii_digit() || *b == b'x')
        })
}

fn validate_tokens(actual: &[String], expected: &[String]) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "token mismatch: expected {expected:?}, got {actual:?}"
        ))
    }
}

fn validate_token_prefix(actual: &[String], expected: &[String]) -> Result<(), String> {
    if actual.len() <= expected.len()
        && actual
            .iter()
            .zip(expected)
            .all(|(actual, expected)| actual == expected)
    {
        Ok(())
    } else {
        validate_tokens(actual, expected)
    }
}

#[test]
fn pck14_output_parser_handles_fragmentation_and_rejects_mismatch() {
    let mut parser = OutputParser::default();
    for chunk in [
        b"Sinota Key Debug\r\n\x1b[>".as_slice(),
        b"1u\r\nkeymap to",
        b"ken: Ctrl+k\r",
        b"\nkeymap token: a\r\n\x1b[<1u",
    ] {
        parser.push(chunk).expect("fragmented output must parse");
    }
    parser
        .finish()
        .expect("trailing terminal output must parse");
    assert!(parser.is_ready());
    assert_eq!(parser.tokens, ["Ctrl+k", "a"]);
    validate_tokens(&parser.tokens, &["Ctrl+k".into(), "a".into()])
        .expect("matching ordered records must pass");
    assert!(validate_tokens(&parser.tokens, &["a".into(), "Ctrl+k".into()]).is_err());
    assert!(validate_tokens(&parser.tokens, &["Ctrl+k".into()]).is_err());

    let mut reset_frame = OutputParser::default();
    reset_frame
        .push(b"\x1b[?1015lkeymap token: Ctrl+p\r\n")
        .expect("observed reset framing adjacent to a token must parse");
    assert_eq!(reset_frame.tokens, ["Ctrl+p"]);

    let mut bracketed_paste_frame = OutputParser::default();
    bracketed_paste_frame
        .push(b"\x1b[?2004lkeymap token: Ctrl+p\r\n")
        .expect("observed bracketed-paste framing adjacent to a token must parse");
    assert_eq!(bracketed_paste_frame.tokens, ["Ctrl+p"]);

    let mut output_limit = OutputParser::default();
    let within_limit = vec![b'x'; OUTPUT_LIMIT];
    output_limit
        .push(&within_limit)
        .expect("output exactly at the parser limit must be buffered");
    let error = output_limit
        .push(b"x")
        .expect_err("output above the parser limit must be rejected");
    assert_eq!(error, format!("PTY output exceeded {OUTPUT_LIMIT} bytes"));
    assert_eq!(output_limit.bytes.len(), OUTPUT_LIMIT);

    for invalid in [
        b"keymap token:Ctrl+p\r\n".as_slice(),
        b"prefix keymap token: Ctrl+p\r\n",
        b"keymap token: \r\n",
        b"\x1b[?9999hkeymap token: Ctrl+p\r\n",
        b"\x1b[?1015keymap token: Ctrl+p\r\n",
    ] {
        let mut malformed = OutputParser::default();
        assert!(malformed.push(invalid).is_err(), "accepted {invalid:?}");
    }
    let mut incomplete = OutputParser::default();
    incomplete
        .push(b"keymap token: Ctrl+p")
        .expect("unterminated data is buffered");
    assert!(incomplete.finish().is_err());

    let deadline = Instant::now() + Duration::from_secs(1);
    let mut short_io = ScriptedIo::with_writes([
        WriteStep::Error(io::ErrorKind::Interrupted),
        WriteStep::Error(io::ErrorKind::WouldBlock),
        WriteStep::Count(1),
        WriteStep::Count(8),
    ]);
    write_with_deadline(&mut short_io, b"Ctrl+K", deadline).expect("short write sequence");
    assert_eq!(short_io.written, b"Ctrl+K");

    let observer = cleanup_observer();
    let io = ScriptedIo::with_reads([
        ReadStep::Error(io::ErrorKind::Interrupted),
        ReadStep::Error(io::ErrorKind::WouldBlock),
        ReadStep::Data(b"keymap token: Esc\r\n".to_vec()),
        ReadStep::Data(b"\x1b[<1u".to_vec()),
        ReadStep::Eof,
    ]);
    let child = ScriptedChild::new(41, [ChildStep::Exited(0)], [KillStep::Ok]);
    let mut session = PtySession::scripted(io, child, observer.clone());
    session
        .wait_for_exit_and_output(&["Esc".to_string()])
        .expect("child exit must not discard queued final output");
    drop(session);
    assert_cleanup(&observed_cleanup(&observer)).expect("scripted success cleanup");

    let observer = cleanup_observer();
    let io = ScriptedIo::with_reads([
        ReadStep::Data(b"keymap token: Esc\r\n".to_vec()),
        ReadStep::Eof,
    ]);
    let child = ScriptedChild::new(42, [ChildStep::Exited(7)], [KillStep::Ok]);
    let mut session = PtySession::scripted(io, child, observer.clone());
    assert!(
        session
            .wait_for_exit_and_output(&["Esc".to_string()])
            .expect_err("non-zero exit must fail")
            .contains("status 7")
    );
    drop(session);
    assert_cleanup(&observed_cleanup(&observer)).expect("non-zero child was reaped");

    let mut blocked = ScriptedIo::with_poll([false]);
    assert!(
        write_with_deadline(&mut blocked, b"x", Instant::now())
            .expect_err("expired write must fail")
            .contains("timed out")
    );

    let observer = cleanup_observer();
    let child = ScriptedChild::new(
        43,
        [
            ChildStep::Error(io::ErrorKind::Other),
            ChildStep::Error(io::ErrorKind::Other),
        ],
        [KillStep::Error(io::ErrorKind::PermissionDenied)],
    );
    let session = PtySession::scripted(ScriptedIo::default(), child, observer.clone());
    drop(session);
    let report = observed_cleanup(&observer);
    let cleanup_error = assert_cleanup(&report).expect_err("cleanup faults must be observable");
    assert!(cleanup_error.contains("PID 43"));
    assert!(cleanup_error.contains("kill"));
    assert!(cleanup_error.contains("try_wait"));

    let observer = cleanup_observer();
    let child = ScriptedChild::new(
        44,
        [
            ChildStep::Error(io::ErrorKind::Interrupted),
            ChildStep::Running,
            ChildStep::Exited(0),
        ],
        [KillStep::Error(io::ErrorKind::Interrupted), KillStep::Ok],
    );
    let session = PtySession::scripted(ScriptedIo::default(), child, observer.clone());
    drop(session);
    assert_cleanup(&observed_cleanup(&observer)).expect("interrupted cleanup operations retry");

    let removal_failure = CleanupReport {
        child_pid: Some(45),
        child_reaped: true,
        io_closed: true,
        master_closed: true,
        temp_removed: false,
        errors: vec!["temporary cwd removal failed: scripted denial".to_string()],
    };
    let error = assert_cleanup(&removal_failure).expect_err("removal failure must be observable");
    assert!(error.contains("PID 45"));
    assert!(error.contains("removal failed"));
}

fn isolated_command(cwd: &Path) -> CommandBuilder {
    let executable = Path::new(env!("CARGO_BIN_EXE_sinota"));
    assert!(
        executable.is_absolute(),
        "Cargo binary path must be absolute"
    );
    let mut command = CommandBuilder::new(executable);
    command.arg("--key-debug");
    command.cwd(cwd);
    command.env_clear();
    command.env("TERM", "xterm-256color");
    command
}

#[test]
fn pck14_child_builder_is_isolated() {
    let temp_dir = tempfile::tempdir().expect("temporary cwd");
    let command = isolated_command(temp_dir.path());
    assert_eq!(command.get_argv().len(), 2);
    assert_eq!(
        command.get_argv()[0],
        OsStr::new(env!("CARGO_BIN_EXE_sinota"))
    );
    assert_eq!(command.get_argv()[1], OsStr::new("--key-debug"));
    assert_eq!(
        command.get_cwd().map(PathBuf::from).as_deref(),
        Some(temp_dir.path())
    );
    assert_eq!(command.get_env("TERM"), Some(OsStr::new("xterm-256color")));
    assert_eq!(command.iter_extra_env_as_str().count(), 1);
    assert_eq!(temp_dir.path().read_dir().expect("read cwd").count(), 0);
}

#[derive(Clone, Copy)]
enum PollInterest {
    Read,
    Write,
}

trait SessionIo: Read + Write + Send {
    fn poll_ready(&mut self, interest: PollInterest, timeout: Duration) -> io::Result<bool>;
}

#[cfg(target_os = "linux")]
struct BorrowedMasterDescriptor(filedescriptor::RawFileDescriptor);

#[cfg(target_os = "linux")]
impl filedescriptor::AsRawFileDescriptor for BorrowedMasterDescriptor {
    fn as_raw_file_descriptor(&self) -> filedescriptor::RawFileDescriptor {
        self.0
    }
}

#[cfg(target_os = "linux")]
struct DescriptorIo {
    descriptor: filedescriptor::FileDescriptor,
}

#[cfg(target_os = "linux")]
impl Read for DescriptorIo {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.descriptor.read(buffer)
    }
}

#[cfg(target_os = "linux")]
impl Write for DescriptorIo {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.descriptor.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.descriptor.flush()
    }
}

#[cfg(target_os = "linux")]
impl SessionIo for DescriptorIo {
    fn poll_ready(&mut self, interest: PollInterest, timeout: Duration) -> io::Result<bool> {
        use filedescriptor::{AsRawFileDescriptor, POLLIN, POLLOUT, poll, pollfd};

        let requested = match interest {
            PollInterest::Read => POLLIN,
            PollInterest::Write => POLLOUT,
        };
        let mut descriptors = [pollfd {
            fd: self.descriptor.as_raw_file_descriptor(),
            events: requested,
            revents: 0,
        }];
        poll(&mut descriptors, Some(timeout))
            .map(|count| count > 0)
            .map_err(descriptor_error)
    }
}

#[cfg(target_os = "linux")]
fn descriptor_error(error: filedescriptor::Error) -> io::Error {
    use std::error::Error;

    let kind = error
        .source()
        .and_then(|source| source.downcast_ref::<io::Error>())
        .map_or(io::ErrorKind::Other, io::Error::kind);
    io::Error::new(kind, error)
}

#[cfg(target_os = "linux")]
fn nonblocking_master_io(master: &dyn MasterPty) -> Result<Box<dyn SessionIo>, String> {
    let raw = master
        .as_raw_fd()
        .ok_or_else(|| "Linux PTY master has no raw descriptor".to_string())?;
    let borrowed = BorrowedMasterDescriptor(raw);
    let mut descriptor = filedescriptor::FileDescriptor::dup(&borrowed)
        .map_err(|error| format!("failed to duplicate PTY master descriptor: {error}"))?;
    descriptor
        .set_non_blocking(true)
        .map_err(|error| format!("failed to make PTY descriptor non-blocking: {error}"))?;
    Ok(Box::new(DescriptorIo { descriptor }))
}

#[cfg(not(target_os = "linux"))]
fn nonblocking_master_io(_master: &dyn MasterPty) -> Result<Box<dyn SessionIo>, String> {
    Err("real PTY descriptor adapter is supported only on Linux".to_string())
}

trait ChildControl: Send {
    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>>;
    fn kill(&mut self) -> io::Result<()>;
    fn process_id(&self) -> Option<u32>;
}

impl ChildControl for Box<dyn Child + Send + Sync> {
    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.as_mut().try_wait()
    }

    fn kill(&mut self) -> io::Result<()> {
        self.as_mut().kill()
    }

    fn process_id(&self) -> Option<u32> {
        self.as_ref().process_id()
    }
}

#[derive(Clone, Debug, Default)]
struct CleanupReport {
    child_pid: Option<u32>,
    child_reaped: bool,
    io_closed: bool,
    master_closed: bool,
    temp_removed: bool,
    errors: Vec<String>,
}

type CleanupObserver = Arc<Mutex<Option<CleanupReport>>>;

struct PtySession {
    child: Option<Box<dyn ChildControl>>,
    child_reaped: bool,
    exit_status: Option<ExitStatus>,
    master: Option<Box<dyn MasterPty + Send>>,
    io: Option<Box<dyn SessionIo>>,
    read_eof: bool,
    parser: OutputParser,
    temp_dir: Option<TempDir>,
    observer: CleanupObserver,
    deadline: Instant,
    cleanup_report: Option<CleanupReport>,
}

impl PtySession {
    fn spawn(observer: CleanupObserver) -> Result<Self, String> {
        let temp_dir = tempfile::tempdir().map_err(|error| error.to_string())?;
        let command = isolated_command(temp_dir.path());
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 24,
                cols: 80,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|error| error.to_string())?;
        let io = nonblocking_master_io(pair.master.as_ref())?;
        let child = pair
            .slave
            .spawn_command(command)
            .map_err(|error| error.to_string())?;
        let session = Self {
            child: Some(Box::new(child)),
            child_reaped: false,
            exit_status: None,
            master: Some(pair.master),
            io: Some(io),
            read_eof: false,
            parser: OutputParser::default(),
            temp_dir: Some(temp_dir),
            observer,
            deadline: Instant::now() + SESSION_TIMEOUT,
            cleanup_report: None,
        };
        drop(pair.slave);
        Ok(session)
    }

    fn scripted(io: ScriptedIo, child: ScriptedChild, observer: CleanupObserver) -> Self {
        Self {
            child: Some(Box::new(child)),
            child_reaped: false,
            exit_status: None,
            master: None,
            io: Some(Box::new(io)),
            read_eof: false,
            parser: OutputParser::default(),
            temp_dir: Some(tempfile::tempdir().expect("scripted temporary cwd")),
            observer,
            deadline: Instant::now() + Duration::from_secs(1),
            cleanup_report: None,
        }
    }

    fn wait_ready(&mut self) -> Result<(), String> {
        while !self.parser.is_ready() {
            self.pump_until(self.deadline)?;
            if self.read_eof {
                return Err("PTY output ended before keyboard setup marker".to_string());
            }
        }
        if !self.parser.tokens.is_empty() {
            return Err("received key records before test input".to_string());
        }
        Ok(())
    }

    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        write_with_deadline(
            self.io.as_mut().ok_or("PTY descriptor is closed")?.as_mut(),
            bytes,
            self.deadline,
        )
    }

    fn wait_for_tokens(&mut self, expected: &[String], deadline: Instant) -> Result<(), String> {
        while self.parser.tokens.len() < expected.len() {
            self.pump_until(deadline)?;
            validate_token_prefix(&self.parser.tokens, expected)?;
            if self.read_eof {
                return Err(format!(
                    "PTY output ended after {} of {} token records",
                    self.parser.tokens.len(),
                    expected.len()
                ));
            }
        }
        validate_token_prefix(&self.parser.tokens, expected)
    }

    fn wait_for_exit_and_output(&mut self, expected: &[String]) -> Result<(), String> {
        while !self.child_reaped || !self.read_eof {
            self.pump_until(self.deadline)?;
            validate_token_prefix(&self.parser.tokens, expected)?;
        }
        self.parser.finish()?;
        validate_tokens(&self.parser.tokens, expected)?;
        let status = self
            .exit_status
            .as_ref()
            .ok_or_else(|| "child was reaped without an exit status".to_string())?;
        if !status.success() {
            return Err(format!(
                "key-debug child exited with status {}{}",
                status.exit_code(),
                status
                    .signal()
                    .map_or_else(String::new, |signal| format!(" ({signal})"))
            ));
        }
        Ok(())
    }

    fn pump_until(&mut self, deadline: Instant) -> Result<(), String> {
        self.poll_child(deadline)?;
        if Instant::now() >= deadline {
            return Err("PTY session timed out".to_string());
        }
        if self.read_eof {
            std::thread::sleep(
                deadline
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(10)),
            );
        } else {
            self.read_once(deadline)?;
        }
        self.poll_child(deadline)
    }

    fn read_once(&mut self, deadline: Instant) -> Result<(), String> {
        loop {
            let wait = remaining_poll(deadline)?;
            let io = self.io.as_mut().ok_or("PTY descriptor is closed")?;
            match io.poll_ready(PollInterest::Read, wait) {
                Ok(false) => return Ok(()),
                Ok(true) => {}
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(format!("PTY read poll failed: {error}")),
            }
            let mut buffer = [0_u8; READ_CHUNK];
            match io.read(&mut buffer) {
                Ok(0) => self.read_eof = true,
                Ok(count) => self.parser.push(&buffer[..count])?,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(()),
                Err(error) if error.raw_os_error() == Some(5) => self.read_eof = true,
                Err(error) => return Err(format!("PTY read failed: {error}")),
            }
            return Ok(());
        }
    }

    fn poll_child(&mut self, deadline: Instant) -> Result<(), String> {
        if self.child_reaped {
            return Ok(());
        }
        loop {
            match self.child.as_mut().expect("child owned").try_wait() {
                Ok(Some(status)) => {
                    self.exit_status = Some(status);
                    self.child_reaped = true;
                    return Ok(());
                }
                Ok(None) => return Ok(()),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {
                    if Instant::now() >= deadline {
                        return Err("PTY session timed out while polling child".to_string());
                    }
                }
                Err(error) => return Err(format!("child try_wait failed: {error}")),
            }
        }
    }

    fn temp_path(&self) -> PathBuf {
        self.temp_dir
            .as_ref()
            .expect("temporary cwd owned")
            .path()
            .to_path_buf()
    }

    fn cleanup_inner(&mut self) -> CleanupReport {
        if let Some(report) = &self.cleanup_report {
            return report.clone();
        }
        let deadline = Instant::now() + CLEANUP_TIMEOUT;
        let child_pid = self.child.as_ref().and_then(|child| child.process_id());
        self.io.take();
        self.master.take();
        let mut errors = Vec::new();

        if !self.child_reaped {
            match retry_try_wait(self.child.as_mut().expect("child owned").as_mut(), deadline) {
                Ok(Some(status)) => {
                    self.exit_status.get_or_insert(status);
                    self.child_reaped = true;
                }
                Ok(None) => {}
                Err(error) => errors.push(format!("initial try_wait failed: {error}")),
            }
        }
        if !self.child_reaped {
            if let Err(error) =
                retry_kill(self.child.as_mut().expect("child owned").as_mut(), deadline)
            {
                errors.push(format!("kill failed: {error}"));
            }
            while !self.child_reaped && Instant::now() < deadline {
                match retry_try_wait(self.child.as_mut().expect("child owned").as_mut(), deadline) {
                    Ok(Some(status)) => {
                        self.exit_status.get_or_insert(status);
                        self.child_reaped = true;
                    }
                    Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                    Err(error) => {
                        errors.push(format!("cleanup try_wait failed: {error}"));
                        break;
                    }
                }
            }
        }
        if !self.child_reaped {
            errors.push("cleanup deadline expired with unresolved child state".to_string());
        }
        self.child.take();

        let temp_removed = remove_temp_dir(self.temp_dir.take(), &mut errors);
        let report = CleanupReport {
            child_pid,
            child_reaped: self.child_reaped,
            io_closed: self.io.is_none(),
            master_closed: self.master.is_none(),
            temp_removed,
            errors,
        };
        *self
            .observer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(report.clone());
        self.cleanup_report = Some(report.clone());
        report
    }
}

impl Drop for PtySession {
    fn drop(&mut self) {
        self.cleanup_inner();
    }
}

fn remaining_poll(deadline: Instant) -> Result<Duration, String> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        Err("PTY session timed out".to_string())
    } else {
        Ok(remaining.min(Duration::from_millis(25)))
    }
}

fn write_with_deadline(
    io: &mut dyn SessionIo,
    bytes: &[u8],
    deadline: Instant,
) -> Result<(), String> {
    let mut written = 0;
    while written < bytes.len() {
        let wait = remaining_poll(deadline)?;
        match io.poll_ready(PollInterest::Write, wait) {
            Ok(false) => continue,
            Ok(true) => {}
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(format!("PTY write poll failed: {error}")),
        }
        match io.write(&bytes[written..]) {
            Ok(0) => return Err("PTY write returned zero bytes".to_string()),
            Ok(count) => written += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            Err(error) => return Err(format!("PTY write failed: {error}")),
        }
    }
    Ok(())
}

fn retry_try_wait(
    child: &mut dyn ChildControl,
    deadline: Instant,
) -> io::Result<Option<ExitStatus>> {
    loop {
        match child.try_wait() {
            Err(error)
                if error.kind() == io::ErrorKind::Interrupted && Instant::now() < deadline => {}
            result => return result,
        }
    }
}

fn retry_kill(child: &mut dyn ChildControl, deadline: Instant) -> io::Result<()> {
    loop {
        match child.kill() {
            Err(error)
                if error.kind() == io::ErrorKind::Interrupted && Instant::now() < deadline => {}
            result => return result,
        }
    }
}

fn remove_temp_dir(temp_dir: Option<TempDir>, errors: &mut Vec<String>) -> bool {
    let Some(temp_dir) = temp_dir else {
        return true;
    };
    let path = temp_dir.path().to_path_buf();
    match temp_dir.close() {
        Ok(()) if !path.exists() => true,
        Ok(()) => {
            errors.push(format!("temporary cwd still exists: {}", path.display()));
            false
        }
        Err(error) => {
            errors.push(format!("temporary cwd removal failed: {error}"));
            false
        }
    }
}

fn cleanup_observer() -> CleanupObserver {
    Arc::new(Mutex::new(None))
}

fn observed_cleanup(observer: &CleanupObserver) -> CleanupReport {
    observer
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
        .expect("cleanup report from session guard")
}

fn assert_cleanup(report: &CleanupReport) -> Result<(), String> {
    let mut failures = report.errors.clone();
    if !report.child_reaped {
        failures.push("child was not reaped".to_string());
    }
    if !report.io_closed {
        failures.push("owned I/O descriptor was not closed".to_string());
    }
    if !report.master_closed {
        failures.push("PTY master was not closed".to_string());
    }
    if !report.temp_removed {
        failures.push("temporary cwd was not removed".to_string());
    }
    if failures.is_empty() {
        Ok(())
    } else {
        let child = report.child_pid.map_or_else(
            || "task-owned child with unknown PID".to_string(),
            |pid| format!("task-owned child PID {pid}"),
        );
        Err(format!(
            "cleanup failed for {child}: {}",
            failures.join("; ")
        ))
    }
}

fn run_observed_session(
    operation: impl FnOnce(&mut PtySession) -> Result<(), String>,
) -> Result<(), String> {
    let observer = cleanup_observer();
    let execution = catch_unwind(AssertUnwindSafe(|| {
        let mut session = PtySession::spawn(observer.clone())?;
        operation(&mut session)
    }));
    let cleanup = observer
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    let cleanup_result = cleanup.as_ref().map_or(Ok(()), assert_cleanup);
    match execution {
        Ok(operation_result) => match (operation_result, cleanup_result) {
            (Ok(()), Ok(())) => Ok(()),
            (Err(operation), Ok(())) => Err(operation),
            (Ok(()), Err(cleanup)) => Err(cleanup),
            (Err(operation), Err(cleanup)) => Err(format!("{operation}; {cleanup}")),
        },
        Err(payload) => match cleanup_result {
            Ok(()) => resume_unwind(payload),
            Err(cleanup) => panic!("operation panicked; {cleanup}"),
        },
    }
}

fn run_real_case(case: &OracleCase) -> Result<(), String> {
    run_observed_session(|session| {
        session.wait_ready()?;
        session.send(&case.bytes)?;
        let mut expected = case.tokens.clone();
        if case.id != "escape" {
            session.wait_for_tokens(&expected, session.deadline)?;
            session.send(&[27])?;
            expected.push("Esc".to_string());
        }
        session.wait_for_tokens(&expected, session.deadline)?;
        session.wait_for_exit_and_output(&expected)
    })
}

#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "requires a real Linux PTY")]
fn pck14_linux_pty_legacy_token_matrix() {
    for case in oracle().cases {
        run_real_case(&case).unwrap_or_else(|error| panic!("{}: {error}", case.id));
    }
}

#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "requires a real Linux PTY")]
fn pck14_linux_pty_timeout_reaps_child_and_reader() {
    let observer = cleanup_observer();
    let path = Arc::new(Mutex::new(None));
    let path_for_session = path.clone();
    let execution = catch_unwind(AssertUnwindSafe(|| -> Result<(), String> {
        let mut session = PtySession::spawn(observer.clone())?;
        session.wait_ready()?;
        *path_for_session
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(session.temp_path());
        let forced_deadline = (Instant::now() + Duration::from_millis(100)).min(session.deadline);
        session.wait_for_tokens(&["missing".to_string()], forced_deadline)
    }));
    let report = observed_cleanup(&observer);
    assert_cleanup(&report).unwrap_or_else(|error| panic!("{error}"));
    match execution {
        Ok(Err(error)) => assert!(error.contains("timed out"), "{error}"),
        Ok(Ok(())) => panic!("active child did not hit the forced timeout"),
        Err(payload) => resume_unwind(payload),
    }
    assert!(
        !path
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .expect("recorded temporary path")
            .exists()
    );
}

#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "requires a real Linux PTY")]
fn pck14_linux_pty_unwind_reaps_child_and_reader() {
    let observer = cleanup_observer();
    let path = Arc::new(Mutex::new(None));
    let path_for_session = path.clone();
    let unwind = catch_unwind(AssertUnwindSafe(|| {
        let mut session = PtySession::spawn(observer.clone()).expect("spawn key-debug child");
        session.wait_ready().expect("wait for setup marker");
        *path_for_session
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(session.temp_path());
        let _active_session = session;
        panic!("intentional PCK-14 cleanup probe");
    }));
    let report = observed_cleanup(&observer);
    assert_cleanup(&report).unwrap_or_else(|error| panic!("{error}"));
    assert!(unwind.is_err(), "intentional assertion did not unwind");
    assert!(
        !path
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .expect("recorded temporary path")
            .exists()
    );
}

#[derive(Default)]
struct ScriptedIo {
    reads: std::collections::VecDeque<ReadStep>,
    writes: std::collections::VecDeque<WriteStep>,
    polls: std::collections::VecDeque<bool>,
    written: Vec<u8>,
}

impl ScriptedIo {
    fn with_reads(steps: impl IntoIterator<Item = ReadStep>) -> Self {
        Self {
            reads: steps.into_iter().collect(),
            ..Self::default()
        }
    }

    fn with_writes(steps: impl IntoIterator<Item = WriteStep>) -> Self {
        Self {
            writes: steps.into_iter().collect(),
            ..Self::default()
        }
    }

    fn with_poll(steps: impl IntoIterator<Item = bool>) -> Self {
        Self {
            polls: steps.into_iter().collect(),
            ..Self::default()
        }
    }
}

enum ReadStep {
    Data(Vec<u8>),
    Eof,
    Error(io::ErrorKind),
}

enum WriteStep {
    Count(usize),
    Error(io::ErrorKind),
}

impl Read for ScriptedIo {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self
            .reads
            .pop_front()
            .unwrap_or(ReadStep::Error(io::ErrorKind::WouldBlock))
        {
            ReadStep::Data(mut bytes) => {
                let count = bytes.len().min(buffer.len());
                buffer[..count].copy_from_slice(&bytes[..count]);
                if count < bytes.len() {
                    bytes.drain(..count);
                    self.reads.push_front(ReadStep::Data(bytes));
                }
                Ok(count)
            }
            ReadStep::Eof => Ok(0),
            ReadStep::Error(kind) => Err(io::Error::from(kind)),
        }
    }
}

impl Write for ScriptedIo {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        match self
            .writes
            .pop_front()
            .unwrap_or(WriteStep::Count(buffer.len()))
        {
            WriteStep::Count(requested) => {
                let count = requested.min(buffer.len());
                self.written.extend_from_slice(&buffer[..count]);
                Ok(count)
            }
            WriteStep::Error(kind) => Err(io::Error::from(kind)),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl SessionIo for ScriptedIo {
    fn poll_ready(&mut self, interest: PollInterest, _timeout: Duration) -> io::Result<bool> {
        Ok(self.polls.pop_front().unwrap_or(match interest {
            PollInterest::Read => !self.reads.is_empty(),
            PollInterest::Write => true,
        }))
    }
}

enum ChildStep {
    Running,
    Exited(u32),
    Error(io::ErrorKind),
}

enum KillStep {
    Ok,
    Error(io::ErrorKind),
}

struct ScriptedChild {
    pid: u32,
    waits: std::collections::VecDeque<ChildStep>,
    kills: std::collections::VecDeque<KillStep>,
}

impl ScriptedChild {
    fn new(
        pid: u32,
        waits: impl IntoIterator<Item = ChildStep>,
        kills: impl IntoIterator<Item = KillStep>,
    ) -> Self {
        Self {
            pid,
            waits: waits.into_iter().collect(),
            kills: kills.into_iter().collect(),
        }
    }
}

impl ChildControl for ScriptedChild {
    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        match self.waits.pop_front() {
            Some(ChildStep::Running) => Ok(None),
            Some(ChildStep::Exited(code)) => Ok(Some(ExitStatus::with_exit_code(code))),
            Some(ChildStep::Error(kind)) => Err(io::Error::from(kind)),
            None => Ok(None),
        }
    }

    fn kill(&mut self) -> io::Result<()> {
        match self.kills.pop_front().unwrap_or(KillStep::Ok) {
            KillStep::Ok => Ok(()),
            KillStep::Error(kind) => Err(io::Error::from(kind)),
        }
    }

    fn process_id(&self) -> Option<u32> {
        Some(self.pid)
    }
}
