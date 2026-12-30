//! A drive is removed and connected again (`spec/96-file-reload.md` §4.2).

use std::fs;
use std::path::{Path, PathBuf};

use crate::app::{App, Home};
use crate::drive::{Drive, with_drives};
use crate::{LATE_AUTOSAVE, LONG_ENOUGH};

const DISCONNECTED: &str = "Folder is disconnected";

fn scenario(test: &str, body: impl FnOnce()) {
    with_drives(&format!("drive_scenarios::{test}"), body);
}

/// All folders and files below `folder`, relative to it.
fn entries(folder: &Path) -> Vec<String> {
    fn collect(folder: &Path, root: &Path, found: &mut Vec<String>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.strip_prefix(root).unwrap();
            found.push(name.to_string_lossy().into_owned());
            if path.is_dir() {
                collect(&path, root, found);
            }
        }
    }
    let mut found = Vec::new();
    collect(folder, folder, &mut found);
    found.sort();
    found
}

/// Nothing is at the place of the disconnected `drive`. An empty folder may be
/// left there, but not a drive letter.
fn assert_nothing_created(drive: &Drive) {
    if cfg!(windows) {
        assert!(!drive.place.exists());
    } else {
        assert_eq!(entries(&drive.place), Vec::<String>::new());
    }
}

/// Remove the drive between an edit and its autosave.
fn edited_page_is_saved_once_the_drive_is_back(folder_is_left: bool) {
    let mut home = Home::new(&[("ws/pages/Page.md", "- page\n")]).autosave_seconds(LATE_AUTOSAVE);
    let mut drive = home.move_to_drive("ws");
    let place = drive.place.clone();
    let mut app = home.start();
    app.open("Page");
    app.edit("mine");
    drive.disconnect();
    let on_drive = fs::read_to_string(drive.content.join("ws/pages/Page.md")).unwrap();
    assert_eq!(on_drive, "- page\n", "the drive was removed too late");
    let page = home.page("Page");
    if folder_is_left {
        // With a page of the workspace, only the mount point tells that this is
        // not the drive.
        fs::create_dir_all(page.parent().unwrap()).unwrap();
        fs::write(&page, "- left behind\n").unwrap();
    } else {
        drive.remove_folder_left_behind();
    }

    app.until_alert(DISCONNECTED);
    let alert = app.alert();
    assert!(alert.contains("\"Page\""), "{alert}");
    assert!(app.alert_names(&home.workspace), "{alert}");
    // Autosave tries again in the meantime.
    app.wait(LONG_ENOUGH);
    if folder_is_left {
        assert_eq!(entries(&place), ["ws", "ws/pages", "ws/pages/Page.md"]);
        assert_eq!(fs::read_to_string(&page).unwrap(), "- left behind\n");
    } else {
        assert!(!place.exists());
    }
    assert!(app.shows("pagemine"));

    drive.connect(&place);
    app.until_file(&page, |text| text == "- pagemine\n");
    app.quit();
    assert_eq!(home.copies(), Vec::<PathBuf>::new());
}

/// Nothing can be left behind at a drive letter.
#[cfg(target_os = "linux")]
#[test]
fn an_edited_page_is_saved_on_its_drive_and_not_in_the_folder_left_behind() {
    scenario(
        "an_edited_page_is_saved_on_its_drive_and_not_in_the_folder_left_behind",
        || edited_page_is_saved_once_the_drive_is_back(true),
    );
}

#[test]
fn an_edited_page_is_saved_on_its_drive_whose_folder_was_removed() {
    scenario(
        "an_edited_page_is_saved_on_its_drive_whose_folder_was_removed",
        || edited_page_is_saved_once_the_drive_is_back(false),
    );
}

#[test]
fn a_start_without_the_drive_asks_and_opens_the_workspace_once_it_is_back() {
    scenario(
        "a_start_without_the_drive_asks_and_opens_the_workspace_once_it_is_back",
        || {
            for (language, title, accept, folder_is_left) in [
                (
                    "en",
                    "Create a new workspace?",
                    "Use anyway",
                    cfg!(target_os = "linux"),
                ),
                (
                    "de",
                    "Neuen Arbeitsbereich anlegen?",
                    "Trotzdem nutzen",
                    false,
                ),
            ] {
                let mut home =
                    Home::new(&[("ws/pages/Page.md", "- seen text\n")]).language(language);
                let mut drive = home.move_to_drive("ws");
                let place = drive.place.clone();
                home.start().quit();
                drive.disconnect();
                if !folder_is_left {
                    drive.remove_folder_left_behind();
                }

                let mut app = home.start_undrawn();
                app.until_shown(title);
                app.until_shown(accept);
                app.wait(LONG_ENOUGH);
                assert_eq!(place.exists(), folder_is_left);
                if folder_is_left {
                    assert_nothing_created(&drive);
                }

                drive.connect(&place);
                app.send(b"\r");
                app.until_drawn();
                app.open("Page");
                app.until_shown("seen text");
                app.quit();
            }
        },
    );
}

