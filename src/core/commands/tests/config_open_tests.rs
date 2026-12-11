use super::super::*;
use crate::core::app_metadata::repository_file_url;
use crate::core::config::get_global_config_path;
use crate::core::env_test_support::EnvGuard;
use crate::core::index::LinkIndex;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

fn opener_ok(_: &Path) -> Result<(), std::io::Error> {
    Ok(())
}

fn opener_fail(_: &Path) -> Result<(), std::io::Error> {
    Err(std::io::Error::other("launcher failed"))
}

#[test]
fn open_config_file_creates_missing_file_and_succeeds() {
    let temp = tempfile::tempdir().unwrap();
    let config_home = temp.path().join("xdg");
    std::fs::create_dir_all(&config_home).unwrap();
    #[cfg(target_os = "windows")]
    let _env_guard = EnvGuard::set([
        ("XDG_CONFIG_HOME", config_home.as_os_str()),
        ("HOME", temp.path().as_os_str()),
        ("APPDATA", config_home.as_os_str()),
    ]);
    #[cfg(not(target_os = "windows"))]
    let _env_guard = EnvGuard::set([
        ("XDG_CONFIG_HOME", config_home.as_os_str()),
        ("HOME", temp.path().as_os_str()),
    ]);

    let config_path = get_global_config_path();
    assert!(!config_path.exists());

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.set_config_path_opener_for_test(opener_ok);

    let result = executor.execute(Command::OpenConfigFile);

    assert!(result.success);
    assert!(result.invalidations.invalidations.is_empty());
    assert!(config_path.exists());
    let contents = std::fs::read_to_string(&config_path).expect("config file should be readable");
    assert_eq!(
        contents,
        format!(
            "# Sinota global configuration\n# Example config:\n# {}\n",
            repository_file_url("config.example.toml")
        )
    );
    assert!(executor.status_alert().is_none());
}

#[test]
fn open_config_file_failure_sets_persistent_error_alert() {
    let temp = tempfile::tempdir().unwrap();
    let config_home = temp.path().join("xdg");
    std::fs::create_dir_all(&config_home).unwrap();
    #[cfg(target_os = "windows")]
    let _env_guard = EnvGuard::set([
        ("XDG_CONFIG_HOME", config_home.as_os_str()),
        ("HOME", temp.path().as_os_str()),
        ("APPDATA", config_home.as_os_str()),
    ]);
    #[cfg(not(target_os = "windows"))]
    let _env_guard = EnvGuard::set([
        ("XDG_CONFIG_HOME", config_home.as_os_str()),
        ("HOME", temp.path().as_os_str()),
    ]);

    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
    executor.set_config_path_opener_for_test(opener_fail);

    let result = executor.execute(Command::OpenConfigFile);

    assert!(result.success);
    assert!(
        result
            .invalidations
            .invalidations
            .iter()
            .any(|invalidation| matches!(invalidation, Invalidation::Layout))
    );

    let alert = executor.status_alert().expect("error alert should be set");
    assert_eq!(alert.level, StatusAlertLevel::Error);
    assert!(alert.message.contains("config"));
}

#[cfg(target_os = "linux")]
#[test]
fn linux_config_launch_attempts_are_stable() {
    let path = Path::new("/tmp/config.toml");
    let attempts = CommandExecutor::collect_linux_path_launch_attempts(path);
    let signatures: Vec<_> = attempts
        .into_iter()
        .map(|attempt| (attempt.program, attempt.args))
        .collect();

    assert_eq!(
        signatures,
        vec![
            (
                "gio".to_string(),
                vec!["open".to_string(), "/tmp/config.toml".to_string()]
            ),
            ("xdg-open".to_string(), vec!["/tmp/config.toml".to_string()]),
        ]
    );
}
