use std::fs;
use std::path::{Path, PathBuf};

use super::super::*;
use super::SwitchContext;
use crate::core::document::PageKey;
use crate::core::persistence::{NotedMountPoint, is_workspace_disconnected, load_document};
use crate::core::workspace_format::snapshot_tree;

/// The workspace `ws` with a local page and the mount `drive`, loaded.
struct Fixture {
    _root: tempfile::TempDir,
    base: PathBuf,
    workspace: PathBuf,
    drive: PathBuf,
    context: SwitchContext,
}

impl Fixture {
    fn new(drive_files: &[&str]) -> Self {
        let root = tempfile::tempdir().unwrap();
        // Mount paths are compared as resolved.
        let base = fs::canonicalize(root.path()).unwrap();
        let workspace = base.join("ws");
        let drive = base.join("drive");
        fs::create_dir_all(workspace.join(".sinota")).unwrap();
        fs::create_dir_all(workspace.join("pages")).unwrap();
        fs::create_dir_all(&drive).unwrap();
        fs::write(
            workspace.join(".sinota/mounts.toml"),
            "[mounts.kb]\npath = \"../drive\"\n",
        )
        .unwrap();
        fs::write(workspace.join("pages/Local.md"), "- local\n").unwrap();
        for name in drive_files {
            fs::write(drive.join(name), "- other\n").unwrap();
        }
        let mut context = SwitchContext::new(&workspace, AppConfig::default());
        context.executor.document = load_document(&workspace, &context.config).unwrap();
        Self {
            _root: root,
            base,
            workspace,
            drive,
            context,
        }
    }

    fn disconnect_drive(&self, leave_empty: bool) {
        fs::remove_file(self.drive.join("Other.md")).unwrap();
        if !leave_empty {
            fs::remove_dir(&self.drive).unwrap();
        }
    }

    fn disconnect_workspace(&self) {
        fs::rename(&self.workspace, self.base.join("away")).unwrap();
        fs::create_dir(&self.workspace).unwrap();
    }

    fn assert_refused(&mut self, target: &Path, folder: &Path) {
        let before = snapshot_tree(&self.base);
        self.context.workspace_switcher.open(Vec::new());

        self.context.switch_to(target);

        assert_eq!(snapshot_tree(&self.base), before, "{}", target.display());
        assert_eq!(self.context.workspace_dir, self.workspace);
        assert!(!self.context.workspace_state_path.exists());
        assert!(self.context.workspace_switcher.is_open());
        let error = self.context.workspace_switcher.error().expect("message");
        let folder = format!("\"{}\"", folder.display());
        assert!(error.contains(&folder), "{error}");
    }

    fn assert_switches(&mut self, target: &Path) {
        self.context.switch_to(target);

        assert_eq!(self.context.workspace_dir, target);
    }
}

#[test]
fn switch_into_a_disconnected_mount_is_refused() {
    for leave_empty in [true, false] {
        let mut fixture = Fixture::new(&["Other.md"]);
        fixture.disconnect_drive(leave_empty);
        let drive = fixture.drive.clone();

        fixture.assert_refused(&drive, &drive);
        fixture.assert_refused(&drive.join("sub"), &drive);
        assert_eq!(drive.exists(), leave_empty);
    }
}

#[cfg(unix)]
#[test]
fn switch_into_a_disconnected_mount_through_a_link_is_refused() {
    let mut fixture = Fixture::new(&["Other.md"]);
    fixture.disconnect_drive(false);
    // Outside the tree of the snapshot, which would follow it in a circle.
    let elsewhere = tempfile::tempdir().unwrap();
    let link = elsewhere.path().join("link");
    std::os::unix::fs::symlink(&fixture.base, &link).unwrap();
    let drive = fixture.drive.clone();

    fixture.assert_refused(&link.join("drive"), &drive);

    assert!(!drive.exists());
}

