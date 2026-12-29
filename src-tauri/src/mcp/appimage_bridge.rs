//! An AppImage's files are only there while it runs, in a mount whose path changes every time, so an agent could
//! not launch a bridge registered from there. The bridge is copied to a stable folder at each start, which also
//! keeps it current after an update, with an `Oxbow` link to the AppImage next to it for the bridge to open.

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::{fs, io, process};

use super::BRIDGE_NAME;

const FOLDER: &str = "bin";
const APP_LINK: &str = "Oxbow";

/// The path to register for `bridge`: its stable copy when running from an AppImage, or `bridge` itself otherwise
/// and when the copy fails, since Oxbow still works with the app open.
pub fn stable_path(bridge: PathBuf, data_dir: &Path) -> PathBuf {
    let Some(appimage) = std::env::var_os("APPIMAGE") else {
        return bridge;
    };
    install(&bridge, Path::new(&appimage), &data_dir.join(FOLDER)).unwrap_or_else(|error| {
        log::error!("could not copy the MCP bridge out of the AppImage: {error}");
        bridge
    })
}

/// Replaces rather than overwrites both files: a running bridge makes its file busy, and another Oxbow may be
/// starting at the same time.
fn install(bridge: &Path, appimage: &Path, dir: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let installed = dir.join(BRIDGE_NAME);
    let copy = temporary(&installed);
    fs::copy(bridge, &copy)?;
    fs::rename(&copy, &installed)?;

    let link = dir.join(APP_LINK);
    let new_link = temporary(&link);
    symlink(appimage, &new_link)?;
    fs::rename(&new_link, &link)?;
    Ok(installed)
}

fn temporary(path: &Path) -> PathBuf {
    path.with_extension(format!("{}.tmp", process::id()))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    fn bridge_in(dir: &Path, content: &str) -> PathBuf {
        let bridge = dir.join("mount-oxbow-mcp");
        fs::write(&bridge, content).unwrap();
        fs::set_permissions(&bridge, fs::Permissions::from_mode(0o755)).unwrap();
        bridge
    }

    #[test]
    fn the_copy_is_executable_with_a_link_to_the_appimage_next_to_it() {
        let dir = tempfile::tempdir().unwrap();
        let bridge = bridge_in(dir.path(), "bridge");
        let appimage = dir.path().join("Oxbow.AppImage");
        fs::write(&appimage, "app").unwrap();

        let installed = install(&bridge, &appimage, &dir.path().join(FOLDER)).unwrap();

        assert_eq!(installed, dir.path().join(FOLDER).join(BRIDGE_NAME));
        assert_eq!(fs::read_to_string(&installed).unwrap(), "bridge");
        let mode = fs::metadata(&installed).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111);
        let link = installed.with_file_name(APP_LINK);
        assert_eq!(fs::read_link(&link).unwrap(), appimage);
        assert!(link.is_file());
    }

    #[test]
    fn another_start_replaces_the_copy_and_the_link() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join(FOLDER);
        let moved = dir.path().join("moved.AppImage");

        install(
            &bridge_in(dir.path(), "old"),
            &dir.path().join("first.AppImage"),
            &target,
        )
        .unwrap();
        let installed = install(&bridge_in(dir.path(), "new"), &moved, &target).unwrap();

        assert_eq!(fs::read_to_string(&installed).unwrap(), "new");
        assert_eq!(
            fs::read_link(installed.with_file_name(APP_LINK)).unwrap(),
            moved
        );
        assert_eq!(
            fs::read_dir(&target).unwrap().count(),
            2,
            "no temporary left"
        );
    }

    #[test]
    fn a_missing_bridge_is_an_error_and_leaves_no_temporary() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join(FOLDER);

        let result = install(&dir.path().join("missing"), Path::new("/x"), &target);

        assert!(result.is_err());
        assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
    }
}
