//! A drive which can be removed, made of a virtual disk. It offers the same as
//! `drive.rs` on Linux.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::app::DEADLINE;

/// Allows the scenarios outside GitHub Actions. They need an elevated terminal.
const ALLOWED: &str = "SINOTA_TEST_DRIVES";

/// What Windows creates in the root of a drive.
const OF_THE_SYSTEM: [&str; 2] = ["System Volume Information", "$RECYCLE.BIN"];

/// Run `scenario`, the body of the test with the full name `test`. The drive
/// letters and the clipboard are there once, so only one runs at a time.
pub fn with_drives(test: &str, scenario: impl FnOnce()) {
    if std::env::var_os("GITHUB_ACTIONS").is_none() && std::env::var_os(ALLOWED).is_none() {
        // Unlike the macros, this is shown for a test which passes, too.
        let message = format!("\nSKIPPED {test}: only runs in CI or if {ALLOWED} is set\n");
        let _ = std::io::stderr().write_all(message.as_bytes());
        return;
    }
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    scenario();
}

/// Two places at which a drive can be connected.
pub fn places(_folder: &Path) -> [PathBuf; 2] {
    [r"S:\", r"T:\"].map(PathBuf::from)
}

/// A file system of its own, as on a USB drive. Each time it is connected it is
/// a new one with the same files.
pub struct Drive {
    /// Where it is connected, or was the last time.
    pub place: PathBuf,
    /// Its files while it is disconnected.
    pub content: PathBuf,
    /// The folder at which a new disk is mounted before it has a drive letter.
    aside: PathBuf,
    /// The file of the virtual disk.
    disk: PathBuf,
    /// The path of the connected volume which needs no drive letter.
    volume: Option<PathBuf>,
}

impl Drive {
    /// A disconnected drive, which keeps its files in `folder`.
    pub fn new(folder: &Path) -> Self {
        let drive = Drive {
            place: PathBuf::new(),
            content: folder.join("content"),
            aside: folder.join("aside"),
            disk: folder.join("drive.vhd"),
            volume: None,
        };
        fs::create_dir_all(&drive.content).unwrap();
        fs::create_dir_all(&drive.aside).unwrap();
        drive
    }

    /// Give a new disk the drive letter `place`, where all its files appear at
    /// once.
    pub fn connect(&mut self, place: &Path) {
        assert!(!place.exists(), "{} is in use", place.display());
        // From here on, `Drop` has to detach the disk.
        self.volume = Some(PathBuf::new());
        // Windows may have given it a letter of its own choice, which is removed.
        diskpart(
            &self.aside.with_file_name("connect.txt"),
            &format!(
                "create vdisk file=\"{disk}\" maximum=64 type=expandable\n\
                 select vdisk file=\"{disk}\"\n\
                 attach vdisk\n\
                 create partition primary\n\
                 format fs=exfat label=SINOTA quick\n\
                 remove all noerr\n\
                 assign mount=\"{aside}\"\n",
                disk = self.disk.display(),
                aside = self.aside.display(),
            ),
        )
        .unwrap();
        let volume = mountvol(&[self.aside.as_os_str(), "/L".as_ref()]).unwrap();
        assert!(volume.trim().starts_with(r"\\?\Volume{"), "{volume}");
        let volume = PathBuf::from(volume.trim());
        copy_files(&self.content, &volume);
        mountvol(&[self.aside.as_os_str(), "/D".as_ref()]).unwrap();

        self.place = place.to_path_buf();
        mountvol(&[place.as_os_str(), volume.as_os_str()]).unwrap();
        self.volume = Some(volume);
        // With another letter or folder besides, the program could see that one.
        let resolved = fs::canonicalize(place).unwrap();
        let expected = format!(r"\\?\{}", place.display());
        assert_eq!(resolved, PathBuf::from(expected));
    }

    /// Take the letter away and detach the disk, although the program watches it.
    pub fn disconnect(&mut self) {
        let volume = self.volume.clone().expect("the drive is connected");
        // Nothing can be written to its path any more while it is copied.
        mountvol(&[self.place.as_os_str(), "/D".as_ref()]).unwrap();
        assert!(!self.place.exists());
        fs::remove_dir_all(&self.content).unwrap();
        fs::create_dir(&self.content).unwrap();
        copy_files(&volume, &self.content);

        // This ends the file system and with it the watches.
        until_done(|| self.detach());
        self.volume = None;
        until_done(|| {
            if volume.exists() {
                return Err("the file system is still there".to_string());
            }
            fs::remove_file(&self.disk).map_err(|error| format!("remove the disk: {error}"))
        });
    }

    /// The drive letter vanishes with the drive, so no folder is left behind.
    pub fn remove_folder_left_behind(&self) {
        assert!(!self.place.exists());
    }

    fn detach(&self) -> Result<(), String> {
        diskpart(
            &self.aside.with_file_name("detach.txt"),
            &format!(
                "select vdisk file=\"{}\"\ndetach vdisk\n",
                self.disk.display()
            ),
        )
    }
}

impl Drop for Drive {
    /// The folder of the test can only be removed without the disk in it.
    fn drop(&mut self) {
        let Some(volume) = &self.volume else {
            return;
        };
        // If connecting has failed, the letter may belong to another drive.
        if !volume.as_os_str().is_empty() {
            let _ = mountvol(&[self.place.as_os_str(), "/D".as_ref()]);
        }
        let _ = self.detach();
    }
}

/// Try again what the system may refuse for a moment.
fn until_done(action: impl Fn() -> Result<(), String>) {
    let end = Instant::now() + DEADLINE;
    while let Err(reason) = action() {
        assert!(Instant::now() < end, "{reason}");
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Copy all files with their times.
fn copy_files(from: &Path, to: &Path) {
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if OF_THE_SYSTEM.iter().any(|system| name == *system) {
            continue;
        }
        let target = to.join(&name);
        if entry.file_type().unwrap().is_dir() {
            fs::create_dir(&target).unwrap();
            copy_files(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// Run a script, which stops at the first error.
fn diskpart(script: &Path, commands: &str) -> Result<(), String> {
    fs::write(script, commands).unwrap();
    run(Command::new("diskpart").arg("/s").arg(script)).map(|_| ())
}

fn mountvol(arguments: &[&std::ffi::OsStr]) -> Result<String, String> {
    run(Command::new("mountvol").args(arguments))
}

fn run(command: &mut Command) -> Result<String, String> {
    let output = command
        .output()
        .map_err(|error| format!("{command:?}: {error}"))?;
    let shown = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() {
        Ok(shown)
    } else {
        Err(format!("{command:?}: {output:?}"))
    }
}
