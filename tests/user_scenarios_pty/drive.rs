//! A drive which can be removed, made of mounts which only one test sees.

use std::fs;
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use crate::app::DEADLINE;

/// Set for a test which has been started again in namespaces of its own.
const PRIVATE_MOUNTS: &str = "SINOTA_TEST_PRIVATE_MOUNTS";

/// Run `scenario`, the body of the test with the full name `test`, where it may
/// mount drives: the test starts itself again in a user and a mount namespace
/// of its own. It is skipped if the system does not allow that.
pub fn with_drives(test: &str, scenario: impl FnOnce()) {
    if std::env::var_os(PRIVATE_MOUNTS).is_some() {
        return scenario();
    }
    if let Err(reason) = try_private_mount() {
        // Unlike the macros, this is shown for a test which passes, too.
        let message =
            format!("\nSKIPPED {test}: this system does not allow private mounts ({reason})\n");
        let _ = std::io::stderr().write_all(message.as_bytes());
        return;
    }
    let output = in_private_mounts()
        .arg(std::env::current_exe().unwrap())
        .args([test, "--exact", "--nocapture"])
        .env(PRIVATE_MOUNTS, "1")
        .output()
        .expect("start the test again");
    let shown = String::from_utf8_lossy(&output.stdout);
    // A wrong name would run no test and succeed.
    assert!(
        output.status.success() && shown.contains("1 passed"),
        "{shown}{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn in_private_mounts() -> Command {
    let mut command = Command::new("unshare");
    command.args(["--user", "--map-root-user", "--mount", "--"]);
    command
}

fn try_private_mount() -> Result<(), String> {
    let folder = tempfile::tempdir().unwrap();
    let output = in_private_mounts()
        .args(["mount", "-t", "tmpfs", "tmpfs"])
        .arg(folder.path())
        .output()
        .map_err(|error| format!("unshare: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

/// Two places at which a drive can be connected.
pub fn places(folder: &Path) -> [PathBuf; 2] {
    ["stick", "elsewhere"].map(|name| folder.join(name))
}

/// A file system of its own, as on a USB drive. Each time it is connected it is
/// a new one with the same files.
pub struct Drive {
    /// Where it is connected, or was the last time.
    pub place: PathBuf,
    /// Its files while it is disconnected.
    pub content: PathBuf,
    /// Where it is mounted while its files are copied.
    aside: PathBuf,
}

impl Drive {
    /// A disconnected drive, which keeps its files in `folder`.
    pub fn new(folder: &Path) -> Self {
        let drive = Drive {
            place: PathBuf::new(),
            content: folder.join("content"),
            aside: folder.join("aside"),
        };
        fs::create_dir_all(&drive.content).unwrap();
        fs::create_dir_all(&drive.aside).unwrap();
        drive
    }

    /// Mount the drive at `place`, where all its files appear at once.
    pub fn connect(&mut self, place: &Path) {
        self.place = place.to_path_buf();
        fs::create_dir_all(place).unwrap();
        run(Command::new("mount")
            .args(["-t", "tmpfs", "tmpfs"])
            .arg(&self.aside));
        copy_files(&self.content, &self.aside);
        self.move_mount(&self.aside, place);

        let device = |path: &Path| fs::metadata(path).unwrap().dev();
        assert_ne!(device(place), device(place.parent().unwrap()));
    }

    /// Unmount the drive. An empty folder is left behind, or what it held before
    /// the drive was connected.
    pub fn disconnect(&mut self) {
        // Nothing can be written to its path any more while it is copied.
        self.move_mount(&self.place, &self.aside);
        fs::remove_dir_all(&self.content).unwrap();
        fs::create_dir(&self.content).unwrap();
        copy_files(&self.aside, &self.content);

        // This ends the file system and with it the watches. It fails while a
        // file is open, which must only be so for a moment.
        let end = Instant::now() + DEADLINE;
        loop {
            let output = Command::new("umount").arg(&self.aside).output().unwrap();
            if output.status.success() {
                break;
            }
            assert!(Instant::now() < end, "umount: {output:?}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Do what a desktop does with a folder which it has created for a drive.
    pub fn remove_folder_left_behind(&self) {
        fs::remove_dir(&self.place).unwrap();
    }

    fn move_mount(&self, from: &Path, to: &Path) {
        run(Command::new("mount").arg("--move").arg(from).arg(to));
    }
}

impl Drop for Drive {
    /// The folders of the test can only be removed without a mount in them.
    fn drop(&mut self) {
        for folder in [&self.place, &self.aside] {
            let _ = Command::new("umount").arg("--lazy").arg(folder).output();
        }
    }
}

/// Copy all files with their times. Their owner may be unknown in the namespace.
fn copy_files(from: &Path, to: &Path) {
    run(Command::new("cp")
        .args(["-R", "--preserve=mode,timestamps"])
        .arg(from.join("."))
        .arg(to));
}

fn run(command: &mut Command) {
    let output = command.output().expect("start the command");
    assert!(output.status.success(), "{command:?}: {output:?}");
}
