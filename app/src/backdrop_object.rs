//! `Backdrop`, the QML singleton for what the start page is drawn on: the built-in colours and gradients, and the
//! user's own picture, kept in Sofa's data folder as the part a TV shows. The rules (which looks there are, what
//! part of a picture is kept, at what size) are in `sofa_core::background`; Qt reads and writes the picture.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;

        include!("sofa/picture.h");

        /// The upright size of the picture in a file, as width * 2^32 + height; 0 when it can't be read.
        #[namespace = "sofa"]
        #[cxx_name = "pictureSize"]
        fn picture_size(path: &QString) -> i64;

        /// Reads a picture scaled to `scaled_width` × `scaled_height`, and writes the part at (`x`, `y`) of
        /// `width` × `height` to `dest` as a JPEG without the source's metadata.
        #[namespace = "sofa"]
        #[cxx_name = "storePicture"]
        #[allow(clippy::too_many_arguments)]
        fn store_picture(
            source: &QString,
            scaled_width: i32,
            scaled_height: i32,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            dest: &QString,
        ) -> bool;
    }

    extern "RustQt" {
        /// The start page's background, as QML sees it.
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        #[qproperty(i32, revision)]
        type Backdrop = super::BackdropRust;

        /// The built-in looks for a dark or a light theme: `[{stored, id, gradient, colors: ["#rrggbb"]}]`.
        #[qinvokable]
        fn looks(&self, dark: bool) -> QString;
        /// What the settings `home_background` and `home_dim` mean now: `{kind: "theme" | "look" | "picture",
        /// stored, colors, dim, veil}` (`dim` the veil's id, `veil` how opaque it is).
        #[qinvokable]
        fn read(&self, stored: &QString, dim: &QString, dark: bool) -> QString;
        /// The stored picture as a `file:` address, or "" when there is none.
        #[qinvokable]
        #[cxx_name = "pictureUrl"]
        fn picture_url(&self) -> QString;
        /// Keeps the picture in the file `source` (a path or a `file:` address) as the start page's: "" when done,
        /// else "large" or "unreadable" (the picture kept before stays).
        #[qinvokable]
        #[cxx_name = "setPicture"]
        fn set_picture(self: Pin<&mut Self>, source: &QString) -> QString;
        /// Deletes the stored picture.
        #[qinvokable]
        #[cxx_name = "removePicture"]
        fn remove_picture(self: Pin<&mut Self>);
        /// The newest pictures in the user's Pictures folder: `[{path, name}]`, at most 6.
        #[qinvokable]
        fn pictures(&self) -> QString;
    }
}

use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::SystemTime;

use cxx_qt_lib::QString;
use serde_json::{Value, json};
use sofa_core::background::{self, Choice, SWATCHES, Swatch};

use crate::paths;
use crate::reply::text;

const PICTURE_FILE: &str = "start-page.jpg";
/// The picture formats offered from the Pictures folder (a file dialog offers any Qt can read).
const PICTURE_TYPES: [&str; 6] = ["jpg", "jpeg", "png", "webp", "bmp", "gif"];

/// State behind [`qobject::Backdrop`].
#[derive(Debug, Default)]
pub struct BackdropRust {
    /// Bumped when the stored picture changes, so what shows it reads it again.
    revision: i32,
}

fn picture_path() -> Option<PathBuf> {
    paths::data_dir().map(|d| d.join(PICTURE_FILE))
}

fn picture_exists() -> bool {
    picture_path().is_some_and(|p| p.is_file())
}

fn colors(swatch: &Swatch, dark: bool) -> Vec<String> {
    swatch.colors(dark).iter().map(|c| format!("#{c:06x}")).collect()
}

/// A local file from a path or a `file:` address (as a file dialog gives it).
fn local_path(path: &str) -> Option<PathBuf> {
    if path.starts_with("file:") {
        return url::Url::parse(path).ok()?.to_file_path().ok();
    }
    let p = PathBuf::from(path);
    p.is_absolute().then_some(p)
}

fn qt_path(path: &Path) -> QString {
    QString::from(path.to_string_lossy().as_ref())
}

