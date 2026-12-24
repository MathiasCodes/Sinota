use super::{CommandExecutor, CommandResult, EditorMode, InvalidationSet};
use crate::core::logging::LogLevel;
use crate::log_event;
use std::io;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// How long a launcher for a non-web scheme may take to report its result
/// before it counts as successful (spec 65 §2.3 step 3).
const OTHER_SCHEME_LAUNCH_WAIT: Duration = Duration::from_secs(1);
/// Poll interval while waiting for a non-web launcher to exit.
const OTHER_SCHEME_LAUNCH_POLL: Duration = Duration::from_millis(20);

/// Scheme kind of a URI handed to the operating system. It decides which
/// launchers are tried and how their success is checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UrlSchemeKind {
    /// `http` or `https` (case-insensitive): opened in a web browser.
    Web,
    /// Every other scheme: opened by the application registered for it.
    Other,
}

impl UrlSchemeKind {
    pub(crate) fn of(url: &str) -> Self {
        match url.split_once(':') {
            Some((scheme, _))
                if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") =>
            {
                Self::Web
            }
            _ => Self::Other,
        }
    }

    /// The `$BROWSER` launcher to try first, if any. `$BROWSER` opens a web
    /// browser, so it is used for web URIs only.
    pub(crate) fn browser_launcher(self, browser: Option<String>) -> Option<String> {
        match self {
            Self::Web => browser,
            Self::Other => None,
        }
    }

    /// How long to wait for the launcher's exit status. `None` is the
    /// immediate, non-blocking check of web URIs.
    pub(crate) fn launch_wait(self) -> Option<Duration> {
        match self {
            Self::Web => None,
            Self::Other => Some(OTHER_SCHEME_LAUNCH_WAIT),
        }
    }
}

#[cfg(target_os = "linux")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UrlLaunchAttempt {
    pub(crate) program: String,
    pub(crate) args: Vec<String>,
}

#[cfg(target_os = "linux")]
impl UrlLaunchAttempt {
    fn new(program: String, args: Vec<String>) -> Self {
        Self { program, args }
    }
}

/// NUL-terminated UTF-16 arguments for `ShellExecuteW`.
#[cfg(target_os = "windows")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShellExecuteParams {
    pub(crate) operation: Vec<u16>,
    pub(crate) file: Vec<u16>,
}

#[cfg(target_os = "windows")]
impl ShellExecuteParams {
    pub(crate) fn for_url(url: &str) -> Self {
        Self {
            operation: to_wide_nul("open"),
            file: to_wide_nul(url),
        }
    }
}

