//! Downloads: the rules around the files a page hands over.
//!
//! The engine does the downloading; this module names the files safely, says sizes and times the way the Downloads
//! screen shows them, picks an icon by the kind of file, and keeps the list of what was downloaded between runs.
//! Only [`load`] and [`save`] touch the disk.

use std::collections::HashSet;
use std::io;
use std::path::Path;

/// The longest file name given to a download, in characters.
const NAME_MAX: usize = 120;
/// The longest file name given to a download, in bytes: file systems take 255, and " (9999)" may still be added.
const NAME_BYTES_MAX: usize = 240;

/// How many downloads the list keeps between runs: the newest ones.
pub const LIST_MAX: usize = 200;

/// A file name that is safe to create in the download folder from the name a site suggests: no folders, no control
/// characters or characters some file systems refuse, no leading dot (a hidden file), not empty, and not too long
/// (the extension is kept when the name is cut).
#[must_use]
pub fn safe_file_name(suggested: &str) -> String {
    let last = suggested.rsplit(['/', '\\']).next().unwrap_or_default();
    let kept: String = last.chars().filter(|c| !c.is_control() && !"<>:\"|?*".contains(*c)).collect();
    let name = kept.trim().trim_start_matches('.').trim();
    if name.is_empty() {
        return "download".to_owned();
    }
    if name.chars().count() <= NAME_MAX && name.len() <= NAME_BYTES_MAX {
        return name.to_owned();
    }
    let extension = match name.rsplit_once('.') {
        Some((base, ext)) if !base.is_empty() => prefix(ext, 12, NAME_BYTES_MAX),
        _ => "",
    };
    let cut = if extension.is_empty() {
        prefix(name, NAME_MAX, NAME_BYTES_MAX).to_owned()
    } else {
        let base = prefix(name, NAME_MAX - 1 - extension.chars().count(), NAME_BYTES_MAX - 1 - extension.len());
        format!("{base}.{extension}")
    };
    // Cut after a space, the name would lose it the next time it is checked, and no longer match its own file.
    cut.trim_end().to_owned()
}

/// The longest start of `text` that is at most `chars` characters and `bytes` bytes long.
fn prefix(text: &str, chars: usize, bytes: usize) -> &str {
    let end = text
        .char_indices()
        .map(|(i, c)| i + c.len_utf8())
        .take(chars)
        .take_while(|end| *end <= bytes)
        .last()
        .unwrap_or(0);
    &text[..end]
}

/// `name`, or the first of "name (1).ext", "name (2).ext"… that isn't `taken`, so a download never writes over a
/// file that is there.
#[must_use]
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_owned();
    }
    let (base, extension) = match name.rsplit_once('.') {
        Some((base, ext)) if !base.is_empty() => (base, format!(".{ext}")),
        _ => (name, String::new()),
    };
    (1..10_000)
        .map(|n| format!("{base} ({n}){extension}"))
        .find(|candidate| !taken(candidate))
        .unwrap_or_else(|| name.to_owned())
}

/// A size for people: "512 B", "1.5 KB", "12 MB".
#[must_use]
pub fn size_text(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let units = ["KB", "MB", "GB", "TB"];
    // Sizes shown to people: the rounding of a float is all that is wanted.
    #[allow(clippy::cast_precision_loss)]
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if value < 10.0 { format!("{value:.1} {}", units[unit]) } else { format!("{value:.0} {}", units[unit]) }
}

/// A time left for people: "1:05", or "2:03:45" from an hour on.
#[must_use]
pub fn time_text(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// The seconds a download still needs at `speed` bytes a second; `None` when its size or speed isn't known.
#[must_use]
pub fn seconds_left(total: u64, received: u64, speed: u64) -> Option<u64> {
    (total > 0 && speed > 0).then(|| total.saturating_sub(received) / speed)
}

/// The icon (a name of the desktop's icon theme) for a downloaded file, by its type and its name's ending.
#[must_use]
pub fn icon(name: &str, mime: &str) -> &'static str {
    let extension = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    let ends = |list: &[&str]| list.contains(&extension.as_str());
    if mime.starts_with("video/") || ends(&["mp4", "mkv", "webm", "avi", "mov", "m4v", "ts"]) {
        "video-x-generic"
    } else if mime.starts_with("audio/") || ends(&["mp3", "flac", "ogg", "opus", "m4a", "wav"]) {
        "audio-x-generic"
    } else if mime.starts_with("image/") {
        "image-x-generic"
    } else if ends(&["zip", "7z", "rar", "tar", "gz", "xz", "bz2", "zst"]) {
        "package-x-generic"
    } else if mime.starts_with("text/") || ends(&["pdf", "txt", "epub", "doc", "docx", "odt"]) {
        "x-office-document"
    } else {
        "unknown"
    }
}

