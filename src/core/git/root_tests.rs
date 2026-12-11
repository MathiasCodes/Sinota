use std::fs;

use git2::Repository;
use tempfile::TempDir;

use super::repository::discover_participating_git_roots_from_mounts;
use crate::core::mounts::WorkspaceMount;

fn init_repo(path: &std::path::Path) {
    Repository::init(path).expect("failed to init test repo");
}

fn mount(alias: &str, path: &std::path::Path) -> WorkspaceMount {
    WorkspaceMount {
        alias: alias.to_string(),
        path: path.to_path_buf(),
    }
}

#[test]
fn test_discover_roots_local_only_repo() {
    let workspace = TempDir::new().unwrap();
    init_repo(workspace.path());

    let roots = discover_participating_git_roots_from_mounts(workspace.path(), &[]);

    assert_eq!(roots.len(), 1);
    assert_eq!(roots[0].alias, "local");
    assert_eq!(roots[0].content_root_path, workspace.path());
}

#[test]
fn test_discover_roots_mount_only_repo_with_non_git_workspace() {
    let workspace = TempDir::new().unwrap();
    let mount_repo = TempDir::new().unwrap();
    init_repo(mount_repo.path());

    let mounts = vec![mount("kb", mount_repo.path())];
    let roots = discover_participating_git_roots_from_mounts(workspace.path(), &mounts);

    assert_eq!(roots.len(), 1);
    assert_eq!(roots[0].alias, "kb");
    assert_eq!(roots[0].content_root_path, mount_repo.path());
}

#[test]
fn test_discover_roots_mixed_git_and_non_git_mounts() {
    let workspace = TempDir::new().unwrap();
    init_repo(workspace.path());
    let git_mount = TempDir::new().unwrap();
    let non_git_mount = TempDir::new().unwrap();
    init_repo(git_mount.path());

    let mounts = vec![
        mount("docs", non_git_mount.path()),
        mount("kb", git_mount.path()),
    ];
    let roots = discover_participating_git_roots_from_mounts(workspace.path(), &mounts);

    assert_eq!(roots.len(), 2);
    assert_eq!(roots[0].alias, "local");
    assert_eq!(roots[1].alias, "kb");
}

#[test]
fn test_discover_roots_deduplicates_same_repository_root() {
    let workspace = TempDir::new().unwrap();
    init_repo(workspace.path());

    let nested_mount_path = workspace.path().join("nested").join("content");
    fs::create_dir_all(&nested_mount_path).unwrap();

    let mounts = vec![mount("kb", &nested_mount_path)];
    let roots = discover_participating_git_roots_from_mounts(workspace.path(), &mounts);

    assert_eq!(roots.len(), 1);
    assert_eq!(roots[0].alias, "local");
}

#[test]
fn test_discover_roots_deterministic_order_local_then_mount_alias() {
    let workspace = TempDir::new().unwrap();
    init_repo(workspace.path());

    let z_mount = TempDir::new().unwrap();
    let a_mount = TempDir::new().unwrap();
    init_repo(z_mount.path());
    init_repo(a_mount.path());

    let mounts = vec![
        mount("zeta", z_mount.path()),
        mount("alpha", a_mount.path()),
    ];
    let roots = discover_participating_git_roots_from_mounts(workspace.path(), &mounts);

    let aliases: Vec<&str> = roots.iter().map(|root| root.alias.as_str()).collect();
    assert_eq!(aliases, vec!["local", "alpha", "zeta"]);
}

#[test]
fn test_discover_roots_does_not_mutate_mount_gitignore() {
    let workspace = TempDir::new().unwrap();
    init_repo(workspace.path());

    let mount_repo = TempDir::new().unwrap();
    init_repo(mount_repo.path());
    let mount_gitignore = mount_repo.path().join(".gitignore");
    fs::write(&mount_gitignore, "*.tmp\n").unwrap();
    let before = fs::read_to_string(&mount_gitignore).unwrap();

    let mounts = vec![mount("kb", mount_repo.path())];
    let _ = discover_participating_git_roots_from_mounts(workspace.path(), &mounts);

    let after = fs::read_to_string(&mount_gitignore).unwrap();
    assert_eq!(before, after);
}
