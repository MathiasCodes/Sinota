//! What a user would otherwise try by hand, with the real program in a
//! pseudo-terminal and changes from outside (`spec/100-ui-integration-testing.md`
//! §8.3).
#![cfg(target_os = "linux")]

mod app;
mod drive;
mod drive_scenarios;
mod screen;

use std::fs;
use std::time::Duration;

use app::{App, Home, Locked};

/// Longer than an autosave after one second, a retry of a conflict and a check
/// of the watcher.
const LONG_ENOUGH: Duration = Duration::from_secs(5);

/// The seconds before an autosave if a test has to do something before it.
const LATE_AUTOSAVE: u32 = 10;

const ID: &str = "11111111-1111-4111-8111-111111111111";
/// The alias is the name of another page, so this file cannot be loaded.
const REJECTED: &str = "alias:: Other\n\n- external\n";
const REJECTION: &str = "collides with page";

#[test]
fn a_mount_with_an_unreadable_folder_opens_with_a_warning() {
    for (language, warning) in [
        ("en", "Folders cannot be read"),
        ("de", "Ordner können nicht gelesen werden"),
    ] {
        let home = Home::new(&[
            ("ws/pages/Local.md", "- local\n"),
            ("kb/open/Readable.md", "- seen text\n"),
            ("kb/shut/Hidden.md", "- hidden text\n"),
            ("kb/lost+found/Found.md", "- found\n"),
        ])
        .language(language);
        let Some(_system) = Locked::new(home.mount.join("lost+found")) else {
            return;
        };
        let shut = Locked::new(home.mount.join("shut")).unwrap();

        let mut app = home.start();
        app.until_alert(warning);
        let alert = app.alert();
        assert!(alert.contains("shut"), "{alert}");
        assert!(!alert.contains("lost+found"), "{alert}");
        app.open("Readable");
        app.until_shown("seen text");
        app.quit();

        drop(shut);
        let mut app = home.start();
        for (page, text) in [("Readable", "seen text"), ("Hidden", "hidden text")] {
            app.open(page);
            app.until_shown(text);
        }
        assert_eq!(app.alert(), "", "{language}");
        app.quit();
    }
}

#[test]
fn a_commit_beside_an_unreadable_folder_holds_only_the_edited_page() {
    let home = Home::new(&[
        ("ws/pages/Edited.md", "- edited\n"),
        ("ws/pages/shut/Hidden.md", "- hidden\n"),
    ])
    .with_git();
    // The first start creates the files of Sinota.
    home.start().quit();
    home.git(&["add", "--all"]);
    home.git(&["commit", "--quiet", "--message", "Base"]);
    let Some(shut) = Locked::new(home.workspace.join("pages/shut")) else {
        return;
    };

    let mut app = home.start();
    app.open("Edited");
    app.edit("mine");
    app.until_file(&home.page("Edited"), |text| text.contains("mine"));
    app.send(b"\x0bgc");
    app.until("the commit", |_| {
        home.git(&["rev-list", "--count", "HEAD"]).trim() == "2"
    });
    app.quit();

    drop(shut);
    assert_eq!(
        home.git(&["show", "--name-status", "--format=", "HEAD"]),
        "M\tpages/Edited.md\n"
    );
}

#[test]
fn changes_beside_an_unreadable_folder_are_shown() {
    let journal = chrono::Utc::now().format("ws/journals/%Y_%m_%d.md");
    let home = Home::new(&[
        (&journal.to_string(), "- journal before\n"),
        ("ws/pages/Local.md", "- local\n"),
        ("ws/locked/Any.md", "- any\n"),
        ("kb/Mounted.md", "- mounted\n"),
        ("kb/locked/Any.md", "- any\n"),
    ]);
    let Some(_local) = Locked::new(home.workspace.join("locked")) else {
        return;
    };
    let _mounted = Locked::new(home.mount.join("locked")).unwrap();

    let mut app = home.start();
    app.until_shown("journal before");
    let journal = home.workspace.join(journal.to_string().replace("ws/", ""));
    fs::write(journal, "- journal after\n").unwrap();
    app.until_shown("journal after");

    // The pages are not opened: a save of an open page could notice the change
    // without the watcher.
    let mounted = home.mount.join("Mounted.md");
    for (text, file) in [
        ("localoutside", home.page("Local")),
        ("mountedoutside", mounted),
    ] {
        fs::write(file, format!("- {text}\n")).unwrap();
        app.until_loaded(text);
    }
    app.quit();
    assert_eq!(home.copies(), Vec::<std::path::PathBuf>::new());
}