/// How a download that is over ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The whole file is there.
    Done,
    /// It stopped; the engine's words for why.
    Failed(String),
}

/// A download that is over, as the list keeps it between runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// The file's name in the download folder.
    pub name: String,
    /// The folder it was saved to.
    pub folder: String,
    /// The address it came from.
    pub url: String,
    /// Its type, as the site said ("" when it didn't).
    pub mime: String,
    /// Its size in bytes (what arrived, for a failed one).
    pub bytes: u64,
    /// How it ended.
    pub outcome: Outcome,
}

fn escape(field: &str) -> String {
    let mut out = String::with_capacity(field.len());
    for c in field.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            _ => out.push(c),
        }
    }
    out
}

fn unescape(field: &str) -> String {
    let mut out = String::with_capacity(field.len());
    let mut chars = field.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

impl Record {
    /// The record as one line of the list file: its fields with tabs between them.
    fn line(&self) -> String {
        let (state, reason) = match &self.outcome {
            Outcome::Done => ("done", ""),
            Outcome::Failed(reason) => ("failed", reason.as_str()),
        };
        let bytes = self.bytes.to_string();
        [self.name.as_str(), &self.folder, &self.url, &self.mime, &bytes, state, reason].map(escape).join("\t")
    }

    /// Reads a line of the list file; `None` for a line that isn't a record (a file name that isn't safe counts).
    fn parse(line: &str) -> Option<Self> {
        let fields: Vec<String> = line.split('\t').map(unescape).collect();
        let [name, folder, url, mime, bytes, state, reason] = <[String; 7]>::try_from(fields).ok()?;
        if name.is_empty() || safe_file_name(&name) != name || !folder.starts_with('/') {
            return None;
        }
        let outcome = match state.as_str() {
            "done" => Outcome::Done,
            "failed" => Outcome::Failed(reason),
            _ => return None,
        };
        Some(Self { name, folder, url, mime, bytes: bytes.parse().ok()?, outcome })
    }
}

/// The list as the text of its file, newest first, at most [`LIST_MAX`] records.
#[must_use]
pub fn to_text(records: &[Record]) -> String {
    records.iter().take(LIST_MAX).map(|r| r.line() + "\n").collect()
}

/// The records in the text of a list file; lines that aren't records are left out.
#[must_use]
pub fn from_text(text: &str) -> Vec<Record> {
    text.lines().filter_map(Record::parse).take(LIST_MAX).collect()
}

/// The list kept in `file`; empty when there is none yet.
///
/// # Errors
///
/// When the file is there and can't be read.
pub fn load(file: &Path) -> io::Result<Vec<Record>> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(from_text(&text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// The list to write when this process's list went from `base` to `ours` and the file now holds `theirs`: a web
/// app's window is a process of its own and keeps its downloads in the same file. A record is the file it names (its
/// folder and name). Records another process added (in `theirs`, never in `base`) come first, as the newest; then
/// `ours`, without the records `base` and `ours` share that another process took out of `theirs`. What `base` had
/// and `ours` hasn't was removed here and stays out.
#[must_use]
pub fn merge(base: &[Record], ours: &[Record], theirs: Vec<Record>) -> Vec<Record> {
    let names = |records: &[Record]| -> HashSet<(String, String)> {
        records.iter().map(|r| (r.folder.clone(), r.name.clone())).collect()
    };
    let is_in = |set: &HashSet<(String, String)>, r: &Record| set.contains(&(r.folder.clone(), r.name.clone()));
    let (in_base, in_ours, in_theirs) = (names(base), names(ours), names(&theirs));
    let mut merged: Vec<Record> = theirs.into_iter().filter(|r| !is_in(&in_base, r) && !is_in(&in_ours, r)).collect();
    merged.extend(ours.iter().filter(|r| !is_in(&in_base, r) || is_in(&in_theirs, r)).cloned());
    merged
}

/// Writes the list to `file` (through a file beside it, so a crash half-way leaves the old list), readable by the
/// user alone: it says what was downloaded from where.
///
/// # Errors
///
/// When the file or its folder can't be written.
pub fn save(file: &Path, records: &[Record]) -> io::Result<()> {
    crate::settings::write_replacing(file, to_text(records).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_suggested_name_becomes_a_safe_file_name() {
        assert_eq!(safe_file_name("report.pdf"), "report.pdf");
        assert_eq!(safe_file_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_file_name("C:\\Users\\x\\a.txt"), "a.txt");
        assert_eq!(safe_file_name("  .bashrc "), "bashrc");
        assert_eq!(safe_file_name("a<b>:\"c|d?e*.txt\u{7}\n"), "abcde.txt");
        assert_eq!(safe_file_name(""), "download");
        assert_eq!(safe_file_name("..."), "download");
        assert_eq!(safe_file_name("dir/"), "download");
        assert_eq!(safe_file_name("été à la mer.jpg"), "été à la mer.jpg");
        let long = format!("{}.tar", "é".repeat(300));
        let cut = safe_file_name(&long);
        assert_eq!(cut.chars().count(), 120);
        assert!(cut.ends_with(".tar"));
        assert_eq!(safe_file_name(&"x".repeat(300)).chars().count(), 120);
    }

    #[test]
    fn a_long_name_in_a_script_of_wide_letters_fits_a_file_system() {
        // 120 characters of three or four bytes each are more than the 255 bytes a file name may have.
        for long in
            [format!("{}.pdf", "日本語".repeat(50)), "\u{1F600}".repeat(130), format!("{}.mp4", "ü".repeat(130))]
        {
            let cut = safe_file_name(&long);
            assert!(cut.len() <= NAME_BYTES_MAX && cut.chars().count() <= NAME_MAX, "{cut}");
            assert!(free_name(&cut, |n| n == cut).len() <= 255);
            assert_eq!(safe_file_name(&cut), cut);
        }
        assert!(safe_file_name(&format!("{}.pdf", "日本語".repeat(50))).ends_with("語.pdf"));
    }

    #[test]
    fn a_cut_name_is_kept_as_it_is_when_checked_again() {
        // A list record or a file to delete is only taken when its name is a safe name already.
        for long in [format!("{} tail", "x".repeat(119)), format!("{}.abcdefghijk lmn", "x".repeat(200))] {
            let cut = safe_file_name(&long);
            assert_eq!(safe_file_name(&cut), cut, "{long}");
        }
    }

    #[test]
    fn a_name_that_is_taken_gets_a_number() {
        let taken = |n: &str| ["a.txt", "a (1).txt", "b", ".x"].contains(&n);
        assert_eq!(free_name("c.txt", taken), "c.txt");
        assert_eq!(free_name("a.txt", taken), "a (2).txt");
        assert_eq!(free_name("b", taken), "b (1)");
        assert_eq!(free_name(".x", taken), ".x (1)");
        assert_eq!(free_name("a.tar.gz", |n| n == "a.tar.gz"), "a.tar (1).gz");
    }

    #[test]
    fn sizes_and_times_read_well() {
        assert_eq!(size_text(0), "0 B");
        assert_eq!(size_text(1023), "1023 B");
        assert_eq!(size_text(1024), "1.0 KB");
        assert_eq!(size_text(1536), "1.5 KB");
        assert_eq!(size_text(10 * 1024), "10 KB");
        assert_eq!(size_text(29_687_807), "28 MB");
        assert_eq!(size_text(3 * 1024 * 1024 * 1024), "3.0 GB");
        assert_eq!(size_text(u64::MAX), "16777216 TB");
        assert_eq!(time_text(0), "0:00");
        assert_eq!(time_text(65), "1:05");
        assert_eq!(time_text(7425), "2:03:45");
        assert_eq!(seconds_left(1000, 400, 100), Some(6));
        assert_eq!(seconds_left(0, 400, 100), None);
        assert_eq!(seconds_left(1000, 400, 0), None);
        assert_eq!(seconds_left(1000, 2000, 100), Some(0));
    }

    #[test]
    fn the_icon_follows_the_kind_of_file() {
        assert_eq!(icon("film.MKV", ""), "video-x-generic");
        assert_eq!(icon("x", "video/mp4"), "video-x-generic");
        assert_eq!(icon("song.flac", "application/octet-stream"), "audio-x-generic");
        assert_eq!(icon("p.bin", "image/png"), "image-x-generic");
        assert_eq!(icon("a.tar.gz", ""), "package-x-generic");
        assert_eq!(icon("doc.pdf", ""), "x-office-document");
        assert_eq!(icon("notes", "text/plain"), "x-office-document");
        assert_eq!(icon("thing", ""), "unknown");
    }

    fn record(name: &str, outcome: Outcome) -> Record {
        Record {
            name: name.to_owned(),
            folder: "/home/u/Downloads".to_owned(),
            url: "https://example.com/get?a=1\tb".to_owned(),
            mime: "text/plain".to_owned(),
            bytes: 42,
            outcome,
        }
    }

    #[test]
    fn the_list_survives_its_file() {
        let list =
            [record("a b.txt", Outcome::Done), record("c\\d.bin", Outcome::Failed("lost\nthe \\ network".to_owned()))];
        // (A backslash can't be in a safe name: that record is dropped on reading.)
        assert_eq!(from_text(&to_text(&list)), [list[0].clone()]);
        let list = [record("a.txt", Outcome::Failed("lost\nthe \\ network\t".to_owned())), list[0].clone()];
        assert_eq!(from_text(&to_text(&list)), list);
        // Lines that aren't records are left out: too few fields, an unknown state, a name with a folder in it, a
        // folder that isn't a full path, a size that isn't a number.
        for bad in [
            "a.txt\t/d\tu\tm\t1\tdone",
            "a.txt\t/d\tu\tm\t1\tgone\t",
            "../a.txt\t/d\tu\tm\t1\tdone\t",
            "a.txt\td\tu\tm\t1\tdone\t",
            "a.txt\t/d\tu\tm\tx\tdone\t",
            "",
        ] {
            assert_eq!(from_text(bad), [], "{bad}");
        }
        let many: Vec<Record> = (0..LIST_MAX + 5).map(|n| record(&format!("{n}.txt"), Outcome::Done)).collect();
        assert_eq!(from_text(&to_text(&many)).len(), LIST_MAX);
    }

    #[test]
    fn the_list_is_kept_in_a_file() -> io::Result<()> {
        let folder = std::env::temp_dir().join(format!("sofa-downloads-{}", std::process::id()));
        let file = folder.join("downloads.list");
        assert_eq!(load(&file)?, []);
        let list = [record("a.txt", Outcome::Done)];
        save(&file, &list)?;
        assert_eq!(load(&file)?, list);
        // What was downloaded from where is browsing data: the file is the user's alone.
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(std::fs::metadata(&file)?.permissions().mode() & 0o777, 0o600);
        std::fs::remove_file(&file)?;
        std::fs::remove_dir(&folder)?;
        Ok(())
    }

    #[test]
    fn two_processes_keep_each_others_downloads() {
        let names = |records: &[Record]| records.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
        let (old, gone, kept) =
            (record("old.txt", Outcome::Done), record("gone.txt", Outcome::Done), record("kept.txt", Outcome::Done));
        // Both read [kept, gone, old]. The other process added "app.txt" and deleted "old.txt"; this one added
        // "new.txt" and deleted "gone.txt".
        let base = [kept.clone(), gone.clone(), old];
        let ours = [record("new.txt", Outcome::Done), kept.clone()];
        let theirs = vec![record("app.txt", Outcome::Done), kept, gone];
        let merged = merge(&base, &ours, theirs);
        assert_eq!(names(&merged), ["app.txt", "new.txt", "kept.txt"]);
        // Written again with nothing new on either side, the other process's download stays.
        let again = merge(&ours, &ours, merged.clone());
        assert_eq!(names(&again), names(&merged));
        // The same name in another folder is another file.
        let mut elsewhere = record("new.txt", Outcome::Done);
        elsewhere.folder = "/media/usb".to_owned();
        let mut theirs = ours.to_vec();
        theirs.insert(0, elsewhere);
        assert_eq!(names(&merge(&ours, &ours, theirs)), ["new.txt", "new.txt", "kept.txt"]);
    }
}
