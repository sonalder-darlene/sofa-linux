//! Clearing browsing data around a run: which web engine profile Sofa uses, what goes when Sofa starts and closes
//! with "Clear browsing data on exit" on, and the removal of profiles left behind (`sofa_core::clearing`).
//!
//! Anything else Sofa keeps about browsing belongs in [`forget`], so that it goes on exit too.

use std::path::PathBuf;

use sofa_core::clearing;
use sofa_core::library::Library;
use sofa_core::resume::ResumePoints;
use sofa_core::settings::{KeyFile, SESSION, SETTINGS};

use crate::paths;
use crate::resume_object::RESUME_FILE;

/// The engine's folder for its profiles, inside Sofa's data and cache folders.
const ENGINE_DIR: &str = "QtWebEngine";

fn settings() -> KeyFile {
    KeyFile::load(paths::config_dir().map(|d| d.join("settings.conf")), SETTINGS)
}

fn session() -> KeyFile {
    KeyFile::load(paths::state_dir().map(|d| d.join("session.conf")), SESSION)
}

fn clears_on_exit() -> bool {
    settings().get("clear_on_exit") == "true"
}

/// The number of the profile `session` says is in use.
pub fn generation(session: &KeyFile) -> u32 {
    session.get("profile").parse().unwrap_or(0)
}

/// Run once Sofa knows it is the only one running, before the web engine opens a profile: the storage name of the
/// profile to use, `base` or one counted up from it.
///
/// Profiles left behind by clearing are removed here. With "Clear browsing data on exit" on, so is everything the
/// last run kept, in case it never closed properly: no tab, page or site data of it comes back.
pub fn at_start(base: &str) -> String {
    let mut session = session();
    let generation = generation(&session);
    if clears_on_exit() {
        forget(&mut session);
        remove_profiles(base, None);
    } else {
        remove_profiles(base, Some(generation));
    }
    clearing::profile_name(base, generation)
}

/// Run when Sofa closes, once its window and the engine's profiles are gone: with "Clear browsing data on exit" on,
/// what the run kept goes, and the profile's folders with it.
pub fn at_exit(base: &str) {
    if clears_on_exit() {
        forget(&mut session());
        remove_profiles(base, None);
    }
}

/// Forgets what Sofa itself keeps about browsing: the tab list, the page left off, where videos were stopped, and
/// history.
fn forget(session: &mut KeyFile) {
    for key in ["tabs", "last_page"] {
        if let Err(error) = session.set(key, "") {
            eprintln!("sofa-tv-browser: the session could not be cleared: {error}");
        }
    }
    let resume_points = paths::state_dir().map(|d| d.join(RESUME_FILE)).filter(|path| path.exists());
    if let Some(path) = resume_points
        && let Err(error) = ResumePoints::load(Some(path)).clear()
    {
        eprintln!("sofa-tv-browser: the places in videos could not be cleared: {error}");
    }
    let Some(database) = paths::data_dir().map(|d| d.join("library.db")).filter(|path| path.exists()) else { return };
    if let Err(error) = Library::open(&database).and_then(|library| library.clear_history()) {
        eprintln!("sofa-tv-browser: history could not be cleared: {error}");
    }
}

/// Removes the folders of `base`'s profiles, all but the one numbered `keep` (`None`: every one), from the engine's
/// data and cache folders.
pub fn remove_profiles(base: &str, keep: Option<u32>) {
    let folders: [Option<PathBuf>; 2] = [paths::data_dir(), paths::cache_dir()];
    for dir in folders.into_iter().flatten() {
        if let Err(error) = clearing::remove_profiles(&dir.join(ENGINE_DIR), base, keep) {
            eprintln!("sofa-tv-browser: old browsing data could not be removed: {error}");
        }
    }
}
