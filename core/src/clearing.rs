//! Clearing browsing data: which of the web engine's profile folders is in use, and which are left over.
//!
//! The engine can't empty a profile's site storage while it runs. So clearing gives Sofa a new, empty profile under
//! the next name, and the folders of the profiles before it are removed once nothing uses them: a little later, when
//! Sofa closes, and again at the next start in case it never got that far.
//!
//! Profile folders are named `<base>` for the first one and `<base>-<number>` after each clearing. Only folders with
//! such a name are ever removed; anything else in the engine's folder is left alone.

use std::io;
use std::path::Path;

/// The storage name of the profile numbered `generation`: `base` itself for 0, then `base-1`, `base-2` …
///
/// # Examples
///
/// ```
/// use sofa_core::clearing::profile_name;
///
/// assert_eq!(profile_name("default", 0), "default");
/// assert_eq!(profile_name("default", 3), "default-3");
/// ```
#[must_use]
pub fn profile_name(base: &str, generation: u32) -> String {
    if generation == 0 { base.to_owned() } else { format!("{base}-{generation}") }
}

/// The number of the profile a folder called `name` belongs to, or `None` when it isn't one of `base`'s.
///
/// Only the exact names [`profile_name`] gives count: no sign, no leading zero, no spaces.
#[must_use]
pub fn generation_of(base: &str, name: &str) -> Option<u32> {
    if name == base {
        return Some(0);
    }
    let digits = name.strip_prefix(base)?.strip_prefix('-')?;
    let generation: u32 = digits.parse().ok()?;
    (generation != 0 && profile_name(base, generation) == name).then_some(generation)
}

/// The number of the profile after `generation`. It starts again at 1 after the last number, which no one reaches.
#[must_use]
pub fn next_generation(generation: u32) -> u32 {
    generation.checked_add(1).unwrap_or(1)
}

/// Removes the profile folders of `base` in `dir`, all but the one numbered `keep` (`None`: every one). Returns how
/// many went. A missing `dir` has nothing to remove. A link with a profile's name is removed as a link: what it
/// points at is never followed.
///
/// # Errors
///
/// `dir` can't be listed, or a folder can't be removed; the folders after it are still tried, and the first error
/// is the one returned.
pub fn remove_profiles(dir: &Path, base: &str, keep: Option<u32>) -> io::Result<usize> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    let mut removed = 0;
    let mut first_error = None;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                first_error.get_or_insert(error);
                continue;
            }
        };
        let name = entry.file_name();
        let Some(generation) = name.to_str().and_then(|name| generation_of(base, name)) else { continue };
        if Some(generation) == keep {
            continue;
        }
        let path = entry.path();
        let gone = match entry.file_type() {
            Ok(kind) if kind.is_dir() => std::fs::remove_dir_all(&path),
            Ok(_) => std::fs::remove_file(&path),
            Err(error) => Err(error),
        };
        match gone {
            Ok(()) => removed += 1,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    first_error.map_or(Ok(removed), Err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A folder of its own for one test, removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> io::Result<Self> {
            let dir = std::env::temp_dir().join(format!("sofa-clearing-test-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&dir)?;
            Ok(Self(dir))
        }

        fn folder(&self, name: &str) -> io::Result<PathBuf> {
            let dir = self.0.join(name);
            std::fs::create_dir_all(dir.join("Local Storage"))?;
            std::fs::write(dir.join("Cookies"), b"kept")?;
            Ok(dir)
        }

        fn names(&self) -> io::Result<Vec<String>> {
            let mut names: Vec<String> = std::fs::read_dir(&self.0)?
                .map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned()))
                .collect::<io::Result<_>>()?;
            names.sort();
            Ok(names)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn names_count_up_from_the_base() {
        assert_eq!(profile_name("default", 0), "default");
        assert_eq!(profile_name("default", 1), "default-1");
        assert_eq!(profile_name("default", 12), "default-12");
    }

    #[test]
    fn only_exact_profile_names_have_a_number() {
        assert_eq!(generation_of("default", "default"), Some(0));
        assert_eq!(generation_of("default", "default-1"), Some(1));
        assert_eq!(generation_of("default", "default-40"), Some(40));
        for other in [
            "default-0",
            "default-01",
            "default-+1",
            "default--1",
            "default- 1",
            "default-1 ",
            "default-",
            "default-x",
            "default1",
            "defaults",
            "Default",
            "",
            "..",
            "default-99999999999",
            "other",
            "default-1/..",
        ] {
            assert_eq!(generation_of("default", other), None, "{other:?}");
        }
    }

    #[test]
    fn a_name_and_its_number_round_trip() {
        for generation in [0, 1, 9, 10, 4_000_000_000] {
            assert_eq!(generation_of("default", &profile_name("default", generation)), Some(generation));
        }
    }

    #[test]
    fn the_next_number_never_goes_back_to_the_first_profile() {
        assert_eq!(next_generation(0), 1);
        assert_eq!(next_generation(7), 8);
        assert_eq!(next_generation(u32::MAX), 1);
    }

    #[test]
    fn old_profiles_go_and_the_one_in_use_stays() -> io::Result<()> {
        let scratch = Scratch::new("old")?;
        scratch.folder("default")?;
        scratch.folder("default-1")?;
        let kept = scratch.folder("default-2")?;
        assert_eq!(remove_profiles(&scratch.0, "default", Some(2))?, 2);
        assert_eq!(scratch.names()?, ["default-2"]);
        assert_eq!(std::fs::read(kept.join("Cookies"))?, b"kept");
        Ok(())
    }

    #[test]
    fn every_profile_goes_when_none_is_kept() -> io::Result<()> {
        let scratch = Scratch::new("all")?;
        scratch.folder("default")?;
        scratch.folder("default-5")?;
        assert_eq!(remove_profiles(&scratch.0, "default", None)?, 2);
        assert!(scratch.names()?.is_empty());
        Ok(())
    }

    #[test]
    fn anything_that_is_not_a_profile_is_left_alone() -> io::Result<()> {
        let scratch = Scratch::new("others")?;
        for name in ["default-0", "defaults", "default-1.bak", "other", "default-x"] {
            scratch.folder(name)?;
        }
        std::fs::write(scratch.0.join("notes.txt"), b"mine")?;
        assert_eq!(remove_profiles(&scratch.0, "default", None)?, 0);
        assert_eq!(scratch.names()?.len(), 6);
        Ok(())
    }

    #[test]
    fn a_link_named_like_a_profile_is_removed_without_touching_its_target() -> io::Result<()> {
        let scratch = Scratch::new("link")?;
        let outside = scratch.folder("other")?;
        std::os::unix::fs::symlink(&outside, scratch.0.join("default-3"))?;
        assert_eq!(remove_profiles(&scratch.0, "default", Some(4))?, 1);
        assert_eq!(scratch.names()?, ["other"]);
        assert_eq!(std::fs::read(outside.join("Cookies"))?, b"kept");
        Ok(())
    }

    #[test]
    fn a_missing_folder_has_nothing_to_remove() -> io::Result<()> {
        let scratch = Scratch::new("missing")?;
        assert_eq!(remove_profiles(&scratch.0.join("never-made"), "default", None)?, 0);
        Ok(())
    }
}
