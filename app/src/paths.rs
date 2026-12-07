//! Where Sofa keeps its files, by the XDG base directory rules (inside a Flatpak these point into the app's own
//! folder): the library in the data folder, settings in the config folder, the session in the state folder.

use std::ffi::OsString;
use std::path::PathBuf;

use crate::APP_ID;

/// A folder given in the environment, when it is an absolute path. The XDG rules ignore the others; an empty or
/// relative `HOME` is no home either: Sofa's files would land in whatever folder it was started from.
fn absolute(value: Option<OsString>) -> Option<PathBuf> {
    value.map(PathBuf::from).filter(|p| p.is_absolute())
}

fn home() -> Option<PathBuf> {
    absolute(std::env::var_os("HOME"))
}

/// An XDG base folder: `var`, else `fallback` in the home folder.
fn xdg_home(var: &str, fallback: &str) -> Option<PathBuf> {
    absolute(std::env::var_os(var)).or_else(|| home().map(|home| home.join(fallback)))
}

fn base(var: &str, fallback: &str) -> Option<PathBuf> {
    xdg_home(var, fallback).map(|dir| dir.join(APP_ID))
}

/// `~/.local/share` itself (`XDG_DATA_HOME`), where files for the rest of the desktop go (launchers).
pub fn data_home() -> Option<PathBuf> {
    xdg_home("XDG_DATA_HOME", ".local/share")
}

/// `~/.local/share/<app ID>`: the library database (and QtWebEngine's profile, which Qt puts there itself).
pub fn data_dir() -> Option<PathBuf> {
    base("XDG_DATA_HOME", ".local/share")
}

/// `~/.config/<app ID>`: settings.
pub fn config_dir() -> Option<PathBuf> {
    base("XDG_CONFIG_HOME", ".config")
}

/// `~/.local/state/<app ID>`: the session (open tabs, the page left off).
pub fn state_dir() -> Option<PathBuf> {
    base("XDG_STATE_HOME", ".local/state")
}

/// `~/.cache/<app ID>`: QtWebEngine's cache (Qt puts it there itself).
pub fn cache_dir() -> Option<PathBuf> {
    base("XDG_CACHE_HOME", ".cache")
}

/// Makes Sofa's own folders (data, config, state, cache) readable by the user alone: made that way when missing,
/// and set so at each start when they exist. Before the web engine starts, so its profile lands inside them.
pub fn make_own_folders_private() {
    use std::os::unix::fs::PermissionsExt;
    for dir in [data_dir(), config_dir(), state_dir(), cache_dir()].into_iter().flatten() {
        let done = if dir.is_dir() {
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
        } else {
            sofa_core::settings::create_private_dir(&dir)
        };
        if let Err(error) = done {
            eprintln!("sofa-tv-browser: {} could not be made private: {error}", dir.display());
        }
    }
}

/// The user's Downloads folder (`XDG_DOWNLOAD_DIR` in `user-dirs.dirs`, else `~/Downloads`).
pub fn downloads_dir() -> Option<PathBuf> {
    user_dir("XDG_DOWNLOAD_DIR", "Downloads")
}

/// The user's Pictures folder (`XDG_PICTURES_DIR` in `user-dirs.dirs`, else `~/Pictures`).
pub fn pictures_dir() -> Option<PathBuf> {
    user_dir("XDG_PICTURES_DIR", "Pictures")
}

/// One of the user's folders: `key` in `user-dirs.dirs`, else `fallback` in the home folder.
fn user_dir(key: &str, fallback: &str) -> Option<PathBuf> {
    let home = home()?;
    let config = absolute(std::env::var_os("XDG_CONFIG_HOME")).unwrap_or_else(|| home.join(".config"));
    let from_file = std::fs::read_to_string(config.join("user-dirs.dirs")).ok().and_then(|text| {
        text.lines().find_map(|line| {
            let value = line.trim().strip_prefix(key)?.strip_prefix('=')?.trim().trim_matches('"');
            let path = match value.strip_prefix("$HOME") {
                Some(rest) => home.join(rest.trim_start_matches('/')),
                None => PathBuf::from(value),
            };
            path.is_absolute().then_some(path)
        })
    });
    Some(from_file.unwrap_or_else(|| home.join(fallback)))
}

/// Whether Sofa runs inside a Flatpak.
pub fn is_flatpak() -> bool {
    std::path::Path::new("/.flatpak-info").exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_absolute_folders_from_the_environment_count() {
        assert_eq!(absolute(Some("/home/u".into())), Some(PathBuf::from("/home/u")));
        for other in ["", "home/u", "./x", "~"] {
            assert_eq!(absolute(Some(other.into())), None, "{other:?}");
        }
        assert_eq!(absolute(None), None);
    }
}
