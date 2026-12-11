use std::io;

use crate::core::workspace_format::{
    MarkerState, check_marker, classify_marker, classify_marker_text, ensure_marker_with,
    marker_path,
};

fn is_unreadable(state: &MarkerState) -> bool {
    matches!(state, MarkerState::Unreadable(_))
}

#[test]
fn classifies_marker_text() {
    assert_eq!(
        classify_marker_text("format_version = 1\n"),
        MarkerState::Supported
    );
    assert_eq!(
        classify_marker_text("format_version = 1\nother = \"x\"\n"),
        MarkerState::Supported
    );
    assert_eq!(
        classify_marker_text("format_version = 2\n"),
        MarkerState::Newer(2)
    );
    assert!(is_unreadable(&classify_marker_text("format_version = 0\n")));
    assert!(is_unreadable(&classify_marker_text(
        "format_version = -3\n"
    )));
    assert!(is_unreadable(&classify_marker_text(
        "format_version = \"1\"\n"
    )));
    assert!(is_unreadable(&classify_marker_text("other = 1\n")));
    assert!(is_unreadable(&classify_marker_text("format_version = [")));
}

#[test]
fn classifies_marker_files() {
    let workspace = tempfile::tempdir().unwrap();
    assert_eq!(classify_marker(workspace.path()), MarkerState::Missing);

    std::fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    std::fs::write(marker_path(workspace.path()), "format_version = 1\n").unwrap();
    assert_eq!(classify_marker(workspace.path()), MarkerState::Supported);

    // Not UTF-8: unreadable, not missing.
    std::fs::write(marker_path(workspace.path()), [0xff, 0xfe, 0x00]).unwrap();
    assert!(is_unreadable(&classify_marker(workspace.path())));

    // A directory in place of the file cannot be read.
    std::fs::remove_file(marker_path(workspace.path())).unwrap();
    std::fs::create_dir(marker_path(workspace.path())).unwrap();
    assert!(is_unreadable(&classify_marker(workspace.path())));
    assert!(check_marker(workspace.path()).is_some());
}

#[test]
fn refusal_message_names_path_value_and_supported_version() {
    let workspace = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    std::fs::write(marker_path(workspace.path()), "format_version = 7\n").unwrap();

    let message = check_marker(workspace.path()).unwrap().message();
    assert!(message.contains(&workspace.path().display().to_string()));
    assert!(message.contains('7'));
    assert!(message.contains('1'));

    std::fs::write(marker_path(workspace.path()), "format_version = [").unwrap();
    let message = check_marker(workspace.path()).unwrap().message();
    assert!(message.contains(&workspace.path().display().to_string()));
    assert!(message.contains("invalid TOML"));
}

#[test]
fn missing_marker_is_written_and_existing_is_never_rewritten() {
    let workspace = tempfile::tempdir().unwrap();
    let page = workspace.path().join("pages").join("a.md");
    std::fs::create_dir_all(page.parent().unwrap()).unwrap();
    std::fs::write(&page, "- keep\n").unwrap();

    crate::core::workspace_format::ensure_marker_after_startup_git(workspace.path()).unwrap();
    assert_eq!(
        std::fs::read_to_string(marker_path(workspace.path())).unwrap(),
        "format_version = 1\n"
    );
    assert_eq!(std::fs::read(&page).unwrap(), b"- keep\n");

    let custom = "format_version = 1\n# mine\n";
    std::fs::write(marker_path(workspace.path()), custom).unwrap();
    crate::core::workspace_format::ensure_marker_after_startup_git(workspace.path()).unwrap();
    assert_eq!(
        std::fs::read_to_string(marker_path(workspace.path())).unwrap(),
        custom
    );
}

#[test]
fn newer_marker_after_git_is_refused_and_not_modified() {
    let workspace = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    std::fs::write(marker_path(workspace.path()), "format_version = 2\n").unwrap();

    let refusal = crate::core::workspace_format::ensure_marker_after_startup_git(workspace.path())
        .unwrap_err();
    assert_eq!(refusal.state(), &MarkerState::Newer(2));
    assert_eq!(
        std::fs::read_to_string(marker_path(workspace.path())).unwrap(),
        "format_version = 2\n"
    );
}

#[test]
fn failed_marker_write_does_not_refuse() {
    let workspace = tempfile::tempdir().unwrap();
    let result = ensure_marker_with(workspace.path(), |_, _| {
        Err(io::Error::new(io::ErrorKind::PermissionDenied, "denied"))
    });
    assert!(result.is_ok());
    assert!(!marker_path(workspace.path()).exists());
}
