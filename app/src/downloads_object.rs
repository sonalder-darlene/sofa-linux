//! `DownloadFiles`, the QML singleton behind downloads: the Downloads folder, safe file names in it, the texts of
//! the Downloads screen, and the list of finished downloads kept between runs. The engine does the downloading.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        /// The files of downloads.
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        type DownloadFiles = super::DownloadFilesRust;

        /// The folder downloads are saved to (the user's Downloads folder), made when missing; "" when there is
        /// none to be had.
        #[qinvokable]
        fn folder(&self) -> QString;
        /// That folder as people write it (`~/Downloads`).
        #[qinvokable]
        #[cxx_name = "folderLabel"]
        fn folder_label(&self) -> QString;
        /// A safe file name for a download the site calls `suggested`, that no file in `folder` has, nor a
        /// download on its way (`reserved`: their names, one a line).
        #[qinvokable]
        #[cxx_name = "freeName"]
        fn free_name(&self, folder: &QString, suggested: &QString, reserved: &QString) -> QString;
        /// A size in bytes for people ("12 MB").
        #[qinvokable]
        #[cxx_name = "sizeText"]
        fn size_text(&self, bytes: f64) -> QString;
        /// The time a download still needs ("1:05") at `speed` bytes a second; "" when it can't be told.
        #[qinvokable]
        #[cxx_name = "timeLeft"]
        fn time_left(&self, total: f64, received: f64, speed: f64) -> QString;
        /// The theme icon for a file of this name and type.
        #[qinvokable]
        fn icon(&self, name: &QString, mime: &QString) -> QString;
        /// The site an address is on ("" for an address without one).
        #[qinvokable]
        fn host(&self, url: &QString) -> QString;
        /// Whether the file `name` is in `folder`.
        #[qinvokable]
        fn exists(&self, folder: &QString, name: &QString) -> bool;
        /// Deletes the file `name` in `folder`. True when it is gone (also when it already was).
        #[qinvokable]
        #[cxx_name = "deleteFile"]
        fn delete_file(&self, folder: &QString, name: &QString) -> bool;
        /// The downloads kept from earlier runs, newest first, as JSON:
        /// `[{"name", "folder", "url", "mime", "bytes", "failed": bool, "error"}]`.
        #[qinvokable]
        fn list(&self) -> QString;
        /// Keeps `list` (the same JSON) for the next run.
        #[qinvokable]
        #[cxx_name = "keepList"]
        fn keep_list(&self, list: &QString);
    }
}

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use cxx_qt_lib::QString;
use serde_json::{Value, json};
use sofa_core::downloads::{self, Outcome, Record};
use sofa_core::sites;

use crate::paths;

/// State behind [`qobject::DownloadFiles`]: the folder and the list file are read when asked. A web app's window,
/// a process of its own, keeps its downloads in the same list, so the list as the screen last had it is kept here:
/// what changed since then is what this process changed, and only that is written over the file.
#[derive(Debug, Default)]
pub struct DownloadFilesRust {
    known: RefCell<Vec<Record>>,
}

fn list_file() -> Option<PathBuf> {
    paths::data_dir().map(|dir| dir.join("downloads.list"))
}

/// The file `name` in `folder`, when `name` is a plain file name (nothing leaves the folder).
fn file_in(folder: &QString, name: &QString) -> Option<PathBuf> {
    let (folder, name) = (String::from(folder), String::from(name));
    (folder.starts_with('/') && !name.is_empty() && downloads::safe_file_name(&name) == name)
        .then(|| Path::new(&folder).join(name))
}

/// A whole number of bytes from QML's number.
fn bytes(value: f64) -> u64 {
    // Not negative and not past what a float holds exactly: the cast keeps the value.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    if value.is_finite() && value > 0.0 { value.min(9.0e15) as u64 } else { 0 }
}

fn record(value: &Value) -> Option<Record> {
    let text = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let name = text("name");
    if name.is_empty() {
        return None;
    }
    let failed = value.get("failed").and_then(Value::as_bool).unwrap_or(false);
    Some(Record {
        name,
        folder: text("folder"),
        url: text("url"),
        mime: text("mime"),
        bytes: value.get("bytes").and_then(Value::as_f64).map_or(0, bytes),
        outcome: if failed { Outcome::Failed(text("error")) } else { Outcome::Done },
    })
}

