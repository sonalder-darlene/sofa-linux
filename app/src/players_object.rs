//! `Players`, the QML singleton for "Play in…": the video players installed on the computer, and handing one the
//! page's video.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        /// Other video players.
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        type Players = super::PlayersRust;

        /// The installed players Sofa knows, as JSON: `[{"id": "mpv", "name": "mpv Media Player"}]`.
        #[qinvokable]
        fn installed(&self) -> QString;
        /// Why the page's video can't go to another player, from its frames' answers to "source" (one a line):
        /// "no_video", "in_page" or "protected"; "" when it can go.
        #[qinvokable]
        fn refusal(&self, answers: &QString) -> QString;
        /// Opens the page's video (the frames' answers to "source", one a line) in the player `id`. "" when the
        /// player was started; else a refusal as [`refusal`](Self::refusal) gives, "gone" when the player isn't
        /// installed any more, or "failed" when it couldn't be started.
        #[qinvokable]
        fn open(&self, id: &QString, answers: &QString) -> QString;
        /// Whether a video at `position` of `duration` seconds, `paused` or not, should go to the other player
        /// now, when videos go there by themselves.
        #[qinvokable]
        #[cxx_name = "goesByItself"]
        fn goes_by_itself(&self, position: f64, duration: f64, paused: bool) -> bool;
    }
}

use std::process::{Command, Stdio};

use cxx_qt_lib::QString;
use sofa_core::players::{self, Player, Request, Source};

/// State behind [`qobject::Players`]: none, the players are looked up each time (one may be installed or removed
/// while Sofa runs).
#[derive(Debug, Default)]
pub struct PlayersRust;

fn found() -> Vec<Player> {
    let var = |name: &str| std::env::var(name).ok();
    let dirs =
        players::entry_dirs(var("XDG_DATA_HOME").as_deref(), var("XDG_DATA_DIRS").as_deref(), var("HOME").as_deref());
    players::installed(&dirs)
}

fn request(answers: &QString) -> Result<Request, players::Refusal> {
    let sources: Vec<Source> = String::from(answers).lines().filter_map(Source::parse).collect();
    players::request(&sources)
}

/// Starts `words` as a program of its own, with no ties to Sofa's input and output.
pub(crate) fn start(words: &[String]) -> std::io::Result<()> {
    let (program, arguments) = words.split_first().ok_or(std::io::ErrorKind::InvalidInput)?;
    let mut child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // The player ends when the user closes it: someone has to take note, or it stays listed as a dead process.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

impl qobject::Players {
    fn installed(&self) -> QString {
        let list: Vec<serde_json::Value> =
            found().iter().map(|p| serde_json::json!({ "id": p.id, "name": p.name })).collect();
        QString::from(serde_json::Value::Array(list).to_string().as_str())
    }

    fn refusal(&self, answers: &QString) -> QString {
        QString::from(request(answers).err().map_or("", players::Refusal::id))
    }

    fn open(&self, id: &QString, answers: &QString) -> QString {
        let request = match request(answers) {
            Ok(request) => request,
            Err(refusal) => return QString::from(refusal.id()),
        };
        let id = String::from(id);
        let Some(player) = found().into_iter().find(|p| p.id == id) else { return QString::from("gone") };
        match start(&player.command(&request)) {
            Ok(()) => QString::from(""),
            Err(error) => {
                eprintln!("sofa: could not start {}: {error}", player.id);
                QString::from("failed")
            }
        }
    }

    fn goes_by_itself(&self, position: f64, duration: f64, paused: bool) -> bool {
        players::goes_by_itself(position, duration, paused)
    }
}