#[cfg(target_os = "windows")]
fn to_wide_nul(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// URI handed to the launchers: every space becomes `%20` and every tab
/// `%09`; no other character changes (spec 65 §2.3 step 3b).
pub(crate) fn encode_launch_uri(url: &str) -> String {
    let mut encoded = String::with_capacity(url.len());
    for ch in url.chars() {
        match ch {
            ' ' => encoded.push_str("%20"),
            '\t' => encoded.push_str("%09"),
            _ => encoded.push(ch),
        }
    }
    encoded
}

impl CommandExecutor {
    pub(super) fn execute_follow_link_in_reference_pane(&mut self) -> CommandResult {
        if !matches!(self.editor_mode, EditorMode::Edit { .. }) {
            return CommandResult::failure();
        }
        self.execute_actionable_target_in_reference_pane()
    }

    /// Starts one launcher and waits up to `wait` for its exit status
    /// ([`UrlSchemeKind::launch_wait`]). A launcher still running afterwards
    /// counts as successful and is reaped in the background.
    pub(super) fn spawn_launch(
        program: &str,
        args: &[String],
        wait: Option<Duration>,
    ) -> Result<(), io::Error> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;

        let deadline = wait.map(|wait| Instant::now() + wait);

        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(Some(status)) => {
                    return Err(io::Error::other(format!(
                        "{} exited with status {}",
                        program, status
                    )));
                }
                Ok(None) => {
                    let now = Instant::now();
                    match deadline {
                        Some(deadline) if now < deadline => {
                            std::thread::sleep(OTHER_SCHEME_LAUNCH_POLL.min(deadline - now));
                        }
                        _ => {
                            Self::reap_in_background(child);
                            return Ok(());
                        }
                    }
                }
                Err(err) => return Err(err),
            }
        }
    }

    fn reap_in_background(mut child: Child) {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }

    pub(super) fn execute_follow_link(&mut self) -> CommandResult {
        if !matches!(self.editor_mode, EditorMode::Edit { .. }) {
            return CommandResult::failure();
        }
        self.execute_actionable_target_active()
    }

    pub(super) fn execute_open_first_link(&mut self) -> CommandResult {
        self.execute_open_link_at_index(0)
    }

    pub(super) fn execute_open_link_at_index(&mut self, index: usize) -> CommandResult {
        use crate::core::format::find_links_in_block;

        if !matches!(self.editor_mode, EditorMode::Select { .. }) {
            return CommandResult::failure();
        }

        let Some(text) = self.select_mode_link_scope_text() else {
            return CommandResult::failure();
        };
        let Some(source_block_id) = self.active_block_id() else {
            return CommandResult::failure();
        };

        let links = find_links_in_block(&text, &self.link_schemes);
        let link_target = match links.get(index) {
            Some(target) => target.clone(),
            None => return CommandResult::success(InvalidationSet::new()),
        };

        let outcome = self.resolve_link_target(link_target, source_block_id);
        self.execute_actionable_target_outcome(outcome, false)
    }

    pub(super) fn handle_http_link_open_result(
        &mut self,
        url: &str,
        open_result: Result<(), io::Error>,
    ) -> CommandResult {
        if let Err(e) = open_result {
            log_event!(
                LogLevel::Warn,
                "URL_OPEN_FAILED",
                "url" => url,
                "error" => format!("{}", e)
            );
            self.set_status_error("Failed to open URL".to_string());
            let mut invalidations = InvalidationSet::new();
            invalidations.add_layout();
            return CommandResult::success(invalidations);
        }

        CommandResult::success(InvalidationSet::new())
    }

    pub(super) fn open_url_in_browser(url: &str) -> Result<(), io::Error> {
        // Encoded once here, so every launcher sees the same URI (spec 65
        // §2.3 step 3b).
        let encoded = encode_launch_uri(url);
        let url = encoded.as_str();
        #[cfg(test)]
        launched_urls::record(url);
        // Tests must never reach the operating system launcher.
        if cfg!(test) {
            return Ok(());
        }

        let kind = UrlSchemeKind::of(url);
        let wait = kind.launch_wait();
        let browser = std::env::var_os("BROWSER").map(|value| value.to_string_lossy().into_owned());

        #[cfg(target_os = "linux")]
        {
            let attempts =
                Self::collect_linux_launch_attempts(url, browser, Self::is_wsl_environment());
            Self::run_url_launch_attempts(&attempts, wait)
        }

        #[cfg(target_os = "macos")]
        {
            if let Some(browser_cmd) = kind.browser_launcher(browser)
                && Self::spawn_launch(&browser_cmd, &[url.to_string()], wait).is_ok()
            {
                return Ok(());
            }

            Self::spawn_launch("open", &[url.to_string()], wait)
        }

        #[cfg(target_os = "windows")]
        {
            // Other schemes go straight to ShellExecuteW; its result decides.
            if let Some(browser_cmd) = kind.browser_launcher(browser)
                && Self::spawn_launch(&browser_cmd, &[url.to_string()], wait).is_ok()
            {
                return Ok(());
            }

            Self::shell_execute_open(url)
        }

        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "Platform not supported for opening URLs",
            ))
        }
    }

    #[cfg(target_os = "linux")]
    fn is_wsl_environment() -> bool {
        if std::env::var_os("WSL_DISTRO_NAME").is_some()
            || std::env::var_os("WSL_INTEROP").is_some()
        {
            return true;
        }
        std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .map(|release| release.to_ascii_lowercase().contains("microsoft"))
            .unwrap_or(false)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn collect_linux_launch_attempts(
        url: &str,
        browser: Option<String>,
        is_wsl: bool,
    ) -> Vec<UrlLaunchAttempt> {
        let kind = UrlSchemeKind::of(url);
        let mut attempts = Vec::new();
        if let Some(browser_cmd) = kind.browser_launcher(browser) {
            attempts.push(UrlLaunchAttempt::new(browser_cmd, vec![url.to_string()]));
        }
        if is_wsl {
            // First try commands that might be on PATH
            attempts.push(UrlLaunchAttempt::new(
                "wslview".to_string(),
                vec![url.to_string()],
            ));
            // cmd.exe is deliberately not used: it treats `&`, `|`, `<`, `>`
            // and `^` in the URL as command syntax.
            attempts.push(UrlLaunchAttempt::new(
                "powershell.exe".to_string(),
                Self::powershell_start_process_args(url),
            ));
            // Fallback: full path for WSL distros without Windows paths on PATH
            attempts.push(UrlLaunchAttempt::new(
                "/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe".to_string(),
                Self::powershell_start_process_args(url),
            ));
        }
        let gio =
            UrlLaunchAttempt::new("gio".to_string(), vec!["open".to_string(), url.to_string()]);
        let xdg_open = UrlLaunchAttempt::new("xdg-open".to_string(), vec![url.to_string()]);
        match kind {
            UrlSchemeKind::Web => {
                attempts.push(UrlLaunchAttempt::new(
                    "sensible-browser".to_string(),
                    vec![url.to_string()],
                ));
                attempts.push(gio);
                attempts.push(xdg_open);
            }
            // sensible-browser opens a web browser, not the scheme's handler.
            UrlSchemeKind::Other => {
                attempts.push(xdg_open);
                attempts.push(gio);
            }
        }
        attempts
    }

    /// Arguments for `powershell.exe` that open `url` via `Start-Process`.
    /// The URL is one single-quoted literal. Every character PowerShell
    /// accepts as a single quote (`'`, U+2018, U+2019, U+201A, U+201B) is
    /// doubled with itself, so no URL character can end the literal.
    #[cfg(target_os = "linux")]
    fn powershell_start_process_args(url: &str) -> Vec<String> {
        let mut escaped = String::with_capacity(url.len() + 2);
        for ch in url.chars() {
            if matches!(ch, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
                escaped.push(ch);
            }
            escaped.push(ch);
        }
        vec![
            "-NoProfile".to_string(),
            "-Command".to_string(),
            format!("Start-Process '{}'", escaped),
        ]
    }

    /// Opens `url` with the Windows shell (`ShellExecuteW`, verb `open`).
    /// No command interpreter is involved, so the URL is passed verbatim.
    #[cfg(target_os = "windows")]
    fn shell_execute_open(url: &str) -> Result<(), io::Error> {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let params = ShellExecuteParams::for_url(url);
        // SAFETY: both string pointers reference NUL-terminated UTF-16
        // buffers owned by `params`, which outlives the call; null is
        // permitted for the window handle, parameters and directory.
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                params.operation.as_ptr(),
                params.file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        // ShellExecuteW returns a value greater than 32 on success.
        let code = result as isize;
        if code > 32 {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "ShellExecuteW failed with code {}",
                code
            )))
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn run_url_launch_attempts(
        attempts: &[UrlLaunchAttempt],
        wait: Option<Duration>,
    ) -> Result<(), io::Error> {
        let mut last_err: Option<io::Error> = None;

        for attempt in attempts {
            match Self::spawn_launch(&attempt.program, &attempt.args, wait) {
                Ok(()) => return Ok(()),
                Err(err) => {
                    last_err = Some(err);
                }
            }
        }

        Err(last_err.unwrap_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "No browser launcher found")
        }))
    }
}

/// Test-only record of the URIs handed to `open_url_in_browser` on the
/// current thread, so tests can assert the exact launched target.
#[cfg(test)]
pub(crate) mod launched_urls {
    use std::cell::RefCell;

    thread_local! {
        static LAUNCHED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    pub(super) fn record(url: &str) {
        LAUNCHED.with(|launched| launched.borrow_mut().push(url.to_string()));
    }

    /// Return and clear the URIs launched on this thread so far.
    pub(crate) fn take() -> Vec<String> {
        LAUNCHED.with(|launched| std::mem::take(&mut *launched.borrow_mut()))
    }
}