impl qobject::DownloadFiles {
    fn folder(&self) -> QString {
        let Some(dir) = paths::downloads_dir() else { return QString::from("") };
        if let Err(error) = std::fs::create_dir_all(&dir) {
            eprintln!("sofa-tv-browser: the Downloads folder could not be made: {error}");
            return QString::from("");
        }
        QString::from(dir.to_string_lossy().as_ref())
    }

    fn folder_label(&self) -> QString {
        let Some(dir) = paths::downloads_dir() else { return QString::from("") };
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let label = match home.and_then(|home| dir.strip_prefix(home).ok().map(Path::to_path_buf)) {
            Some(rest) => format!("~/{}", rest.display()),
            None => dir.display().to_string(),
        };
        QString::from(label.as_str())
    }

    fn free_name(&self, folder: &QString, suggested: &QString, reserved: &QString) -> QString {
        let folder = PathBuf::from(String::from(folder));
        let reserved = String::from(reserved);
        let safe = downloads::safe_file_name(&String::from(suggested));
        let name = downloads::free_name(&safe, |candidate| {
            reserved.lines().any(|r| r == candidate) || folder.join(candidate).symlink_metadata().is_ok()
        });
        QString::from(name.as_str())
    }

    fn size_text(&self, size: f64) -> QString {
        QString::from(downloads::size_text(bytes(size)).as_str())
    }

    fn time_left(&self, total: f64, received: f64, speed: f64) -> QString {
        let left = downloads::seconds_left(bytes(total), bytes(received), bytes(speed));
        QString::from(left.map(downloads::time_text).unwrap_or_default().as_str())
    }

    fn icon(&self, name: &QString, mime: &QString) -> QString {
        QString::from(downloads::icon(&String::from(name), &String::from(mime)))
    }

    fn host(&self, url: &QString) -> QString {
        QString::from(sites::host_of(&String::from(url)).unwrap_or_default().as_str())
    }

    fn exists(&self, folder: &QString, name: &QString) -> bool {
        file_in(folder, name).is_some_and(|file| file.is_file())
    }

    fn delete_file(&self, folder: &QString, name: &QString) -> bool {
        let Some(file) = file_in(folder, name) else { return false };
        match std::fs::remove_file(&file) {
            Ok(()) => true,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
            Err(error) => {
                eprintln!("sofa-tv-browser: a downloaded file could not be deleted: {error}");
                false
            }
        }
    }

    fn list(&self) -> QString {
        let records = list_file().map(|file| downloads::load(&file)).transpose().unwrap_or_else(|error| {
            eprintln!("sofa-tv-browser: the list of downloads could not be read: {error}");
            None
        });
        let records = records.unwrap_or_default();
        let list: Vec<Value> = records
            .iter()
            .map(|r| {
                let (failed, error) = match &r.outcome {
                    Outcome::Done => (false, ""),
                    Outcome::Failed(reason) => (true, reason.as_str()),
                };
                json!({ "name": r.name, "folder": r.folder, "url": r.url, "mime": r.mime, "bytes": r.bytes,
                        "failed": failed, "error": error })
            })
            .collect();
        *self.known.borrow_mut() = records;
        QString::from(Value::Array(list).to_string().as_str())
    }

    fn keep_list(&self, list: &QString) {
        let Some(file) = list_file() else { return };
        let parsed: Value = serde_json::from_str(&String::from(list)).unwrap_or(Value::Null);
        let records: Vec<Record> = parsed.as_array().map(|a| a.iter().filter_map(record).collect()).unwrap_or_default();
        // What the file holds now, with what another process wrote; unreadable, this list is written as it is.
        let merged = match downloads::load(&file) {
            Ok(theirs) => downloads::merge(&self.known.borrow(), &records, theirs),
            Err(_) => records.clone(),
        };
        match downloads::save(&file, &merged) {
            // Not before it is written: a record the file never got is still this process's to write.
            Ok(()) => *self.known.borrow_mut() = records,
            Err(error) => eprintln!("sofa-tv-browser: the list of downloads could not be written: {error}"),
        }
    }
}