#[test]
fn switch_to_the_disconnected_workspace_is_refused_before_saving() {
    for dirty in [false, true] {
        let mut fixture = Fixture::new(&[]);
        fixture.disconnect_workspace();
        let key = PageKey::from_name("Local");
        if dirty {
            fixture.context.executor.document.mark_page_dirty(&key);
        }
        let workspace = fixture.workspace.clone();

        fixture.assert_refused(&workspace, &workspace);
        fixture.assert_refused(&workspace.join("sub"), &workspace);
        assert_eq!(
            fixture.context.executor.document.dirty_page_count(),
            usize::from(dirty)
        );
    }
}

/// Replace the noted mount points by one of `alias` on an ordinary folder,
/// which therefore is gone.
#[cfg(unix)]
fn note_gone(fixture: &mut Fixture, alias: Option<&str>, folder: PathBuf, mount_point: &Path) {
    let loaded = fixture.context.executor.document.loaded_workspace.as_mut();
    let mount_points = &mut loaded.unwrap().mount_points;
    mount_points.clear();
    mount_points.push(NotedMountPoint {
        alias: alias.map(str::to_string),
        folder,
        mount_point: mount_point.to_path_buf(),
    });
}

#[cfg(unix)]
#[test]
fn switch_below_a_gone_mount_point_is_refused() {
    let mut fixture = Fixture::new(&["Other.md"]);
    // It still holds files.
    let usb = fixture.base.join("usb");
    fs::create_dir_all(usb.join("other")).unwrap();
    fs::write(usb.join("other/left.md"), "- left\n").unwrap();
    let workspace = fixture.workspace.clone();
    note_gone(&mut fixture, None, usb.join("ws"), &usb);

    fixture.assert_refused(&usb.join("other"), &usb);
    fixture.assert_refused(&usb.join("new"), &usb);
    // The workspace is not below that mount point.
    assert_eq!(fixture.context.workspace_dir, workspace);
}

#[cfg(unix)]
#[test]
fn switch_to_a_noted_mount_is_refused_although_the_mounts_cannot_be_read() {
    let mut fixture = Fixture::new(&["Other.md"]);
    let usb = fixture.base.join("usb");
    fs::create_dir(&usb).unwrap();
    let folder = usb.join("notes");
    note_gone(&mut fixture, Some("kb"), folder.clone(), &usb);
    // The mount folder is missing, so the changed configuration cannot be loaded.
    fs::write(
        fixture.workspace.join(".sinota/mounts.toml"),
        "[mounts.kb]\npath = \"../usb/notes\"\n",
    )
    .unwrap();

    fixture.assert_refused(&folder, &folder);
    fixture.assert_refused(&folder.join("sub"), &folder);
}

#[test]
fn switch_to_a_workspace_path_which_holds_another_folder() {
    let mut fixture = Fixture::new(&[]);
    fixture.disconnect_workspace();
    fs::create_dir(fixture.workspace.join("pages")).unwrap();
    let workspace = fixture.workspace.clone();
    let config = fixture.context.config.persistence.clone();
    // Another folder is only recognised where folders have an identity.
    let other_folder =
        is_workspace_disconnected(&fixture.context.executor.document, &workspace, &config);
    let on_drive = NotedMountPoint::of(None, &workspace).is_some();

    if other_folder && !on_drive {
        fixture.assert_refused(&workspace, &workspace);
    } else {
        fixture.assert_switches(&workspace);
    }
}

#[test]
fn switch_to_a_connected_or_new_mount_or_another_folder_works() {
    for (files, below) in [(&["Other.md"][..], ""), (&["Other.md"], "sub"), (&[], "")] {
        let mut fixture = Fixture::new(files);
        let target = fixture.drive.join(below);

        fixture.assert_switches(&target);
    }
    let mut fixture = Fixture::new(&["Other.md"]);
    fixture.disconnect_drive(true);
    let other = fixture.base.join("other");

    fixture.assert_switches(&other);
}
