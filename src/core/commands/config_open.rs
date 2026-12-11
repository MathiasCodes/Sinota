use super::{CommandExecutor, CommandResult, InvalidationSet};
use crate::core::app_metadata::repository_file_url;
use crate::core::config::get_global_config_path;
use crate::core::logging::LogLevel;
use crate::log_event;
use rust_i18n::t;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

#[cfg(target_os = "linux")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PathLaunchAttempt {
    pub(crate) program: String,
    pub(crate) args: Vec<String>,
}

#[cfg(target_os = "linux")]
impl PathLaunchAttempt {
    fn new(program: &str, args: Vec<String>) -> Self {
        Self {
            program: program.to_string(),
            args,
        }
    }
}

impl CommandExecutor {
    pub(super) fn execute_open_config_file(&mut self) -> CommandResult {
        let path = get_global_config_path();
        let result =
            Self::ensure_config_file_exists(&path).and_then(|_| (self.config_path_opener)(&path));
        self.handle_open_config_file_result(&path, result)
    }

    pub(super) fn handle_open_config_file_result(
        &mut self,
        path: &Path,
        open_result: Result<(), io::Error>,
    ) -> CommandResult {
        if let Err(error) = open_result {
            log_event!(
                LogLevel::Warn,
                "CONFIG_OPEN_FAILED",
                "path" => path.display().to_string(),
                "error" => error.to_string()
            );
            self.set_status_error(
                t!(
                    "config.alert.open_failed",
                    path = path.display().to_string()
                )
                .to_string(),
            );
            let mut invalidations = InvalidationSet::new();
            invalidations.add_layout();
            return CommandResult::success(invalidations);
        }

        CommandResult::success(InvalidationSet::new())
    }

    pub(super) fn ensure_config_file_exists(path: &Path) -> Result<(), io::Error> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if !path.exists() {
            std::fs::write(path, default_config_file_stub())?;
        }
        Ok(())
    }

    pub(super) fn open_path_with_system_editor(path: &Path) -> Result<(), io::Error> {
        #[cfg(target_os = "linux")]
        {
            let attempts = Self::collect_linux_path_launch_attempts(path);
            Self::run_path_launch_attempts(&attempts)
        }

        #[cfg(target_os = "windows")]
        {
            let system_open_result = Command::new("cmd.exe")
                .args(["/C", "start", ""])
                .arg(path)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .and_then(|status| {
                    if status.success() {
                        Ok(())
                    } else {
                        Err(io::Error::other(format!(
                            "cmd /C start exited with status {}",
                            status
                        )))
                    }
                });
            if system_open_result.is_ok() {
                return system_open_result;
            }

            Command::new("notepad.exe")
                .arg(path)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map(|_| ())
        }

        #[cfg(target_os = "macos")]
        {
            return Command::new("open")
                .arg(path)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map(|_| ());
        }

        #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
        {
            let _ = path;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Platform not supported for opening config files",
            ))
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn collect_linux_path_launch_attempts(path: &Path) -> Vec<PathLaunchAttempt> {
        let display_path = path.display().to_string();
        vec![
            PathLaunchAttempt::new("gio", vec!["open".to_string(), display_path.clone()]),
            PathLaunchAttempt::new("xdg-open", vec![display_path]),
        ]
    }

    #[cfg(target_os = "linux")]
    pub(super) fn run_path_launch_attempts(
        attempts: &[PathLaunchAttempt],
    ) -> Result<(), io::Error> {
        let mut last_err: Option<io::Error> = None;

        for attempt in attempts {
            match Command::new(&attempt.program)
                .args(&attempt.args)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(_) => return Ok(()),
                Err(error) => last_err = Some(error),
            }
        }

        Err(last_err.unwrap_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "No config-file launcher found")
        }))
    }
}

fn default_config_file_stub() -> String {
    let example_url = repository_file_url("config.example.toml");
    format!("# Sinota global configuration\n# Example config:\n# {example_url}\n")
}
