//! What differs between operating systems: file locations and login autostart.

pub mod linux;
pub mod macos;
#[cfg(windows)]
pub mod windows;

use std::io;
use std::path::{Path, PathBuf};

use crate::settings::{Locations, PORTABLE_FILE_NAME};

/// Login autostart for this app.
pub trait Autostart {
    fn is_enabled(&self) -> bool;
    fn set(&self, enabled: bool) -> io::Result<()>;
}

/// The autostart mechanism of this operating system, for the program at `exe`.
pub fn system_autostart(exe: PathBuf) -> Box<dyn Autostart> {
    #[cfg(windows)]
    return Box::new(windows::RunKey::current_user(exe));
    #[cfg(target_os = "macos")]
    return Box::new(macos::LaunchAgent::current_user(exe));
    #[cfg(not(any(windows, target_os = "macos")))]
    return Box::new(linux::DesktopEntry::current_user(exe));
}

/// The per-user settings file, where `QStandardPaths::AppConfigLocation` put it.
pub fn local_settings_file() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        dirs::data_local_dir()
    } else if cfg!(target_os = "macos") {
        dirs::home_dir().map(|home| home.join("Library").join("Preferences"))
    } else {
        dirs::config_dir()
    };
    Some(base?.join("LoFloccus").join("settings.ini"))
}

/// The folder synced until another is chosen: `~/.config/LoFloccus/Storage`,
/// on every system.
pub fn default_sync_folder(home: &Path) -> PathBuf {
    home.join(".config").join("LoFloccus").join("Storage")
}

/// Where settings live for the program at `exe`. The portable location follows
/// the program, never the working directory: Windows starts login programs in
/// `system32`.
pub fn locations(exe: &Path, local: PathBuf) -> Locations {
    let home = dirs::home_dir();
    Locations {
        local,
        portable: portable_dir(exe, home.as_deref(), cfg!(target_os = "macos"))
            .map(|directory| directory.join(PORTABLE_FILE_NAME)),
    }
}

/// The folder a portable settings file belongs in, or `None` where portable
/// mode is not offered: a macOS app installed under Applications.
pub fn portable_dir(exe: &Path, home: Option<&Path>, macos: bool) -> Option<PathBuf> {
    if macos && let Some(bundle) = app_bundle(exe) {
        let installed = bundle.starts_with("/Applications")
            || home.is_some_and(|home| bundle.starts_with(home.join("Applications")));
        if installed {
            return None;
        }
        // Next to the bundle: anything inside is lost on upgrade.
        return bundle.parent().map(Path::to_path_buf);
    }
    exe.parent().map(Path::to_path_buf)
}

/// The `.app` folder of an executable at `Name.app/Contents/MacOS/name`.
fn app_bundle(exe: &Path) -> Option<&Path> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    let is_bundle = macos.ends_with("MacOS")
        && contents.ends_with("Contents")
        && bundle
            .extension()
            .is_some_and(|extension| extension == "app");
    is_bundle.then_some(bundle)
}

/// A path as it is written to the settings file: with forward slashes on
/// Windows, as Qt stored it.
pub fn stored_path(path: &Path) -> String {
    let text = path.to_string_lossy().into_owned();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text
    }
}

/// A stored path with the system's own separators. The Windows folder dialog
/// rejects forward slashes.
pub fn native_path(stored: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(stored.replace('/', "\\"))
    } else {
        PathBuf::from(stored)
    }
}

/// `~` for the home folder, for display on macOS and Linux.
pub fn abbreviate_home(path: &str, home: &str) -> String {
    match path.strip_prefix(home) {
        Some("") if !home.is_empty() => "~".to_owned(),
        Some(rest) if !home.is_empty() && rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_owned(),
    }
}

/// Writes a small autostart file, creating its folder.
fn write_file(path: &Path, contents: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, contents)
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Shows `url` in the default browser.
pub fn open_url(url: &str) {
    let opener = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    if let Err(error) = std::process::Command::new(opener).arg(url).spawn() {
        eprintln!("Could not open {url}: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn portable(exe: &str) -> Option<PathBuf> {
        portable_dir(Path::new(exe), Some(Path::new("/Users/me")), true)
    }

    #[test]
    fn no_portable_mode_for_installed_mac_apps() {
        for exe in [
            "/Applications/LoFloccus.app/Contents/MacOS/LoFloccus",
            "/Applications/Utilities/LoFloccus.app/Contents/MacOS/LoFloccus",
            "/Users/me/Applications/LoFloccus.app/Contents/MacOS/LoFloccus",
            "/Users/me/Applications/Tools/LoFloccus.app/Contents/MacOS/LoFloccus",
        ] {
            assert_eq!(portable(exe), None, "{exe}");
        }
    }

    #[test]
    fn elsewhere_the_file_goes_next_to_the_bundle() {
        for (exe, directory) in [
            (
                "/Volumes/USB/LoFloccus.app/Contents/MacOS/LoFloccus",
                "/Volumes/USB",
            ),
            (
                "/ApplicationsOld/LoFloccus.app/Contents/MacOS/LoFloccus",
                "/ApplicationsOld",
            ),
            (
                "/Users/other/Applications/LoFloccus.app/Contents/MacOS/LoFloccus",
                "/Users/other/Applications",
            ),
            // Not a bundle, as in a development build.
            ("/Applications/bin/LoFloccus", "/Applications/bin"),
        ] {
            assert_eq!(portable(exe), Some(PathBuf::from(directory)), "{exe}");
        }
    }

    #[test]
    fn on_other_systems_it_goes_next_to_the_program() {
        let exe = Path::new("/opt/lofloccus/LoFloccus");
        assert_eq!(
            portable_dir(exe, None, false),
            Some(PathBuf::from("/opt/lofloccus"))
        );
    }

    #[cfg(windows)]
    #[test]
    fn stored_paths_go_back_to_native_separators() {
        for path in [r"C:\Users\me\sync", r"\\server\share\sync"] {
            let stored = stored_path(Path::new(path));
            assert!(!stored.contains('\\'), "{stored}");
            assert_eq!(native_path(&stored).as_os_str(), path);
        }
    }

    #[test]
    fn home_is_abbreviated() {
        assert_eq!(abbreviate_home("/home/me", "/home/me"), "~");
        assert_eq!(abbreviate_home("/home/me/sync", "/home/me"), "~/sync");
        assert_eq!(abbreviate_home("/home/meow", "/home/me"), "/home/meow");
        assert_eq!(abbreviate_home("/srv", ""), "/srv");
    }
}
