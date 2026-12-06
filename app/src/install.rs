//! Where Sofa's own files are once it is installed, found from where the program is, so the same build works under
//! any prefix (`~/.local`, `/usr/local`, `/usr`).

use std::path::{Path, PathBuf};

/// The way from the program's folder to the QML modules built with Sofa (KDE's TV components, where the system has
/// none). The build names the library folder it installs them to (`lib`, `lib64`, `lib/<machine>`); this default
/// suits a plain `lib`.
const PRIVATE_QML_DIR: &str = match option_env!("SOFA_PRIVATE_QML_DIR") {
    Some(dir) => dir,
    None => "../lib/sofa-tv-browser/qml",
};

/// The folder of QML modules that only Sofa looks in, when this install has one.
#[must_use]
pub fn private_qml_dir() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    // Resolved, so the QML engine gets a path without `..`; missing when the system's own modules are used.
    std::fs::canonicalize(beside(&program, PRIVATE_QML_DIR)?).ok().filter(|dir| dir.is_dir())
}

/// `relative` taken from the folder `program` is in.
fn beside(program: &Path, relative: &str) -> Option<PathBuf> {
    Some(program.parent()?.join(relative))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_is_taken_from_the_programs_folder() {
        let dir = beside(Path::new("/usr/bin/sofa-tv-browser"), "../lib64/sofa-tv-browser/qml");
        assert_eq!(dir, Some(PathBuf::from("/usr/bin/../lib64/sofa-tv-browser/qml")));
    }

    #[test]
    fn a_program_without_a_folder_has_none() {
        assert_eq!(beside(Path::new("/"), "../lib/sofa-tv-browser/qml"), None);
    }

    #[test]
    fn the_way_set_at_build_time_stays_inside_the_prefix() {
        assert!(PRIVATE_QML_DIR.starts_with("../"), "{PRIVATE_QML_DIR}");
        assert!(PRIVATE_QML_DIR.ends_with("/sofa-tv-browser/qml"), "{PRIVATE_QML_DIR}");
    }
}