#[test]
fn unsaved_text_is_recovered_when_the_drive_is_connected_elsewhere() {
    scenario(
        "unsaved_text_is_recovered_when_the_drive_is_connected_elsewhere",
        || {
            let mut home = Home::new(&[
                ("ws/pages/Page.md", "- page\n"),
                ("ws/pages/Second.md", "- second\n"),
                ("ws/pages/Third.md", "- third\n"),
            ])
            .autosave_seconds(LATE_AUTOSAVE);
            let mut drive = home.move_to_drive("ws");
            let former = home.workspace.clone();
            let mut app = home.start();
            app.open("Page");
            app.edit("mine");
            drive.disconnect();
            app.quit();
            assert_nothing_created(&drive);
            let on_drive = fs::read_to_string(drive.content.join("ws/pages/Page.md")).unwrap();
            assert_eq!(on_drive, "- page\n", "the drive was removed too late");

            let [_, elsewhere] = home.places();
            drive.connect(&elsewhere);
            home.workspace = elsewhere.join("ws");
            let mut app = home.start();
            app.until_alert("is recovered in this workspace");
            assert!(app.alert_names(&former), "{}", app.alert());
            app.open("Page");
            app.until_shown("pagemine");
            app.until_file(&home.page("Page"), |text| text == "- pagemine\n");
            app.quit();
            assert_eq!(home.copies(), Vec::<PathBuf>::new());
            let stored = entries(&home.state());
            assert!(
                !stored.iter().any(|file| file.ends_with(".json")),
                "{stored:?}"
            );
        },
    );
}

/// Change the pages in `folder` of a drive with `ws` or `kb` while it is away.
fn changes_made_elsewhere_are_loaded(moved: &str, folder: &str) {
    let changed = format!("{folder}/Changed.md");
    let mut home = Home::new(&[
        ("ws/pages/Local.md", "- local\n"),
        (&changed, "- textbefore\n"),
    ]);
    let mut drive = home.move_to_drive(moved);
    let place = drive.place.clone();
    let mut app = home.start();
    app.until_loaded("textbefore");
    drive.disconnect();
    // Nobody connects it again before the watcher, which looks every two
    // seconds, has noticed. Nothing shows that it has, so this is a long time.
    app.wait(3 * LONG_ENOUGH);
    app.until_loaded("textbefore");

    fs::write(drive.content.join(&changed), "- changedelsewhere\n").unwrap();
    let added = drive.content.join(folder).join("Added.md");
    fs::write(added, "- addedelsewhere\n").unwrap();
    drive.connect(&place);
    app.until_loaded("changedelsewhere");
    app.until_loaded("addedelsewhere");

    fs::write(place.join(&changed), "- changedlater\n").unwrap();
    app.until_loaded("changedlater");
    app.quit();
    assert_eq!(home.copies(), Vec::<PathBuf>::new());
    let text = fs::read_to_string(place.join(&changed)).unwrap();
    assert_eq!(text, "- changedlater\n");
}

#[test]
fn changes_made_elsewhere_in_a_workspace_are_loaded_without_a_restart() {
    scenario(
        "changes_made_elsewhere_in_a_workspace_are_loaded_without_a_restart",
        || changes_made_elsewhere_are_loaded("ws", "ws/pages"),
    );
}

#[test]
fn changes_made_elsewhere_in_a_mount_are_loaded_without_a_restart() {
    scenario(
        "changes_made_elsewhere_in_a_mount_are_loaded_without_a_restart",
        || changes_made_elsewhere_are_loaded("kb", "kb"),
    );
}

/// Edit a page of a mount on the computer and remove the drive with the
/// workspace. The parts have to be dropped in reverse order.
fn mounted_page_without_its_workspace() -> (Home, Drive, App) {
    let mut home = Home::new(&[
        ("ws/pages/Local.md", "- local\n"),
        ("kb/Mounted.md", "- mounted\n"),
    ]);
    let mut drive = home.move_to_drive("ws");
    let mut app = home.start();
    app.open("Mounted");
    app.edit("");
    drive.disconnect();
    app.wait(LONG_ENOUGH);
    (home, drive, app)
}

