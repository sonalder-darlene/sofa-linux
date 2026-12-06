//! "Play in…": handing the page's video to another video player installed on the computer.
//!
//! The players are found by their desktop entries (the `.desktop` files of the XDG data folders), so whatever way
//! they were installed, they are started the way the desktop starts them. Only a video with a web address of its
//! own can go: one the page builds in memory exists only inside the page, and a protected one plays only there.
//!
//! Nothing here starts a program or reads a folder by itself except [`installed`]: the rest is rules over text.

use std::path::{Path, PathBuf};

/// The desktop entries of the players Sofa offers, in the order they are listed: mpv, Haruna, VLC and Kodi, each
/// under the names its packages use.
pub const KNOWN: &[&str] = &["mpv", "io.mpv.Mpv", "org.kde.haruna", "vlc", "org.videolan.VLC", "kodi", "tv.kodi.Kodi"];

/// The stored choice that means "ask every time".
pub const ASK: &str = "ask";

/// A video shorter than this stays in the page when videos go to another player by themselves: often an ad, over
/// before the player is up. In seconds.
pub const SHORT_S: f64 = 60.0;

/// An installed video player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    /// Its desktop entry's name, without `.desktop`.
    pub id: String,
    /// Its name for people.
    pub name: String,
    /// Its command line, as the entry's `Exec` key gives it, split in words.
    exec: Vec<String>,
}

/// Why a video can't go to another player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The page has no video.
    NoVideo,
    /// The video has no web address of its own: the page builds it in memory.
    InPage,
    /// The video is protected: it plays only in the site's own player.
    Protected,
}

impl Refusal {
    /// A short name for the window, which has the words for it.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::NoVideo => "no_video",
            Self::InPage => "in_page",
            Self::Protected => "protected",
        }
    }
}

/// One frame's main video, as the frame answers "source".
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    /// Whether it plays through the site's protection.
    pub protected: bool,
    /// Where it is, in seconds.
    pub position: f64,
    /// How much of its frame it covers, in CSS pixels squared.
    pub area: f64,
    /// Its address, as the video element has it (may be `blob:` or empty).
    pub address: String,
}

impl Source {
    /// Reads a frame's answer, `PROTECTED,POSITION,AREA,ADDRESS` (the address last, since it may hold commas).
    #[must_use]
    pub fn parse(answer: &str) -> Option<Self> {
        let mut fields = answer.splitn(4, ',');
        let protected = match fields.next()? {
            "0" => false,
            "1" => true,
            _ => return None,
        };
        let mut number = || fields.next()?.parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0);
        let (position, area) = (number()?, number()?);
        let address = fields.next()?.trim().to_owned();
        Some(Self { protected, position, area, address })
    }
}

/// What a player is asked to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// The video's web address.
    pub address: String,
    /// Where to start, in whole seconds; `None` near the start, where the player begins (or resumes) as it likes.
    pub start: Option<u64>,
}

/// What to hand over from the frames' videos: the largest one, when it can go.
///
/// # Errors
///
/// A [`Refusal`] when the page has no video, or its main video can't play anywhere else.
pub fn request(sources: &[Source]) -> Result<Request, Refusal> {
    let main =
        sources.iter().filter(|s| s.area > 0.0).max_by(|a, b| a.area.total_cmp(&b.area)).ok_or(Refusal::NoVideo)?;
    if main.protected {
        return Err(Refusal::Protected);
    }
    if !is_web(&main.address) {
        return Err(if main.address.is_empty() { Refusal::NoVideo } else { Refusal::InPage });
    }
    // Whole seconds are plenty, and a place under a second is the start. (Not negative, and capped: the cast is safe.)
    let start = (main.position >= 1.0).then(|| main.position.min(1e9) as u64);
    Ok(Request { address: main.address.clone(), start })
}

/// Whether a video that plays in full screen should go to the other player now, when videos go there by
/// themselves: it plays, it is past its first second (so it did start), and it isn't a short one.
#[must_use]
pub fn goes_by_itself(position: f64, duration: f64, paused: bool) -> bool {
    !paused && position >= 1.0 && !(duration > 0.0 && duration < SHORT_S)
}