/// Keeps the picture in `source` as `dest`: `Err` says why not, in the words QML knows.
fn keep_picture(source: &Path, dest: &Path) -> Result<(), &'static str> {
    let bytes = std::fs::metadata(source).map_err(|_| "unreadable")?.len();
    let size = qobject::picture_size(&qt_path(source));
    let (width, height) = (u32::try_from(size >> 32).unwrap_or(0), u32::try_from(size & 0xFFFF_FFFF).unwrap_or(0));
    if width == 0 || height == 0 {
        return Err("unreadable");
    }
    if background::refused(width, height, bytes) {
        return Err("large");
    }
    let plan = background::plan(width, height).ok_or("unreadable")?;
    let int = |n: u32| i32::try_from(n).map_err(|_| "large");
    if let Some(dir) = dest.parent() {
        sofa_core::settings::create_private_dir(dir).map_err(|_| "unreadable")?;
    }
    let stored = qobject::store_picture(
        &qt_path(source),
        int(plan.scaled.0)?,
        int(plan.scaled.1)?,
        int(plan.part.x)?,
        int(plan.part.y)?,
        int(plan.part.width)?,
        int(plan.part.height)?,
        &qt_path(dest),
    );
    if stored { Ok(()) } else { Err("unreadable") }
}

impl qobject::Backdrop {
    fn looks(&self, dark: bool) -> QString {
        let list: Vec<Value> = SWATCHES
            .iter()
            .map(|w| {
                json!({
                    "stored": Choice::Look(w).encode(),
                    "id": w.id,
                    "gradient": w.is_gradient(),
                    "colors": colors(w, dark),
                })
            })
            .collect();
        text(&Value::Array(list))
    }

    fn read(&self, stored: &QString, dim: &QString, dark: bool) -> QString {
        let choice = Choice::decode(&String::from(stored), picture_exists());
        let (kind, shown) = match choice {
            Choice::Theme => ("theme", Vec::new()),
            Choice::Look(w) => ("look", colors(w, dark)),
            Choice::Picture => ("picture", Vec::new()),
        };
        let (dim, veil) = background::dim(&String::from(dim));
        text(&json!({ "kind": kind, "stored": choice.encode(), "colors": shown, "dim": dim, "veil": veil }))
    }

    fn picture_url(&self) -> QString {
        let url = picture_path().filter(|p| p.is_file()).and_then(|p| url::Url::from_file_path(p).ok());
        QString::from(url.map(String::from).unwrap_or_default().as_str())
    }

    fn set_picture(mut self: Pin<&mut Self>, source: &QString) -> QString {
        let (Some(source), Some(dest)) = (local_path(&String::from(source)), picture_path()) else {
            return QString::from("unreadable");
        };
        match keep_picture(&source, &dest) {
            Ok(()) => {
                let next = self.revision().wrapping_add(1);
                self.as_mut().set_revision(next);
                QString::default()
            }
            Err(why) => QString::from(why),
        }
    }

    fn remove_picture(mut self: Pin<&mut Self>) {
        let Some(path) = picture_path() else { return };
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => eprintln!("sofa-tv-browser: the start page picture could not be removed: {error}"),
        }
        let next = self.revision().wrapping_add(1);
        self.as_mut().set_revision(next);
    }

    fn pictures(&self) -> QString {
        let Some(dir) = paths::pictures_dir() else { return QString::from("[]") };
        let mut files: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| {
                let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                !name.starts_with('.') && PICTURE_TYPES.iter().any(|t| name.ends_with(&format!(".{t}")))
            })
            .filter_map(|e| {
                let meta = e.metadata().ok()?;
                meta.is_file().then(|| (meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), e.path()))
            })
            .collect();
        files.sort_by_key(|file| std::cmp::Reverse(file.0));
        let list: Vec<Value> = files
            .into_iter()
            .take(6)
            .map(|(_, path)| {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                json!({ "path": path.to_string_lossy(), "name": name })
            })
            .collect();
        text(&Value::Array(list))
    }
}