#[test]
fn an_external_change_right_after_an_autosave_is_taken_over() {
    let home = Home::new(&[("ws/pages/Page.md", "- page\n")]);
    let file = home.page("Page");
    let mut app = home.start();
    app.open("Page");
    app.edit("mine");
    app.until_file(&file, |text| text.contains("mine"));
    fs::write(&file, "- from outside\n").unwrap();

    app.until_shown("from outside");
    app.wait(LONG_ENOUGH);
    app.quit();

    assert_eq!(home.copies(), Vec::<std::path::PathBuf>::new());
    assert_eq!(fs::read_to_string(&file).unwrap(), "- from outside\n");
}

#[test]
fn an_external_change_while_typing_leaves_the_text_in_one_copy() {
    let home = Home::new(&[("ws/pages/Page.md", "- page\n")]).autosave_seconds(LATE_AUTOSAVE);
    let file = home.page("Page");
    let mut app = home.start();
    app.open("Page");
    app.edit("mine");
    app.until_file(&file, |text| text.contains("mine"));
    app.type_text("more");
    fs::write(&file, "- from outside\n").unwrap();

    app.until_shown("from outside");
    app.wait(LONG_ENOUGH);
    app.quit();

    assert_eq!(home.only_copy(), "- pageminemore\n");
    assert_eq!(fs::read_to_string(&file).unwrap(), "- from outside\n");
}

fn home_with_other_page() -> Home {
    Home::new(&[
        ("ws/pages/Page.md", "- page\n"),
        ("ws/pages/Second.md", "- second\n"),
        ("ws/pages/Other.md", "- other\n"),
    ])
}

/// Type in a page whose file cannot be loaded any more, for longer than an
/// autosave takes.
fn type_while_the_file_is_rejected(home: &Home) -> App {
    let mut app = home.start();
    app.open("Page");
    app.edit("mine");
    fs::write(home.page("Page"), REJECTED).unwrap();

    app.until_alert(REJECTION);
    let alert = app.alert();
    assert!(alert.contains("\"Page\" changed on disk"), "{alert}");
    assert_eq!(alert.matches(REJECTION).count(), 1, "{alert}");
    app.dismiss_alert();
    app.until("the dismissed alert", |app| app.alert().is_empty());
    app.type_text("more");
    app.wait(LONG_ENOUGH + Duration::from_secs(LATE_AUTOSAVE.into()));
    assert_eq!(app.alert(), "");
    assert_eq!(home.copies(), Vec::<std::path::PathBuf>::new());
    app
}

#[test]
fn text_typed_while_the_file_is_rejected_ends_in_one_copy() {
    let home = home_with_other_page().autosave_seconds(LATE_AUTOSAVE);
    let file = home.page("Page");
    let mut app = type_while_the_file_is_rejected(&home);

    fs::write(&file, "- external\n").unwrap();
    app.until_shown("external");
    app.wait(LONG_ENOUGH);
    app.quit();

    assert_eq!(home.only_copy(), "- pageminemore\n");
    assert_eq!(fs::read_to_string(&file).unwrap(), "- external\n");
}

#[test]
fn quitting_while_the_file_is_rejected_leaves_one_copy() {
    let home = home_with_other_page().autosave_seconds(LATE_AUTOSAVE);
    type_while_the_file_is_rejected(&home).quit();

    assert_eq!(home.only_copy(), "- pageminemore\n");
    assert_eq!(fs::read_to_string(home.page("Page")).unwrap(), REJECTED);
}

#[test]
fn an_alert_without_room_appears_after_the_first_was_dismissed() {
    // No autosave comes in between.
    let home = home_with_other_page().autosave_seconds(600);
    let mut app = home.start();
    app.open("Page");
    app.edit("mine");
    app.open("Second");
    app.type_text("mine");
    // Room for the two lines of one alert.
    app.resize(6);
    for name in ["Page", "Second"] {
        fs::write(home.page(name), REJECTED).unwrap();
    }

    let names = ["\"Page\" changed on disk", "\"Second\" changed on disk"];
    app.until_alert(REJECTION);
    // Both have arrived by now, if the computer is not very busy.
    app.wait(LONG_ENOUGH);
    let first = app.alert();
    let shown = names.map(|name| first.contains(name));
    assert!(shown[0] != shown[1], "one of two alerts: {first}");
    let other = if shown[0] { names[1] } else { names[0] };
    app.dismiss_alert();
    app.until_alert(other);
}

