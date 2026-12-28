use std::path::{Path, PathBuf};

use super::{find_mount_point, is_gone_by};

/// Devices as if `mounted` were mounted on a second one. Paths below `missing`
/// cannot be read.
fn devices<'a>(
    mounted: &'a [&'a str],
    missing: Option<&'a str>,
) -> impl Fn(&Path) -> Option<u64> + 'a {
    move |path| {
        if missing.is_some_and(|missing| path.starts_with(missing)) {
            return None;
        }
        let mount = mounted
            .iter()
            .enumerate()
            .filter(|(_, mount)| path.starts_with(mount))
            .max_by_key(|(_, mount)| mount.len());
        Some(mount.map_or(1, |(index, _)| 2 + index as u64))
    }
}

#[test]
fn mount_point_is_the_highest_folder_on_the_device() {
    let cases: [(&[&str], &str, Option<&str>); 5] = [
        (&["/mnt/usb"], "/mnt/usb/notes/ws", Some("/mnt/usb")),
        (&["/mnt/usb"], "/mnt/usb", Some("/mnt/usb")),
        (&["/home"], "/home/me/ws", Some("/home")),
        (&["/mnt", "/mnt/usb"], "/mnt/usb/ws", Some("/mnt/usb")),
        // The root file system.
        (&["/mnt/usb"], "/home/me/ws", None),
    ];
    for (mounted, folder, expected) in cases {
        assert_eq!(
            find_mount_point(Path::new(folder), devices(mounted, None)),
            expected.map(PathBuf::from),
            "{folder}"
        );
    }
}

#[test]
fn mount_point_is_gone_if_missing_or_on_the_device_of_its_parent() {
    let mount_point = Path::new("/mnt/usb");

    assert!(!is_gone_by(mount_point, devices(&["/mnt/usb"], None)));
    // Another device number after the drive is back.
    assert!(!is_gone_by(
        mount_point,
        devices(&["/other", "/mnt/usb"], None)
    ));
    assert!(is_gone_by(mount_point, devices(&[], None)));
    assert!(is_gone_by(
        mount_point,
        devices(&["/mnt/usb"], Some("/mnt/usb"))
    ));
    // Its parent is a mount itself.
    assert!(is_gone_by(mount_point, devices(&["/mnt"], None)));
}
