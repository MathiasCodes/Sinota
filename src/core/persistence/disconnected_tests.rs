use std::fs;

use super::*;

fn path(text: &str, existing: usize) -> ResolvedPath {
    ResolvedPath {
        path: PathBuf::from(text),
        existing,
    }
}

#[test]
fn missing_components_match_in_any_case_where_the_file_system_does() {
    // "/" and "base" exist.
    let folder = path("/base/drive", 2);

    assert!(path("/base/Drive/sub", 2).lies_in(&folder, true));
    assert!(!path("/base/Drive/sub", 2).lies_in(&folder, false));
    assert!(path("/base/drive/sub", 2).lies_in(&folder, false));
    // Existing components have their real case.
    assert!(!path("/Base/drive", 3).lies_in(&path("/base/drive", 3), true));
    assert!(!path("/base/drive2", 2).lies_in(&folder, true));
    assert!(!path("/base", 2).lies_in(&folder, true));
}

#[test]
fn only_the_folder_itself_is_the_same() {
    let folder = path("/base/drive", 2);

    assert!(path("/base/Drive", 2).is_same(&folder, true));
    assert!(!path("/base/drive/sub", 2).is_same(&folder, true));
}

#[test]
fn the_workspace_path_is_accepted_if_a_drive_holds_another_folder_there() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("ws");
    fs::create_dir_all(workspace.join("pages")).unwrap();
    fs::write(workspace.join("pages/Page.md"), "- text\n").unwrap();
    let config = crate::core::config::AppConfig::default();
    let mut document = super::super::load_document(&workspace, &config).unwrap();
    // Whatever the temporary directory lies on.
    document
        .loaded_workspace
        .as_mut()
        .unwrap()
        .mount_points
        .clear();
    fs::rename(&workspace, root.path().join("away")).unwrap();
    fs::create_dir_all(workspace.join("pages")).unwrap();
    // Another folder is only recognised where folders have an identity.
    if !is_workspace_disconnected(&document, &workspace, &config.persistence) {
        return;
    }
    let around = |target: &Path, on_drive: bool| {
        folder_around(&document, &workspace, &config.persistence, target, |_| {
            on_drive
        })
    };

    assert_eq!(around(&workspace, true), None);
    assert_eq!(around(&workspace, false), Some(workspace.clone()));
    assert_eq!(
        around(&workspace.join("sub"), true),
        Some(workspace.clone())
    );
    // Without its directories, it is a folder left behind.
    fs::remove_dir(workspace.join("pages")).unwrap();
    assert_eq!(around(&workspace, true), Some(workspace.clone()));
}
