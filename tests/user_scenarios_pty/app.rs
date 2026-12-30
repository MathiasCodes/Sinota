//! The real program in a pseudo-terminal, with a home of its own.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use tempfile::TempDir;

use crate::drive::{self, Drive};
use crate::screen::Screen;

/// Only reached when the awaited event never happens; generous, so that machine
/// load cannot reach it.
pub const DEADLINE: Duration = Duration::from_secs(40);
const POLL: Duration = Duration::from_millis(20);
const ROWS: u16 = 30;
const COLUMNS: u16 = 150;

/// The folders of one user: a workspace with the mount `kb` beside it.
pub struct Home {
    _temp: TempDir,
    root: PathBuf,
    pub workspace: PathBuf,
    pub mount: PathBuf,
    language: &'static str,
    git: bool,
    autosave_seconds: u32,
}

impl Home {
    /// `files` are relative to the folder which holds `ws` and `kb`.
    pub fn new(files: &[(&str, &str)]) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        // Many programs do not accept the prefix which Windows adds.
        let plain = root.to_str().and_then(|path| path.strip_prefix(r"\\?\"));
        let root = plain.map(PathBuf::from).unwrap_or(root);
        for folder in ["home", "config/sinota", "state", "ws/.sinota", "kb"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        for (path, content) in files {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        fs::write(
            root.join("ws/.sinota/mounts.toml"),
            "[mounts.kb]\npath = \"../kb\"\n",
        )
        .unwrap();
        Home {
            workspace: root.join("ws"),
            mount: root.join("kb"),
            root,
            _temp: temp,
            language: "en",
            git: false,
            autosave_seconds: 1,
        }
    }

    pub fn language(mut self, language: &'static str) -> Self {
        self.language = language;
        self
    }

    pub fn autosave_seconds(mut self, seconds: u32) -> Self {
        self.autosave_seconds = seconds;
        self
    }

    pub fn with_git(mut self) -> Self {
        self.git = true;
        fs::write(
            self.root.join("home/.gitconfig"),
            "[user]\nname = Test\nemail = test@example.invalid\n[init]\ndefaultBranch = main\n",
        )
        .unwrap();
        self.git(&["init", "--quiet"]);
        self
    }

    /// The output of Git in the workspace.
    pub fn git(&self, arguments: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .args(arguments)
            .current_dir(&self.workspace)
            .env_clear()
            .env("HOME", self.root.join("home"))
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .output()
            .expect("run git");
        assert!(output.status.success(), "git {arguments:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    /// Two places at which a drive can be connected.
    pub fn places(&self) -> [PathBuf; 2] {
        drive::places(&self.root)
    }

    /// Move the workspace `ws` or the mount `kb` to a drive, which is connected
    /// at the first place. The drive has to be dropped before the home.
    pub fn move_to_drive(&mut self, folder: &str) -> Drive {
        let mut drive = Drive::new(&self.root.join("drive"));
        fs::rename(self.root.join(folder), drive.content.join(folder)).unwrap();
        drive.connect(&self.places()[0]);
        let moved = drive.place.join(folder);
        match folder {
            "ws" => self.workspace = moved,
            _ => self.mount = moved,
        }
        fs::write(
            self.workspace.join(".sinota/mounts.toml"),
            format!("[mounts.kb]\npath = '{}'\n", self.mount.display()),
        )
        .unwrap();
        drive
    }

    /// The folder for the state of Sinota outside the workspace.
    pub fn state(&self) -> PathBuf {
        self.root.join("state")
    }

    pub fn page(&self, name: &str) -> PathBuf {
        self.workspace.join(format!("pages/{name}.md"))
    }

    /// The conflict copies in the workspace and the mount.
    pub fn copies(&self) -> Vec<PathBuf> {
        fn collect(folder: &Path, copies: &mut Vec<PathBuf>) {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    collect(&path, copies);
                } else if path.to_string_lossy().contains("(conflict ") {
                    copies.push(path);
                }
            }
        }
        let mut copies = Vec::new();
        collect(&self.workspace, &mut copies);
        collect(&self.mount, &mut copies);
        copies
    }

    /// The text of the only conflict copy.
    pub fn only_copy(&self) -> String {
        let copies = self.copies();
        assert_eq!(copies.len(), 1, "{copies:?}");
        fs::read_to_string(&copies[0]).unwrap()
    }

    pub fn start(&self) -> App {
        let mut app = self.start_undrawn();
        app.until_drawn();
        app
    }

    /// Start Sinota without waiting for the workspace to be shown.
    pub fn start_undrawn(&self) -> App {
        fs::write(
            self.root.join("config/sinota/config.toml"),
            format!(
                "[locale]\nlanguage = \"{}\"\n[git]\nenabled = {}\n\
                 [editor]\nauto_save_idle_seconds = {}\n\
                 [visual.inline_images]\nenabled = false\n",
                self.language, self.git, self.autosave_seconds
            ),
        )
        .unwrap();
        fs::write(
            self.root.join("config/sinota/workspaces.toml"),
            format!(
                "version = 1\nlast_opened = '{}'\nrecent = []\n",
                self.workspace.display()
            ),
        )
        .unwrap();
        App::start(&self.root)
    }
}

fn size(rows: u16) -> PtySize {
    PtySize {
        rows,
        cols: COLUMNS,
        pixel_width: 0,
        pixel_height: 0,
    }
}

pub struct App {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
    output: Receiver<Vec<u8>>,
    screen: Screen,
}

impl App {
    fn start(root: &Path) -> Self {
        let pair = native_pty_system().openpty(size(ROWS)).expect("open PTY");
        let mut command = CommandBuilder::new(env!("CARGO_BIN_EXE_sinota"));
        command.cwd(root);
        command.env_clear();
        let [home, config, state] = if cfg!(windows) {
            ["USERPROFILE", "APPDATA", "LOCALAPPDATA"]
        } else {
            ["HOME", "XDG_CONFIG_HOME", "XDG_STATE_HOME"]
        };
        command.env(home, root.join("home"));
        command.env(config, root.join("config"));
        command.env(state, root.join("state"));
        command.env("PATH", std::env::var_os("PATH").unwrap_or_default());
        if cfg!(windows) {
            // Parts of the system do not work without these.
            for name in ["SystemRoot", "SystemDrive", "TEMP", "TMP"] {
                command.env(name, std::env::var_os(name).unwrap_or_default());
            }
        }
        command.env("TERM", "xterm-256color");
        command.env("LANG", "C.UTF-8");
        command.env("TZ", "UTC");
        let child = pair.slave.spawn_command(command).expect("start Sinota");
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader().unwrap();
        let (sender, output) = channel();
        std::thread::spawn(move || {
            let mut chunk = [0_u8; 4096];
            while let Ok(count @ 1..) = reader.read(&mut chunk) {
                if sender.send(chunk[..count].to_vec()).is_err() {
                    break;
                }
            }
        });
        App {
            writer: pair.master.take_writer().unwrap(),
            master: pair.master,
            child,
            output,
            screen: Screen::new(ROWS, COLUMNS),
        }
    }

    /// Wait for a whole frame with a workspace. The status bar is drawn last.
    pub fn until_drawn(&mut self) {
        self.until_shown("Sinota v");
    }

    /// Change the height of the terminal. Sinota draws everything anew.
    pub fn resize(&mut self, rows: u16) {
        self.wait(Duration::from_millis(200));
        self.screen = Screen::new(rows, COLUMNS);
        self.master.resize(size(rows)).unwrap();
        self.until_drawn();
    }

    fn feed(&mut self, bytes: &[u8]) {
        self.screen.feed(bytes);
        // The console of Windows does nothing before it has the answer.
        if cfg!(windows) && self.screen.take_cursor_query() {
            self.send(b"\x1b[1;1R");
        }
    }

    /// Read output for `duration`. To be used directly only before something
    /// which must not have happened is checked.
    pub fn wait(&mut self, duration: Duration) {
        let end = Instant::now() + duration;
        loop {
            match self
                .output
                .recv_timeout(end.saturating_duration_since(Instant::now()))
            {
                Ok(bytes) => self.feed(&bytes),
                Err(RecvTimeoutError::Timeout) => return,
                Err(RecvTimeoutError::Disconnected) => panic!(
                    "Sinota has ended; the screen shows:\n{}",
                    self.screen.text()
                ),
            }
        }
    }

    pub fn until(&mut self, what: &str, happened: impl Fn(&Self) -> bool) {
        let end = Instant::now() + DEADLINE;
        while !happened(self) {
            assert!(
                Instant::now() < end,
                "waited in vain for {what}; the screen shows:\n{}",
                self.screen.text()
            );
            self.wait(POLL);
        }
    }

    pub fn until_file(&mut self, path: &Path, happened: impl Fn(&str) -> bool) {
        let what = format!("the content of {}", path.display());
        self.until(&what, |_| {
            fs::read_to_string(path).is_ok_and(|text| happened(&text))
        });
    }

    pub fn until_shown(&mut self, text: &str) {
        self.until(text, |app| app.shows(text));
    }

    pub fn until_alert(&mut self, text: &str) {
        self.until(&format!("an alert with {text}"), |app| {
            app.alert().contains(text)
        });
    }

    pub fn shows(&self, text: &str) -> bool {
        self.screen.text().contains(text)
    }

    /// The text of the alert box, or nothing.
    pub fn alert(&self) -> String {
        self.screen.alert().unwrap_or_default()
    }

    /// Whether the alert names `path`, which may be split over several lines.
    pub fn alert_names(&self, path: &Path) -> bool {
        let joined = |text: &str| text.split_whitespace().collect::<String>();
        joined(&self.alert()).contains(&joined(&path.to_string_lossy()))
    }

    /// Wait for a dialog with `text`, which may be split over several lines.
    pub fn until_dialog(&mut self, text: &str) {
        let joined = |text: &str| -> String {
            let borders = |character: char| character == '│' || character.is_whitespace();
            text.split(borders).collect()
        };
        self.until(&format!("a dialog with {text}"), |app| {
            app.shows("╭") && joined(&app.screen.text()).contains(&joined(text))
        });
    }

    /// Close a dialog with round corners.
    pub fn close_dialog(&mut self) {
        self.send(b"\x1b");
        self.until("the closed dialog", |app| !app.shows("╭"));
    }

    pub fn dismiss_alert(&mut self) {
        self.send(b"\x0ba");
    }

    pub fn send(&mut self, input: &[u8]) {
        self.writer.write_all(input).unwrap();
        self.writer.flush().unwrap();
    }

    /// Search for `query` in Quick Open until it shows what is expected, and
    /// leave it open. It does not show what is loaded after the last key.
    fn search(&mut self, query: &str, found: impl Fn(&Self) -> bool) {
        let end = Instant::now() + DEADLINE;
        loop {
            // Only dialogs have round corners.
            self.send(b"\x10");
            self.until_shown("╭");
            self.send(query.as_bytes());
            let retry = Instant::now() + Duration::from_secs(1);
            while Instant::now() < retry {
                if found(self) {
                    return;
                }
                self.wait(POLL);
            }
            assert!(
                Instant::now() < end,
                "searched in vain for {query}; the screen shows:\n{}",
                self.screen.text()
            );
            self.close_dialog();
        }
    }

    /// Wait until a page with `text` in a block is loaded, without opening it.
    pub fn until_loaded(&mut self, text: &str) {
        // The search field shows the text, too.
        self.search(text, |app| {
            app.shows("BLOCKS (") && app.screen.text().matches(text).count() > 1
        });
        self.close_dialog();
    }

    /// Open the page `name` with Quick Open. It must be the best match.
    pub fn open(&mut self, name: &str) {
        self.search(name, |app| app.shows(&format!(" {name}  [")));
        self.send(b"\r");
        self.until("the opened page", |app| {
            let text = app.screen.text();
            !text.contains('╭')
                && text
                    .lines()
                    .last()
                    .is_some_and(|status| status.trim_start().starts_with(name))
        });
    }

    /// Edit the first block of a page which was opened outside edit mode.
    pub fn edit(&mut self, text: &str) {
        self.send(b"\r");
        self.type_text(text);
    }

    /// Type a text without spaces and wait until the page shows it.
    pub fn type_text(&mut self, text: &str) {
        self.send(text.as_bytes());
        self.until_shown(text);
    }

    pub fn quit(mut self) {
        self.send(b"\x11");
        let end = Instant::now() + DEADLINE;
        let status = loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                break status;
            }
            assert!(
                Instant::now() < end,
                "Sinota does not end; the screen shows:\n{}",
                self.screen.text()
            );
            // The output ends a moment before the program.
            match self.output.recv_timeout(POLL) {
                Ok(bytes) => self.feed(&bytes),
                Err(_) => std::thread::sleep(POLL),
            }
        };
        assert!(
            status.success(),
            "Sinota ended with {status:?}; the screen shows:\n{}",
            self.screen.text()
        );
    }

    /// `kill -9`. The method of the child sends SIGHUP first, which a program
    /// can handle.
    pub fn kill(mut self) {
        let id = self.child.process_id().unwrap().to_string();
        let killed = std::process::Command::new("kill")
            .args(["-9", &id])
            .status()
            .expect("run kill");
        assert!(killed.success());
        self.child.wait().unwrap();
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