#[test]
fn a_rejected_new_file_is_reported_once_until_it_is_created_again() {
    let home = Home::new(&[
        ("ws/pages/Other.md", "- other\n"),
        ("ws/pages/Ignored.md", "- wasignored\n"),
        ("ws/.gitignore", "Ignored.md\n"),
    ]);
    let file = home.page("New");
    let mut app = home.start();
    fs::write(&file, REJECTED).unwrap();
    app.until_alert(REJECTION);
    assert_eq!(app.alert().matches(REJECTION).count(), 1);
    app.dismiss_alert();
    app.until("the dismissed alert", |app| app.alert().is_empty());

    // The page which is loaded now shows that the new rules were applied.
    fs::write(home.workspace.join(".gitignore"), "unrelated\n").unwrap();
    app.wait(LONG_ENOUGH);
    assert_eq!(app.alert(), "");
    app.until_loaded("wasignored");
    assert_eq!(app.alert(), "");

    // The later change shows that the deletion was noticed.
    fs::remove_file(&file).unwrap();
    fs::write(home.page("Other"), "- laterchange\n").unwrap();
    app.until_loaded("laterchange");
    app.wait(LONG_ENOUGH);
    assert_eq!(app.alert(), "");
    fs::write(&file, REJECTED).unwrap();
    app.until_alert(REJECTION);
    app.quit();
}

/// The moments between an autosave and the next stored recovery data are too
/// short to be met here for certain. In-process tests cover them:
/// `an_own_save_right_before_a_crash_is_no_conflict` and
/// `text_typed_during_an_autosave_is_recovered_into_the_saved_page`.
#[test]
fn text_typed_after_an_autosave_survives_kill() {
    for typed_on in [false, true] {
        let home = Home::new(&[("ws/pages/Page.md", "- page\n")]).autosave_seconds(if typed_on {
            LATE_AUTOSAVE
        } else {
            1
        });
        let file = home.page("Page");
        let recovery = home.workspace.join(".sinota/recovery/dirty-pages.json");
        let mut app = home.start();
        app.open("Page");
        app.edit("mine");
        app.until_file(&file, |text| text.contains("mine"));
        if typed_on {
            app.type_text("more");
            // It is stored about every second.
            app.until_file(&recovery, |text| text.contains("more"));
        }
        app.kill();

        let expected = if typed_on {
            "- pageminemore\n"
        } else {
            "- pagemine\n"
        };
        let home = home.autosave_seconds(1);
        let mut app = home.start();
        app.open("Page");
        app.until_shown(expected.trim_start_matches("- ").trim_end());
        app.until_file(&file, |text| text == expected);
        app.quit();
        assert_eq!(home.copies(), Vec::<std::path::PathBuf>::new());
        assert_eq!(fs::read_to_string(&file).unwrap(), expected);
    }
}

#[test]
fn a_copied_file_gets_the_id_which_the_original_lost_before_quitting() {
    let original = format!("- owned\n  id:: {ID}\n");
    let home = Home::new(&[("ws/pages/Original.md", &original)]).autosave_seconds(LATE_AUTOSAVE);
    let copy = home.page("Copy");
    let mut app = home.start();
    fs::write(&copy, &original).unwrap();
    app.open("Copy");
    app.edit("mine");
    app.until_file(&copy, |text| text == "- ownedmine\n");

    app.open("Original");
    app.type_text("edited");
    fs::write(home.page("Original"), "- replaced\n").unwrap();
    app.quit();

    let expected = format!("- ownedmine\n  id:: {ID}\n");
    assert_eq!(fs::read_to_string(&copy).unwrap(), expected);
    let mut app = home.start();
    app.wait(Duration::from_secs(1));
    assert!(!app.alert().contains("Copy"), "{}", app.alert());
    app.open("Copy");
    app.until_shown("ownedmine");
    app.quit();
    assert_eq!(fs::read_to_string(&copy).unwrap(), expected);
}