fn is_web(address: &str) -> bool {
    let has_host = |rest: &str| !rest.is_empty() && !rest.starts_with('/');
    address.strip_prefix("https://").or_else(|| address.strip_prefix("http://")).is_some_and(has_host)
        && !address.chars().any(|c| c.is_control() || c.is_whitespace())
}

/// The folders desktop entries are in, most important first: the user's data folder, then the system's.
/// `data_home` and `data_dirs` are `XDG_DATA_HOME` and `XDG_DATA_DIRS` when set, `home` the home folder.
#[must_use]
pub fn entry_dirs(data_home: Option<&str>, data_dirs: Option<&str>, home: Option<&str>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    match (data_home.filter(|d| d.starts_with('/')), home.filter(|h| h.starts_with('/'))) {
        (Some(data), _) => dirs.push(PathBuf::from(data)),
        (None, Some(home)) => dirs.push(Path::new(home).join(".local/share")),
        (None, None) => {}
    }
    let system = data_dirs.filter(|d| !d.is_empty()).unwrap_or("/usr/local/share:/usr/share");
    dirs.extend(system.split(':').filter(|d| d.starts_with('/')).map(PathBuf::from));
    dirs.into_iter().map(|d| d.join("applications")).collect()
}

/// The known players that are installed, in the order of [`KNOWN`]. An entry in an earlier folder of `dirs` hides
/// the one of the same name in a later folder, as on the desktop.
#[must_use]
pub fn installed(dirs: &[PathBuf]) -> Vec<Player> {
    KNOWN
        .iter()
        .filter_map(|id| {
            let text = dirs.iter().find_map(|dir| std::fs::read_to_string(dir.join(format!("{id}.desktop"))).ok())?;
            Player::from_entry(id, &text)
        })
        .collect()
}

impl Player {
    /// The player of the desktop entry `text`, named `id`. `None` for an entry that is hidden, isn't an
    /// application, or has no command line Sofa can read.
    #[must_use]
    pub fn from_entry(id: &str, text: &str) -> Option<Self> {
        let mut in_group = false;
        let (mut name, mut exec, mut hidden, mut kind) = (None, None, false, None);
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                in_group = line == "[Desktop Entry]";
                continue;
            }
            if !in_group || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            match key.trim() {
                "Name" => name = Some(value),
                "Exec" => exec = Some(value),
                "Type" => kind = Some(value),
                "Hidden" => hidden = value == "true",
                _ => {}
            }
        }
        if hidden || kind != Some("Application") {
            return None;
        }
        let exec = exec_words(exec?)?;
        let name = name.filter(|n| !n.is_empty()).unwrap_or(id);
        Some(Self { id: id.to_owned(), name: name.to_owned(), exec })
    }

    /// The command line that opens `request` in this player: the program and its arguments, the address as one
    /// argument of its own (nothing passes through a shell). mpv and VLC, which take a starting place, get it.
    #[must_use]
    pub fn command(&self, request: &Request) -> Vec<String> {
        let mut words = Vec::with_capacity(self.exec.len() + 2);
        let mut placed = false;
        for (i, word) in self.exec.iter().enumerate() {
            match word.as_str() {
                "%u" | "%U" | "%f" | "%F" => {
                    words.push(request.address.clone());
                    placed = true;
                }
                // The entry's icon, name and file: nothing a player needs to open a video.
                "%i" | "%c" | "%k" => {}
                _ => words.push(word.replace("%%", "%")),
            }
            // Right after the program: before any "--" that ends its options.
            if i == 0 {
                words.extend(self.start_option(request));
            }
        }
        if !placed {
            words.push(request.address.clone());
        }
        words
    }

    /// The option that starts the video at the request's place, for a command line that runs mpv or VLC itself.
    fn start_option(&self, request: &Request) -> Option<String> {
        let seconds = request.start?;
        match Path::new(self.exec.first()?).file_name()?.to_str()? {
            "mpv" => Some(format!("--start={seconds}")),
            "vlc" => Some(format!("--start-time={seconds}")),
            _ => None,
        }
    }
}

