//! Files that more than one Sofa process writes: a web app's window runs in a process of its own, beside the
//! browser, and both keep the same settings, site lists and places in videos.
//!
//! Each process reads such a file once and keeps it in memory. Writing that copy back whole would undo what the other
//! process wrote in the meantime: a site switched in one window would come back in the other, places in videos
//! forgotten by "Clear browsing data" would be written again. So before each write the file is read again and this
//! process's own changes since it last read or wrote it are made on top of what it holds now ([`merge_map`],
//! [`merge_set`]). A change whose write failed stays a change, and goes with the next write.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

/// What the file at `path` holds now: `Some("")` for a missing file, `None` when it is there but can't be read (the
/// copy in memory is kept then).
pub(crate) fn read_now(path: &Path) -> Option<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Some(String::new()),
        Err(_) => None,
    }
}

/// `theirs`, what the file holds now, with the changes `ours` made since `base` (what this process last read or
/// wrote) made again on top: what it set, set; what it removed, removed. What it left alone stays as `theirs` has it.
pub(crate) fn merge_map<K: Ord + Clone, V: PartialEq + Clone>(
    base: &BTreeMap<K, V>,
    ours: &BTreeMap<K, V>,
    mut theirs: BTreeMap<K, V>,
) -> BTreeMap<K, V> {
    for (key, value) in ours {
        if base.get(key) != Some(value) {
            theirs.insert(key.clone(), value.clone());
        }
    }
    for key in base.keys() {
        if !ours.contains_key(key) {
            theirs.remove(key);
        }
    }
    theirs
}

/// [`merge_map`] for a set: what `ours` added since `base` is added to `theirs`, what it took out is taken out.
pub(crate) fn merge_set<T: Ord + Clone>(
    base: &BTreeSet<T>,
    ours: &BTreeSet<T>,
    mut theirs: BTreeSet<T>,
) -> BTreeSet<T> {
    theirs.extend(ours.difference(base).cloned());
    for gone in base.difference(ours) {
        theirs.remove(gone);
    }
    theirs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    fn map(items: &[(&str, &str)]) -> BTreeMap<String, String> {
        items.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
    }

    #[test]
    fn changes_on_both_sides_are_all_kept() {
        let base = set(&["a", "b", "c"]);
        // This process added "d" and took "b" out; the other one added "e" and took "c" out.
        let ours = set(&["a", "c", "d"]);
        let theirs = set(&["a", "b", "e"]);
        assert_eq!(merge_set(&base, &ours, theirs), set(&["a", "d", "e"]));
    }

    #[test]
    fn what_this_process_left_alone_follows_the_file() {
        let base = set(&["a", "b"]);
        // The file was emptied elsewhere (cleared); this process changed nothing: nothing comes back.
        assert_eq!(merge_set(&base, &base.clone(), BTreeSet::new()), BTreeSet::new());
        // It added one thing meanwhile: only that one is written.
        assert_eq!(merge_set(&base, &set(&["a", "b", "new"]), BTreeSet::new()), set(&["new"]));
    }

    #[test]
    fn values_set_or_removed_here_win_and_the_others_follow_the_file() {
        let base = map(&[("player", "vlc"), ("speed", "2"), ("gone", "x")]);
        let ours = map(&[("player", "mpv"), ("speed", "2")]);
        let theirs = map(&[("player", "vlc"), ("speed", "3"), ("gone", "x"), ("other", "y")]);
        assert_eq!(merge_map(&base, &ours, theirs), map(&[("player", "mpv"), ("speed", "3"), ("other", "y")]));
    }

    #[test]
    fn a_missing_file_reads_as_empty_and_a_folder_as_unreadable() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("sofa-shared-file-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        assert_eq!(read_now(&dir.join("never-written")).as_deref(), Some(""));
        assert_eq!(read_now(&dir), None);
        std::fs::remove_dir(&dir)
    }
}