/// Paste `text` with the terminal.
#[cfg(target_os = "linux")]
fn paste(app: &mut App, text: &str) {
    app.send(format!("\x1b[200~{text}\x1b[201~").as_bytes());
}

/// Paste `text` with a key of Sinota. A paste of the terminal arrives as single
/// keys on Windows.
#[cfg(windows)]
fn paste(app: &mut App, text: &str) {
    arboard::Clipboard::new().unwrap().set_text(text).unwrap();
    app.send(b"\x1bv");
}

#[test]
fn text_is_pasted_into_a_mounted_page_while_the_workspace_is_disconnected() {
    scenario(
        "text_is_pasted_into_a_mounted_page_while_the_workspace_is_disconnected",
        || {
            let (_home, drive, mut app) = mounted_page_without_its_workspace();
            paste(&mut app, " and three pasted words");
            app.until_shown("mounted and three pasted words");
            app.send(b"\x1a");
            app.until("the undone paste", |app| {
                app.shows("mounted") && !app.shows("mounted and") && !app.shows("words")
            });
            app.wait(LONG_ENOUGH);
            assert_nothing_created(&drive);
            app.quit();
            assert_nothing_created(&drive);
        },
    );
}

/// On Linux, the clipboard needs a display. In-process tests cover it:
/// `paste_image_on_mounted_page_fails_while_the_workspace_is_disconnected`.
#[cfg(windows)]
#[test]
fn an_image_is_not_pasted_into_a_mounted_page_while_the_workspace_is_disconnected() {
    scenario(
        "an_image_is_not_pasted_into_a_mounted_page_while_the_workspace_is_disconnected",
        || {
            let (home, drive, mut app) = mounted_page_without_its_workspace();
            let image = arboard::ImageData {
                width: 1,
                height: 1,
                bytes: vec![255, 0, 0, 255].into(),
            };
            arboard::Clipboard::new().unwrap().set_image(image).unwrap();
            app.send(b"\x1bv");
            app.until_alert("Failed to resolve page asset root");
            app.wait(LONG_ENOUGH);
            app.quit();
            assert_nothing_created(&drive);
            assert_eq!(entries(&home.mount), ["Mounted.md"]);
            let text = fs::read_to_string(home.mount.join("Mounted.md")).unwrap();
            assert_eq!(text, "- mounted\n");
        },
    );
}

#[test]
fn a_folder_on_a_removed_drive_is_no_target_for_a_page_or_a_switch() {
    scenario(
        "a_folder_on_a_removed_drive_is_no_target_for_a_page_or_a_switch",
        || {
            let mut home = Home::new(&[
                ("ws/pages/Page.md", "- page\n"),
                ("kb/Mounted.md", "- mounted\n"),
                ("kb/inner/pages/Deep.md", "- deep\n"),
                ("other/pages/Elsewhere.md", "- text elsewhere\n"),
            ]);
            let other = home.workspace.with_file_name("other");
            let mut drive = home.move_to_drive("kb");
            let target = home.mount.join("inner");
            let mut app = home.start();
            app.open("Page");
            drive.disconnect();

            // Windows adds a prefix to the path, which is shown before this.
            let disconnected = format!("{}\" is disconnected.", home.mount.display());
            app.send(b"\x0bm");
            app.until_shown("Move Page To Workspace");
            app.type_text(target.to_str().unwrap());
            app.send(b"\r");
            app.until_shown("Press Enter again to move.");
            app.send(b"\r");
            app.until_dialog(&format!("{disconnected} Nothing was moved."));
            app.close_dialog();

            app.send(b"\x0bw");
            app.until_shown("Select a workspace");
            app.type_text(target.to_str().unwrap());
            app.send(b"\r");
            app.until_dialog(&format!("{disconnected} The workspace was not switched."));
            app.close_dialog();
            assert_nothing_created(&drive);
            assert_eq!(fs::read_to_string(home.page("Page")).unwrap(), "- page\n");

            app.send(b"\x0bw");
            app.until_shown("Select a workspace");
            app.type_text(other.to_str().unwrap());
            app.send(b"\r");
            app.open("Elsewhere");
            app.until_shown("text elsewhere");
            app.quit();
        },
    );
}