/// An `Exec` value split in words, by the desktop entry rules: words are separated by spaces, a word in double
/// quotes may hold spaces, and inside quotes a backslash keeps the next character. `None` for an empty value or a
/// quote left open.
fn exec_words(exec: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut word = String::new();
    let (mut quoted, mut any) = (false, false);
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            '\\' if quoted => word.push(chars.next()?),
            ' ' | '\t' if !quoted => {
                if any {
                    words.push(std::mem::take(&mut word));
                    any = false;
                }
            }
            _ => {
                word.push(c);
                any = true;
            }
        }
    }
    if quoted {
        return None;
    }
    if any {
        words.push(word);
    }
    (!words.is_empty() && !words[0].is_empty()).then_some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MPV: &str = "[Desktop Entry]\nType=Application\nName=mpv Media Player\nName[de]=mpv Medienspieler\n\
                       Exec=mpv --player-operation-mode=pseudo-gui -- %U\nTerminal=false\n\
                       [Desktop Action x]\nName=Other\nExec=other\n";

    fn player(id: &str, exec: &str) -> Player {
        Player::from_entry(id, &format!("[Desktop Entry]\nType=Application\nName=P\nExec={exec}\n")).expect("a player")
    }

    fn at(address: &str, start: Option<u64>) -> Request {
        Request { address: address.to_owned(), start }
    }

    #[test]
    fn a_desktop_entry_gives_the_player() {
        let mpv = Player::from_entry("mpv", MPV).expect("a player");
        assert_eq!(mpv.name, "mpv Media Player");
        assert_eq!(
            mpv.command(&at("https://example.com/a.mp4", None)),
            ["mpv", "--player-operation-mode=pseudo-gui", "--", "https://example.com/a.mp4"]
        );
        // Hidden entries, things that aren't applications and entries without a command are not players.
        assert_eq!(Player::from_entry("mpv", &MPV.replace("Terminal=false", "Hidden=true")), None);
        assert_eq!(Player::from_entry("mpv", "[Desktop Entry]\nType=Link\nName=x\nExec=mpv %U\n"), None);
        assert_eq!(Player::from_entry("mpv", "[Desktop Entry]\nType=Application\nName=x\n"), None);
        assert_eq!(Player::from_entry("mpv", "[Desktop Entry]\nType=Application\nExec=\"mpv\n"), None);
    }

    #[test]
    fn the_address_is_one_argument_wherever_the_entry_wants_it() {
        let url = "https://example.com/v.m3u8?a=1&b=two words;$(x)";
        // (A real address has no spaces; one argument all the same.)
        assert_eq!(
            player("vlc", "/usr/bin/vlc --started-from-file %U").command(&at(url, None)).last().map(String::as_str),
            Some(url)
        );
        assert_eq!(player("x", "haruna %u").command(&at(url, None)), ["haruna", url]);
        assert_eq!(player("x", "kodi").command(&at(url, None)), ["kodi", url]);
        assert_eq!(
            player("x", r#""/opt/my player/run" --name "a \"b\"" %c %i 100%% %f"#).command(&at(url, None)),
            ["/opt/my player/run", "--name", "a \"b\"", "100%", url]
        );
        assert_eq!(
            player("x", "flatpak run --command=mpv io.mpv.Mpv --file-forwarding @@u %U @@").command(&at(url, None)),
            ["flatpak", "run", "--command=mpv", "io.mpv.Mpv", "--file-forwarding", "@@u", url, "@@"]
        );
    }

    #[test]
    fn players_that_take_a_starting_place_get_it() {
        let url = "https://example.com/a.mp4";
        assert_eq!(
            Player::from_entry("mpv", MPV).expect("a player").command(&at(url, Some(754))),
            ["mpv", "--start=754", "--player-operation-mode=pseudo-gui", "--", url]
        );
        assert_eq!(player("vlc", "vlc %U").command(&at(url, Some(5))), ["vlc", "--start-time=5", url]);
        assert_eq!(player("mpv", "mpv").command(&at(url, Some(5))), ["mpv", "--start=5", url]);
        assert_eq!(
            player("vlc", "/usr/bin/vlc %U").command(&at(url, Some(5))),
            ["/usr/bin/vlc", "--start-time=5", url]
        );
        assert_eq!(player("org.kde.haruna", "haruna %u").command(&at(url, Some(5))), ["haruna", url]);
        assert_eq!(
            player("io.mpv.Mpv", "flatpak run io.mpv.Mpv %U").command(&at(url, Some(5))),
            ["flatpak", "run", "io.mpv.Mpv", url]
        );
    }

    #[test]
    fn only_a_video_with_a_web_address_can_go() {
        let source = |text: &str| Source::parse(text).expect("a source");
        let small = source("0,3,100,https://example.com/ad.mp4");
        let main = source("0,754.6,5000,https://example.com/a,b.mp4");
        assert_eq!(request(&[small.clone(), main]), Ok(at("https://example.com/a,b.mp4", Some(754))));
        assert_eq!(request(std::slice::from_ref(&small)).map(|r| r.start), Ok(Some(3)));
        assert_eq!(request(&[source("0,0.4,100,http://example.com/a")]).map(|r| r.start), Ok(None));
        assert_eq!(request(&[]), Err(Refusal::NoVideo));
        assert_eq!(request(&[source("0,0,0,https://example.com/a")]), Err(Refusal::NoVideo));
        assert_eq!(request(&[source("0,0,100,")]), Err(Refusal::NoVideo));
        assert_eq!(request(&[small.clone(), source("1,0,5000,https://example.com/a")]), Err(Refusal::Protected));
        for inside in
            ["blob:https://example.com/1-2", "data:video/mp4;base64,AA", "file:///etc/passwd", "https://", "-x"]
        {
            assert_eq!(request(&[source(&format!("0,0,100,{inside}"))]), Err(Refusal::InPage), "{inside}");
        }
        for bad in ["", "2,0,1,x", "0,a,1,x", "0,1", "0,-1,1,x", "0,NaN,1,x"] {
            assert_eq!(Source::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn short_videos_and_ones_that_have_not_started_stay() {
        assert!(goes_by_itself(2.0, 600.0, false));
        assert!(goes_by_itself(2.0, 0.0, false)); // live, or a length not known yet
        assert!(!goes_by_itself(2.0, 30.0, false));
        assert!(!goes_by_itself(0.5, 600.0, false));
        assert!(!goes_by_itself(2.0, 600.0, true));
    }

    #[test]
    fn entries_are_looked_for_in_the_xdg_folders() {
        assert_eq!(
            entry_dirs(None, None, Some("/home/u")),
            ["/home/u/.local/share/applications", "/usr/local/share/applications", "/usr/share/applications"]
                .map(PathBuf::from)
        );
        assert_eq!(
            entry_dirs(Some("/d"), Some("/a:relative::/b"), Some("/home/u")),
            ["/d/applications", "/a/applications", "/b/applications"].map(PathBuf::from)
        );
    }

    #[test]
    fn installed_players_come_in_order_and_the_first_folder_wins() -> std::io::Result<()> {
        let root = std::env::temp_dir().join(format!("sofa-players-{}", std::process::id()));
        let (first, second) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&first)?;
        std::fs::create_dir_all(&second)?;
        std::fs::write(second.join("vlc.desktop"), "[Desktop Entry]\nType=Application\nName=VLC\nExec=vlc %U\n")?;
        std::fs::write(second.join("mpv.desktop"), MPV)?;
        std::fs::write(first.join("mpv.desktop"), MPV.replace("mpv Media Player", "My mpv"))?;
        std::fs::write(first.join("other.desktop"), MPV)?;
        let found = installed(&[first.clone(), second.clone()]);
        assert_eq!(
            found.iter().map(|p| (p.id.as_str(), p.name.as_str())).collect::<Vec<_>>(),
            [("mpv", "My mpv"), ("vlc", "VLC")]
        );
        for file in [
            first.join("mpv.desktop"),
            first.join("other.desktop"),
            second.join("mpv.desktop"),
            second.join("vlc.desktop"),
        ] {
            std::fs::remove_file(file)?;
        }
        std::fs::remove_dir(first)?;
        std::fs::remove_dir(second)?;
        std::fs::remove_dir(root)?;
        Ok(())
    }
}
