//! Sofa's controls for the video a page plays in its own player: what the page's video script says, the commands it
//! takes, and the rules of the remote's keys while a page is in full screen.
//!
//! A small script runs in every frame, in a world of its own that the page's scripts can't reach ([`PageKey`]). It
//! reports the state of the video Sofa drives and whether anything plays, and takes commands (play, pause, seek,
//! speed, subtitles) for the video in full screen, wherever in the page's frames it is ([`call`]).
//!
//! The rules of the keys ([`FullScreen`]): with the control bar hidden, Left and Right seek ten
//! seconds, OK brings the bar up and OK held plays at double speed, Back leaves full screen; with the bar up the
//! keys are the bar's and Back hides it. The media keys work either way. Times are milliseconds on the caller's
//! clock, so tests control them.

use std::hash::{BuildHasher, RandomState};

/// The speeds the bar's speed button goes through.
pub const RATES: [f64; 7] = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

/// How far Left, Right and the media keys' forward and rewind seek, in seconds.
pub const SEEK_S: f64 = 10.0;

/// The state of the video Sofa drives, as its frame reports it.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoState {
    /// Where it is, in seconds.
    pub position: f64,
    /// Its length in seconds; 0 when it has none (a live stream) or it isn't known yet.
    pub duration: f64,
    /// Whether it is paused.
    pub paused: bool,
    /// Its speed (1: normal).
    pub rate: f64,
    /// How many subtitle tracks Sofa can switch.
    pub subtitle_tracks: u32,
    /// Whether one of them shows.
    pub subtitles_on: bool,
    /// The frame it plays in, as the frame names itself.
    pub frame: String,
}

/// What the video script reports through the page's console ([`PageKey::read`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Report {
    /// The state of the video Sofa drives.
    State(VideoState),
    /// Whether any video plays in the frame of this name.
    Playing {
        /// The frame, as it names itself.
        frame: String,
        /// Whether one plays.
        on: bool,
    },
}

/// The secret that marks the video script's reports. The page's scripts can write to the console too, but can't
/// read the tag, so they can't speak for a video.
#[derive(Clone, PartialEq, Eq)]
pub struct PageKey(String);

impl std::fmt::Debug for PageKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PageKey(…)")
    }
}

impl PageKey {
    /// A new random key, for one run of Sofa.
    #[must_use]
    pub fn random() -> Self {
        // Each RandomState is keyed from the system's random source; two give 128 bits.
        let half = || RandomState::new().hash_one(0_u8);
        Self(format!("sofa-video:{:016x}{:016x} ", half(), half()))
    }

    /// The video script, to run at the start of every document in every frame, in a world the page can't reach.
    #[must_use]
    pub fn script(&self) -> String {
        include_str!("video_page.js").replace("__TAG__", &self.0)
    }

    /// Reads a console message: a report when it carries the tag and makes sense, else `None`.
    #[must_use]
    pub fn read(&self, message: &str) -> Option<Report> {
        let line = message.strip_prefix(self.0.as_str())?;
        let kind = line.chars().next()?;
        let fields: Vec<&str> = line[kind.len_utf8()..].split(',').collect();
        match (kind, fields.as_slice()) {
            ('s', [position, duration, paused, rate, tracks, showing, frame]) => Some(Report::State(VideoState {
                position: number(position)?.max(0.0),
                duration: number(duration)?.max(0.0),
                paused: flag(paused)?,
                rate: number(rate)?,
                subtitle_tracks: tracks.parse().ok()?,
                subtitles_on: flag(showing)?,
                frame: frame_name(frame)?.to_owned(),
            })),
            ('p', [on, frame]) => Some(Report::Playing { frame: frame_name(frame)?.to_owned(), on: flag(on)? }),
            _ => None,
        }
    }
}

fn number(text: &str) -> Option<f64> {
    text.parse::<f64>().ok().filter(|n| n.is_finite())
}

fn flag(text: &str) -> Option<bool> {
    match text {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

/// A frame's name for itself: a few letters and digits.
fn frame_name(text: &str) -> Option<&str> {
    (!text.is_empty() && text.len() <= 16 && text.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(text)
}

/// A command for the page's video script.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    /// Sofa's controls drive the video in full screen from now on: it reports its state.
    Watch,
    /// They no longer do: the page has its own controls back.
    Unwatch,
    /// Play if paused, else pause.
    Toggle,
    /// Play.
    Play,
    /// Pause.
    Pause,
    /// Seek by this many seconds (negative: back).
    SeekBy(f64),
    /// Seek to this place, in seconds.
    SeekTo(f64),
    /// Play at this speed.
    Rate(f64),
    /// Subtitles on or off.
    Subtitles,
    /// Watch: what could it take in this frame?
    Locate,
    /// Watch: the frame's main video plays, in full screen.
    Go,
    /// Watch: where in this frame is the frame inside it of this index?
    Where(f64),
    /// "Play in…": what is this frame's main video, and where does it come from?
    Source,
    /// Video info: what does this frame's main video show?
    Info,
}

impl Command {
    /// The command of this name as the window spells it, with its number when it takes one. `None` for an unknown
    /// name, or a number that is missing or isn't one.
    #[must_use]
    pub fn parse(name: &str, value: Option<f64>) -> Option<Self> {
        let number = value.filter(|v| v.is_finite());
        Some(match name {
            "watch" => Self::Watch,
            "unwatch" => Self::Unwatch,
            "toggle" => Self::Toggle,
            "play" => Self::Play,
            "pause" => Self::Pause,
            "seekBy" => Self::SeekBy(number?),
            "seekTo" => Self::SeekTo(number?),
            "rate" => Self::Rate(number?),
            "subs" => Self::Subtitles,
            "locate" => Self::Locate,
            "go" => Self::Go,
            "where" => Self::Where(number?),
            "source" => Self::Source,
            "info" => Self::Info,
            _ => return None,
        })
    }

    /// Its name, as the script and the window spell it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Watch => "watch",
            Self::Unwatch => "unwatch",
            Self::Toggle => "toggle",
            Self::Play => "play",
            Self::Pause => "pause",
            Self::SeekBy(_) => "seekBy",
            Self::SeekTo(_) => "seekTo",
            Self::Rate(_) => "rate",
            Self::Subtitles => "subs",
            Self::Locate => "locate",
            Self::Go => "go",
            Self::Where(_) => "where",
            Self::Source => "source",
            Self::Info => "info",
        }
    }

    /// Its number, when it takes one.
    #[must_use]
    pub fn value(self) -> Option<f64> {
        match self {
            Self::SeekBy(v) | Self::SeekTo(v) | Self::Rate(v) | Self::Where(v) => Some(v),
            Self::Watch
            | Self::Unwatch
            | Self::Toggle
            | Self::Play
            | Self::Pause
            | Self::Subtitles
            | Self::Locate
            | Self::Go
            | Self::Source
            | Self::Info => None,
        }
    }
}

/// The answer of a frame that took a command, or that keeps it from the frames inside it.
pub const TAKEN: &str = "-";

/// The line of script that gives one frame `command`, for the frame named `frame` when one is meant (else "").
/// `under` is what the frame around this one answered ("" for the top frame). `None` for a frame name that isn't
/// one.
///
/// The frame's answer says where the command goes next: [`TAKEN`] nowhere, anything else to the frames inside, as
/// their `under`.
#[must_use]
pub fn call(command: Command, frame: &str, under: &str) -> Option<String> {
    if !frame.is_empty() && frame_name(frame).is_none() {
        return None;
    }
    let name = command.name();
    let value = command.value().filter(|v| v.is_finite()).map_or_else(|| "null".to_owned(), |v| v.to_string());
    let under = if is_inside(under) { under } else { "" };
    Some(format!(r#"typeof sofaVideo==="function"?sofaVideo("{name}",{value},"{frame}","{under}"):"""#))
}

/// Whether `answer` is a frame's "the frame inside that fills me": `fs:WIDTH:HEIGHT`.
fn is_inside(answer: &str) -> bool {
    let mut parts = answer.split(':');
    parts.next() == Some("fs")
        && parts
            .by_ref()
            .take(2)
            .filter(|p| !p.is_empty() && p.len() <= 6 && p.bytes().all(|b| b.is_ascii_digit()))
            .count()
            == 2
        && parts.next().is_none()
}

/// "1:05" or "1:02:03" for a place in a video, in seconds.
#[must_use]
pub fn time_label(seconds: f64) -> String {
    // Whole seconds: cutting the fraction off is the point.
    let s = if seconds.is_finite() && seconds > 0.0 { seconds as u64 } else { 0 };
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// "2x" or "1.5x" for a speed.
#[must_use]
pub fn rate_label(rate: f64) -> String {
    format!("{rate}x")
}

/// The speed after `rate` on the bar's speed button; after the last one, the first again. A speed that isn't one of
/// [`RATES`] (the site set it) goes to normal speed.
#[must_use]
pub fn next_rate(rate: f64) -> f64 {
    RATES.iter().position(|r| (r - rate).abs() < 0.01).map_or(1.0, |i| RATES[(i + 1) % RATES.len()])
}

/// How far one step on the timeline goes, in seconds, for a video of `duration` seconds: 10 s, growing to 60 s
/// while the key stays held (`steps` counts the steps since it went down), and never less than a 200th of the video.
#[must_use]
pub fn scrub_step(steps: u32, duration: f64) -> f64 {
    let step = (SEEK_S * f64::from(1 + steps / 8)).min(60.0);
    step.max(duration / 200.0)
}

/// How long a notice over the video stays, in milliseconds: long enough to read from the sofa, 5 s plus 1 s for
/// every 10 words, 12 s at most.
#[must_use]
pub fn notice_ms(text: &str) -> u64 {
    let words = u64::try_from(text.split_whitespace().count()).unwrap_or(u64::MAX);
    (5000 + (words / 10).saturating_mul(1000)).min(12_000)
}

/// One frame's largest video, as the frame answers "locate": what Watch could take there.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    /// The frame, as it names itself.
    pub frame: String,
    /// The video's left edge in its frame, in CSS pixels.
    pub x: f64,
    /// Its top edge.
    pub y: f64,
    /// The video's width on the page, in CSS pixels.
    pub width: f64,
    /// Its height.
    pub height: f64,
    /// Whether it is muted.
    pub muted: bool,
    /// Whether it plays.
    pub playing: bool,
    /// Whether it starts over by itself.
    pub looping: bool,
    /// Its length in seconds: 0 unknown, -1 live.
    pub duration: f64,
}

impl Candidate {
    /// Reads a frame's answer to "locate"; `None` for a frame without a video, or an answer that makes no sense.
    /// A video counts no larger than the frame it is in (`frame_width` × `frame_height`, when known): a frame says
    /// what it likes about its own page, but can't make itself bigger than the page around it lets it be.
    #[must_use]
    pub fn parse(answer: &str, frame_width: f64, frame_height: f64) -> Option<Self> {
        let fields: Vec<&str> = answer.split(',').collect();
        let [x, y, width, height, muted, playing, looping, duration, frame] = fields.as_slice() else { return None };
        let fit = |size: f64, room: f64| if room.is_finite() && room > 0.0 { size.min(room) } else { size };
        Some(Self {
            frame: frame_name(frame)?.to_owned(),
            x: number(x)?,
            y: number(y)?,
            width: fit(number(width)?.max(0.0), frame_width),
            height: fit(number(height)?.max(0.0), frame_height),
            muted: flag(muted)?,
            playing: flag(playing)?,
            looping: flag(looping)?,
            duration: number(duration)?,
        })
    }

    /// How much of the page it covers.
    #[must_use]
    pub fn area(&self) -> f64 {
        self.width * self.height
    }
}

/// Where a frame is inside the frame around it, from that frame's answer to "where" (`LEFT,TOP` in CSS pixels).
#[must_use]
pub fn frame_offset(answer: &str) -> Option<(f64, f64)> {
    let (x, y) = answer.split_once(',')?;
    Some((number(x)?, number(y)?))
}

/// Where Watch presses for `video`, in the window's CSS pixels: the video's middle, with `offsets` the places of the
/// frames around it, outermost first. `None` when that point isn't inside the window (`width` × `height`): the
/// video is out of sight, and a press there would land on something else or on nothing.
#[must_use]
pub fn press_point(video: &Candidate, offsets: &[(f64, f64)], width: f64, height: f64) -> Option<(f64, f64)> {
    let (left, top) = offsets.iter().fold((video.x, video.y), |(x, y), (dx, dy)| (x + dx, y + dy));
    let (x, y) = (left + video.width / 2.0, top + video.height / 2.0);
    (x > 0.0 && y > 0.0 && x < width && y < height).then_some((x, y))
}

/// The page's main video for Watch: the largest one with any size, or `None` when the page has none.
#[must_use]
pub fn choose(candidates: &[Candidate]) -> Option<&Candidate> {
    candidates.iter().filter(|c| c.area() > 0.0).max_by(|a, b| a.area().total_cmp(&b.area()))
}

/// Whether any video plays on a page, from what its frames report.
#[derive(Debug, Clone, Default)]
pub struct Playing {
    frames: Vec<String>,
}

impl Playing {
    /// A frame said whether a video plays in it. Returns whether "something plays on the page" changed.
    pub fn report(&mut self, frame: &str, on: bool) -> bool {
        let was = self.any();
        self.frames.retain(|f| f != frame);
        // A page can't grow this list without end: it has as many frames as it has, and a hundred is plenty.
        if on && self.frames.len() < 100 {
            self.frames.push(frame.to_owned());
        }
        was != self.any()
    }

    /// The page went (another one loads, its process ended). Returns whether something played.
    pub fn clear(&mut self) -> bool {
        let was = self.any();
        self.frames.clear();
        was
    }

    /// Whether a video plays in any frame.
    #[must_use]
    pub fn any(&self) -> bool {
        !self.frames.is_empty()
    }
}

/// Whether the screen should be kept awake: a video plays on the page in front, and Sofa's window can be seen. A
/// page behind the start page or another of Sofa's screens is not watched, and a window nobody sees needs no screen.
#[must_use]
pub fn keeps_awake(playing: bool, page_in_front: bool, window_shown: bool) -> bool {
    playing && page_in_front && window_shown
}

/// Hold OK for double speed: in full screen with the bar hidden, holding OK plays the video at [`HoldFast::FAST`]
/// until it is let go, then the speed it had comes back. A short press brings the bar up, on release, so a hold
/// doesn't flash it first.
///
/// A hold starts only on a playing video with a length (a live stream at double speed would only run into its live
/// edge) and slower than [`HoldFast::FAST`]. Anything that might lose OK's release (another key, leaving full
/// screen, Sofa going out of sight) calls [`HoldFast::stop`], so the video never stays fast by mistake.
///
/// Some TV remotes over HDMI-CEC send OK once, without repeats, however long it is held, and the press is then let go
/// for them about half a second later: the real release never comes. A press that lasts [`HoldFast::LONG_MS`] or
/// more without a repeat therefore leaves double speed on until the next key ([`HoldFast::toggled`]), which ends it as
/// it ends a hold.
#[derive(Debug, Clone, Default)]
pub struct HoldFast {
    /// When OK went down with the bar hidden, while its release hasn't come yet.
    down_at: Option<u64>,
    /// The press OK is in has repeated: it is held down, and its release is real.
    repeated: bool,
    /// The speed to put back while a hold or a toggle lasts.
    restore_to: Option<f64>,
    /// Double speed is on until the next key, from a long press that didn't repeat.
    toggled: bool,
    /// The video has reported [`HoldFast::FAST`] since the toggle began, so another speed after it is the site's own.
    seen_fast: bool,
}

/// What letting go of OK leads to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Release {
    /// A short press: the bar comes up.
    ShowBar,
    /// A hold ended: the video plays at this speed again.
    Restore(f64),
    /// A long press that didn't repeat: double speed stays on until the next key. `started` when it begins only now
    /// (the press ended before the hold could start).
    Toggle {
        /// Whether the video is to be sped up now.
        started: bool,
    },
    /// OK went down elsewhere (the bar was up): nothing to do here.
    Nothing,
}

impl HoldFast {
    /// The speed while OK is held.
    pub const FAST: f64 = 2.0;
    /// How long OK is held before the video speeds up, in milliseconds.
    pub const HOLD_MS: u64 = 300;
    /// How long a press without repeats lasts before it leaves double speed on until the next key, in milliseconds.
    /// Short presses take well under 200 ms; a remote that sends OK once is let go about half a second after it went
    /// down (550 ms measured on a TV). A key held on a keyboard or on a remote that repeats has repeated by then where
    /// the repeat delay is shorter; with KDE's default of 600 ms, a hold let go between 450 and 600 ms also leaves
    /// double speed on until the next key.
    pub const LONG_MS: u64 = 450;

    /// Whether a hold or a toggle is on.
    #[must_use]
    pub fn holding(&self) -> bool {
        self.restore_to.is_some()
    }

    /// Whether double speed is on until the next key.
    #[must_use]
    pub fn toggled(&self) -> bool {
        self.toggled
    }

    /// Whether OK is down from a press that began with the bar hidden: its release is then this one's.
    #[must_use]
    pub fn tracking(&self) -> bool {
        self.down_at.is_some()
    }

    /// OK went down at `now` with the bar hidden.
    pub fn down(&mut self, now: u64) {
        self.down_at = Some(now);
        self.repeated = false;
    }

    /// OK, still down, repeated: the press is a hold, and ends as one.
    pub fn repeat(&mut self) {
        if self.tracking() {
            self.repeated = true;
        }
    }

    /// OK is still down at `now`, with the video in `state`: true when a hold starts now, and the video should play
    /// at [`HoldFast::FAST`].
    pub fn held(&mut self, now: u64, state: Option<&VideoState>) -> bool {
        let (Some(down_at), Some(state)) = (self.down_at, state) else { return false };
        if self.holding() || now.saturating_sub(down_at) < Self::HOLD_MS || !Self::allowed(state) {
            return false;
        }
        self.restore_to = Some(state.rate);
        true
    }

    /// OK was let go at `now`, with the video in `state`.
    pub fn up(&mut self, now: u64, state: Option<&VideoState>) -> Release {
        let Some(down_at) = self.down_at.take() else { return Release::Nothing };
        let long = !self.repeated && now.saturating_sub(down_at) >= Self::LONG_MS;
        match (self.restore_to, state) {
            (Some(_), _) if long => self.toggle(false),
            (Some(rate), _) => {
                self.restore_to = None;
                Release::Restore(rate)
            }
            (None, Some(state)) if long && Self::allowed(state) => {
                self.restore_to = Some(state.rate);
                self.toggle(true)
            }
            (None, _) => Release::ShowBar,
        }
    }

    fn toggle(&mut self, started: bool) -> Release {
        self.toggled = true;
        self.seen_fast = false;
        Release::Toggle { started }
    }

    /// The video reports `state` while double speed is on until the next key: `None` while it plays on at
    /// [`HoldFast::FAST`]. Paused, the toggle ends and the speed from before comes back ([`Release::Restore`]); at a
    /// speed the site set itself, the toggle ends and that speed stays ([`Release::Nothing`]). Reports from before
    /// the video took [`HoldFast::FAST`] are not taken for the site's.
    pub fn video(&mut self, state: &VideoState) -> Option<Release> {
        if !self.toggled {
            return None;
        }
        if state.paused {
            return self.stop().map(Release::Restore);
        }
        if (state.rate - Self::FAST).abs() <= 0.01 {
            self.seen_fast = true;
            return None;
        }
        if !self.seen_fast {
            return None;
        }
        self.stop();
        Some(Release::Nothing)
    }

    /// The hold or toggle ends without OK's release: the speed to put back, or `None` if none was on.
    pub fn stop(&mut self) -> Option<f64> {
        self.down_at = None;
        self.toggled = false;
        self.restore_to.take()
    }

    /// Whether a hold may start on a video in `state`.
    #[must_use]
    pub fn allowed(state: &VideoState) -> bool {
        !state.paused && state.duration > 0.0 && state.rate < Self::FAST - 0.01
    }
}

/// "Still loading": in full screen, the video should play and hasn't moved for [`StillLoading::AFTER_MS`]. A load
/// that hangs says nothing otherwise: the page's own player, whose controls Sofa hides in full screen, shows only
/// black. The line goes as soon as the video moves or full screen ends.
///
/// A playing video reports twice a second; one that waits for data reports once and then goes quiet. So the line
/// shows when the video isn't paused, has reported in this full screen, and its last report is that old. Its silence
/// counts from [`StillLoading::shown`] at the earliest.
#[derive(Debug, Clone, Default)]
pub struct StillLoading {
    from: u64,
}

impl StillLoading {
    /// How long the video stays still before the line shows, in milliseconds.
    pub const AFTER_MS: u64 = 15_000;

    /// The video is on the screen from `now`: full screen began, or Sofa came back in sight.
    pub fn shown(&mut self, now: u64) {
        self.from = now;
    }

    /// Whether the line shows at `now`. `paused` is `None` when the video hasn't reported in this full screen
    /// (perhaps what is in full screen is no video at all); `report_at` is when it last did.
    #[must_use]
    pub fn shows(&self, now: u64, paused: Option<bool>, report_at: u64) -> bool {
        paused == Some(false) && now.saturating_sub(report_at.max(self.from)) >= Self::AFTER_MS
    }
}

/// A key of the remote (or a keyboard) that the video controls know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// OK (Select, Return, Enter).
    Ok,
    /// Left.
    Left,
    /// Right.
    Right,
    /// Up.
    Up,
    /// Down.
    Down,
    /// Back (or Escape).
    Back,
    /// The subtitles key.
    Subtitles,
    /// Play/pause.
    PlayPause,
    /// Play.
    Play,
    /// Pause.
    Pause,
    /// Stop.
    Stop,
    /// Fast forward.
    Forward,
    /// Rewind.
    Rewind,
}

impl Key {
    /// Whether this media key starts Watch: a play key, on a page where nothing plays and that isn't in full screen.
    /// (With a video playing or in full screen, the key is that video's.)
    #[must_use]
    pub fn starts_watch(self, playing: bool, full_screen: bool) -> bool {
        matches!(self, Key::Play | Key::PlayPause) && !playing && !full_screen
    }

    /// The command a media key gives the video.
    #[must_use]
    pub fn media_command(self) -> Option<Command> {
        match self {
            Self::PlayPause => Some(Command::Toggle),
            Self::Play => Some(Command::Play),
            // A remote's Stop has nothing else to stop here: the video pauses.
            Self::Pause | Self::Stop => Some(Command::Pause),
            Self::Forward => Some(Command::SeekBy(SEEK_S)),
            Self::Rewind => Some(Command::SeekBy(-SEEK_S)),
            Self::Subtitles => Some(Command::Subtitles),
            Self::Ok | Self::Left | Self::Right | Self::Up | Self::Down | Self::Back => None,
        }
    }
}

/// What a key leads to, for the window to carry out in order.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// The command goes to the page's video.
    Command(Command),
    /// The control bar comes up (or stays up five more seconds); on the timeline when `scrub`.
    ShowBar {
        /// Whether the timeline gets the focus.
        scrub: bool,
    },
    /// The control bar goes.
    HideBar,
    /// Full screen ends.
    Exit,
    /// The "Playing at 2x" sign shows or goes.
    FastSign(bool),
    /// OK is down with the bar hidden: [`FullScreen::ok_held`] is to be called every tenth of a second until
    /// OK's release.
    WatchHold,
    /// The pointer over the full-screen page goes (the bar's keys are back).
    PointerOff,
    /// The key is the pointer's.
    ToPointer,
    /// The key is the control bar's.
    ToBar,
}

/// One page's full screen: the keys, the hold for double speed, and the "still loading" line.
#[derive(Debug, Clone, Default)]
pub struct FullScreen {
    on: bool,
    bar: bool,
    pointer: bool,
    hold: HoldFast,
    /// OK's press ended double speed that was on until the next key: its release does nothing.
    ok_spent: bool,
    state: Option<VideoState>,
    state_at: u64,
    still: StillLoading,
    still_shown: bool,
}

impl FullScreen {
    /// Whether the page is in full screen.
    #[must_use]
    pub fn on(&self) -> bool {
        self.on
    }

    /// Whether the pointer is in use over the full-screen page.
    #[must_use]
    pub fn pointer(&self) -> bool {
        self.pointer
    }

    /// The video's last state in this full screen.
    #[must_use]
    pub fn state(&self) -> Option<&VideoState> {
        self.state.as_ref()
    }

    /// The page went to full screen at `now`.
    #[must_use]
    pub fn enter(&mut self, now: u64) -> Vec<Effect> {
        *self = Self { on: true, ..Self::default() };
        self.still.shown(now);
        vec![Effect::ShowBar { scrub: false }]
    }

    /// Full screen ended.
    #[must_use]
    pub fn exit(&mut self) -> Vec<Effect> {
        if !self.on {
            return Vec::new();
        }
        let mut effects = self.stop_fast();
        effects.push(Effect::Command(Command::Unwatch));
        *self = Self::default();
        effects
    }

    /// The window says whether the control bar shows.
    pub fn set_bar(&mut self, showing: bool) {
        self.bar = showing;
    }

    /// The video reported its state at `now`. While double speed is on until the next key, a pause or a speed the
    /// site sets itself ends it.
    #[must_use]
    pub fn report(&mut self, state: VideoState, now: u64) -> Vec<Effect> {
        if !self.on {
            return Vec::new();
        }
        let effects = match self.hold.video(&state) {
            Some(Release::Restore(rate)) => vec![Effect::FastSign(false), Effect::Command(Command::Rate(rate))],
            Some(Release::Nothing) => vec![Effect::FastSign(false)],
            Some(Release::ShowBar | Release::Toggle { .. }) | None => Vec::new(),
        };
        self.state = Some(state);
        self.state_at = now;
        effects
    }

    /// The bar's "Pointer" button: the page gets its own controls back while the pointer is used on them.
    #[must_use]
    pub fn use_pointer(&mut self) -> Vec<Effect> {
        if !self.on {
            return Vec::new();
        }
        let mut effects = self.stop_fast();
        self.pointer = true;
        effects.extend([Effect::Command(Command::Unwatch), Effect::HideBar]);
        effects
    }

    /// A key went down (`pressed`) or up at `now`. Repeats of a held key are left out by the caller.
    #[must_use]
    pub fn key(&mut self, key: Key, pressed: bool, now: u64) -> Vec<Effect> {
        if !self.on {
            return Vec::new();
        }
        let mut effects = if pressed && key != Key::Ok { self.stop_fast() } else { Vec::new() };
        if self.pointer {
            if key == Key::Back {
                if pressed {
                    self.pointer = false;
                    effects.extend([
                        Effect::PointerOff,
                        Effect::Command(Command::Watch),
                        Effect::ShowBar { scrub: false },
                    ]);
                }
                return effects;
            }
            if key.media_command().is_none() {
                effects.push(Effect::ToPointer);
                return effects;
            }
        }
        if let Some(command) = key.media_command() {
            if pressed {
                effects.extend([Effect::Command(command), Effect::ShowBar { scrub: false }]);
            }
            return effects;
        }
        match key {
            Key::Ok => effects.extend(self.ok(pressed, now)),
            Key::Back if pressed => {
                effects.push(if self.bar { Effect::HideBar } else { Effect::Exit });
            }
            Key::Back => {}
            _ if self.bar => effects.push(Effect::ToBar),
            Key::Left | Key::Right if pressed => {
                let by = if key == Key::Left { -SEEK_S } else { SEEK_S };
                effects.extend([Effect::Command(Command::SeekBy(by)), Effect::ShowBar { scrub: true }]);
            }
            Key::Up | Key::Down if pressed => effects.push(Effect::ShowBar { scrub: false }),
            _ => {}
        }
        effects
    }

    /// OK with the bar hidden: a short press brings the bar up as it is let go, a hold plays the video at double
    /// speed, and so does a long press that didn't repeat, until the next key. With the bar up, OK presses its
    /// buttons; a press that began with it hidden stays a hold if it comes up.
    fn ok(&mut self, pressed: bool, now: u64) -> Vec<Effect> {
        if !pressed {
            if std::mem::take(&mut self.ok_spent) {
                return Vec::new();
            }
            return match self.hold.up(now, self.state.as_ref()) {
                Release::Nothing if self.bar => vec![Effect::ToBar],
                Release::Nothing | Release::Toggle { started: false } => Vec::new(),
                Release::ShowBar => vec![Effect::ShowBar { scrub: false }],
                Release::Restore(rate) => vec![Effect::FastSign(false), Effect::Command(Command::Rate(rate))],
                Release::Toggle { started: true } => {
                    vec![Effect::Command(Command::Rate(HoldFast::FAST)), Effect::FastSign(true)]
                }
            };
        }
        // OK while double speed is on until the next key only ends it: the bar doesn't come up, no hold starts.
        if self.hold.toggled() {
            self.ok_spent = true;
            return self.stop_fast();
        }
        if self.bar && !self.hold.tracking() {
            return vec![Effect::ToBar];
        }
        self.hold.down(now);
        vec![Effect::WatchHold]
    }

    /// OK is still down at `now` (see [`Effect::WatchHold`]).
    #[must_use]
    pub fn ok_held(&mut self, now: u64) -> Vec<Effect> {
        if self.hold.held(now, self.state.as_ref()) {
            vec![Effect::Command(Command::Rate(HoldFast::FAST)), Effect::FastSign(true)]
        } else {
            Vec::new()
        }
    }

    /// OK, still down, repeated (a key held on a keyboard or on a remote that repeats): its release ends a hold.
    pub fn ok_repeated(&mut self) {
        if self.on {
            self.hold.repeat();
        }
    }

    /// Whether OK is down from a press the hold watches.
    #[must_use]
    pub fn watching_hold(&self) -> bool {
        self.hold.tracking()
    }

    /// A hold of OK ends without its release (another key, full screen ends, Sofa goes out of sight): the speed
    /// comes back.
    #[must_use]
    pub fn stop_fast(&mut self) -> Vec<Effect> {
        match self.hold.stop() {
            Some(rate) => vec![Effect::FastSign(false), Effect::Command(Command::Rate(rate))],
            None => Vec::new(),
        }
    }

    /// Once a second in full screen, at `now`: `Some(shows)` when the "still loading" line is to show or go.
    /// `in_sight` is false while the page can't be seen (the video may not report then): back in sight, it gets
    /// the whole delay again.
    #[must_use]
    pub fn tick(&mut self, now: u64, in_sight: bool) -> Option<bool> {
        if !self.on {
            return None;
        }
        if !in_sight {
            self.still.shown(now);
        }
        let show = in_sight && self.still.shows(now, self.state.as_ref().map(|s| s.paused), self.state_at);
        (show != self.still_shown).then(|| {
            self.still_shown = show;
            show
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_stays_awake_only_for_a_video_that_is_watched() {
        assert!(keeps_awake(true, true, true));
        assert!(!keeps_awake(false, true, true));
        assert!(!keeps_awake(true, false, true));
        assert!(!keeps_awake(true, true, false));
    }

    fn state(paused: bool, duration: f64, rate: f64) -> VideoState {
        VideoState {
            position: 12.0,
            duration,
            paused,
            rate,
            subtitle_tracks: 0,
            subtitles_on: false,
            frame: "abc".to_owned(),
        }
    }

    fn prefix(key: &PageKey) -> String {
        let script = key.script();
        let start = script.find("sofa-video:").unwrap_or_default();
        script[start..start + "sofa-video:".len() + 33].to_owned()
    }

    #[test]
    fn only_reports_with_the_key_are_read() {
        let key = PageKey::random();
        assert_ne!(key, PageKey::random());
        assert!(!key.script().contains("__TAG__"));
        let p = prefix(&key);
        assert_eq!(
            key.read(&format!("{p}s12.5,600,0,1.5,2,1,k3j9x")),
            Some(Report::State(VideoState {
                position: 12.5,
                duration: 600.0,
                paused: false,
                rate: 1.5,
                subtitle_tracks: 2,
                subtitles_on: true,
                frame: "k3j9x".to_owned(),
            }))
        );
        assert_eq!(key.read(&format!("{p}p1,k3j9x")), Some(Report::Playing { frame: "k3j9x".to_owned(), on: true }));
        assert_eq!(key.read(&format!("{p}p0,k3j9x")), Some(Report::Playing { frame: "k3j9x".to_owned(), on: false }));
        assert_eq!(key.read("sofa-video:00000000000000000000000000000000 p1,k3j9x"), None);
        assert_eq!(key.read("p1,k3j9x"), None);
    }

    #[test]
    fn reports_that_make_no_sense_are_dropped() {
        let key = PageKey::random();
        let p = prefix(&key);
        for bad in [
            "",
            "s",
            "x1,abc",
            "p2,abc",
            "p1,",
            "p1,a b",
            "p1,aaaaaaaaaaaaaaaaa",
            "p1,abc,extra",
            "s1,2,0,1,0,0",
            "sNaN,600,0,1,0,0,abc",
            "s1,inf,0,1,0,0,abc",
            "s1,600,yes,1,0,0,abc",
            "s1,600,0,1,-1,0,abc",
            "é",
        ] {
            assert_eq!(key.read(&format!("{p}{bad}")), None, "{bad}");
        }
        // A place before the start reads as the start.
        let Some(Report::State(s)) = key.read(&format!("{p}s-3,600,1,1,0,0,abc")) else { panic!("a state") };
        assert!(s.position.abs() < f64::EPSILON && s.paused);
    }

    #[test]
    fn commands_are_built_only_from_known_parts() {
        assert_eq!(
            call(Command::SeekBy(-10.0), "", "").as_deref(),
            Some(r#"typeof sofaVideo==="function"?sofaVideo("seekBy",-10,"",""):"""#)
        );
        assert_eq!(
            call(Command::Go, "k3j9x", "fs:1920:1080").as_deref(),
            Some(r#"typeof sofaVideo==="function"?sofaVideo("go",null,"k3j9x","fs:1920:1080"):"""#)
        );
        assert_eq!(call(Command::Go, "\");alert(1);(\"", ""), None);
        // A number that isn't one, and an answer that isn't "the frame inside", are left out.
        for under in ["\");alert(1);(\"", "fs:1:2:3", "fs:1", "fs::2", "fs:a:b", "fs:1234567:1", "-"] {
            assert_eq!(
                call(Command::Rate(f64::NAN), "", under).as_deref(),
                Some(r#"typeof sofaVideo==="function"?sofaVideo("rate",null,"",""):"""#),
                "{under}"
            );
        }
    }

    #[test]
    fn the_script_takes_every_command() {
        let script = PageKey::random().script();
        for name in [
            "watch", "unwatch", "toggle", "play", "pause", "seekBy", "seekTo", "rate", "subs", "locate", "go", "where",
            "source", "info",
        ] {
            assert_eq!(Command::parse(name, Some(1.0)).map(Command::name), Some(name));
            assert!(script.contains(&format!("case \"{name}\"")), "{name}");
        }
        assert_eq!(Command::parse("seekBy", Some(-10.0)), Some(Command::SeekBy(-10.0)));
        assert_eq!(Command::parse("seekBy", None), None);
        assert_eq!(Command::parse("rate", Some(f64::NAN)), None);
        assert_eq!(Command::parse("alert(1)", None), None);
    }

    #[test]
    fn labels() {
        assert_eq!(time_label(0.0), "0:00");
        assert_eq!(time_label(65.9), "1:05");
        assert_eq!(time_label(3723.0), "1:02:03");
        assert_eq!(time_label(-4.0), "0:00");
        assert_eq!(time_label(f64::NAN), "0:00");
        assert_eq!(rate_label(2.0), "2x");
        assert_eq!(rate_label(1.5), "1.5x");
        assert_eq!(rate_label(0.75), "0.75x");
    }

    #[test]
    fn the_speed_button_goes_round() {
        assert!((next_rate(1.0) - 1.25).abs() < f64::EPSILON);
        assert!((next_rate(2.0) - 0.5).abs() < f64::EPSILON);
        assert!((next_rate(0.5) - 0.75).abs() < f64::EPSILON);
        // A speed the site set itself.
        assert!((next_rate(3.0) - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn timeline_steps_grow_while_held() {
        assert!((scrub_step(0, 600.0) - 10.0).abs() < f64::EPSILON);
        assert!((scrub_step(7, 600.0) - 10.0).abs() < f64::EPSILON);
        assert!((scrub_step(8, 600.0) - 20.0).abs() < f64::EPSILON);
        assert!((scrub_step(400, 600.0) - 60.0).abs() < f64::EPSILON);
        // A long film: a 200th of it.
        assert!((scrub_step(0, 7200.0) - 36.0).abs() < f64::EPSILON);
    }

    #[test]
    fn notices_stay_longer_for_more_words() {
        assert_eq!(notice_ms("Pop-up blocked"), 5000);
        assert_eq!(notice_ms("one two three four five six seven eight nine ten"), 6000);
        assert_eq!(notice_ms(&"word ".repeat(500)), 12_000);
    }

    #[test]
    fn watch_takes_the_largest_video_of_the_page() {
        let small = Candidate::parse("10,20,300,200,1,1,1,12,ad1", 1920.0, 1080.0).expect("a candidate");
        let main = Candidate::parse("100,50,1280,720,0,0,0,600,k3j9x", 1920.0, 1080.0).expect("a candidate");
        assert_eq!(main.frame, "k3j9x");
        assert!(small.muted && small.playing && small.looping);
        let found = [small.clone(), main.clone()];
        assert_eq!(choose(&found), Some(&main));
        // No video, or only ones without a size: nothing to watch.
        assert_eq!(choose(&[]), None);
        let hidden = Candidate::parse("0,0,0,0,0,0,0,0,k3j9x", 1920.0, 1080.0).expect("a candidate");
        assert_eq!(choose(&[hidden]), None);
        // A frame can't count for more than the window it is in.
        let liar = Candidate::parse("0,0,99999,99999,0,0,0,5,ad1", 1920.0, 1080.0).expect("a candidate");
        assert!((liar.area() - 1920.0 * 1080.0).abs() < 1.0);
        // Answers that aren't one.
        for bad in [
            "",
            "-",
            "1,2,3",
            "0,0,a,b,0,0,0,0,x",
            "0,0,1,2,0,0,0,0,bad name!",
            "0,0,1,2,5,0,0,0,x",
            "0,0,NaN,2,0,0,0,0,x",
            "1,2,0,0,0,0,x",
        ] {
            assert_eq!(Candidate::parse(bad, 1920.0, 1080.0), None, "{bad}");
        }
    }

    #[test]
    fn watch_presses_the_middle_of_the_video_through_its_frames() {
        let video = Candidate::parse("100,50,640,360,0,0,0,600,k3j9x", 1920.0, 1080.0).expect("a candidate");
        assert_eq!(press_point(&video, &[], 1920.0, 1080.0), Some((420.0, 230.0)));
        let offsets = [frame_offset("200,300").expect("an offset"), frame_offset("10.5,0").expect("an offset")];
        assert_eq!(press_point(&video, &offsets, 1920.0, 1080.0), Some((630.5, 530.0)));
        // Out of sight: no press.
        assert_eq!(press_point(&video, &[(0.0, 2000.0)], 1920.0, 1080.0), None);
        assert_eq!(press_point(&video, &[(-900.0, 0.0)], 1920.0, 1080.0), None);
        for bad in ["", "-", "1", "a,b", "1,NaN"] {
            assert_eq!(frame_offset(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_play_key_starts_watch_only_when_nothing_plays() {
        assert!(Key::Play.starts_watch(false, false));
        assert!(Key::PlayPause.starts_watch(false, false));
        assert!(!Key::Play.starts_watch(true, false));
        assert!(!Key::Play.starts_watch(false, true));
        assert!(!Key::Pause.starts_watch(false, false));
        assert!(!Key::Forward.starts_watch(false, false));
    }

    #[test]
    fn something_plays_while_any_frame_says_so() {
        let mut playing = Playing::default();
        assert!(playing.report("a", true));
        assert!(!playing.report("b", true));
        assert!(!playing.report("a", true));
        assert!(!playing.report("a", false));
        assert!(playing.any());
        assert!(playing.report("b", false));
        assert!(!playing.report("b", false));
        assert!(playing.report("c", true));
        assert!(playing.clear());
        assert!(!playing.clear());
    }

    #[test]
    fn a_hold_starts_after_a_moment_on_a_playing_video() {
        let mut hold = HoldFast::default();
        let playing = state(false, 600.0, 1.5);
        hold.down(1000);
        assert!(!hold.held(1100, Some(&playing)));
        assert!(hold.held(1300, Some(&playing)));
        assert!(hold.holding());
        // Once started it doesn't start again.
        assert!(!hold.held(1400, Some(&playing)));
        hold.repeat();
        assert_eq!(hold.up(1500, Some(&playing)), Release::Restore(1.5));
        assert!(!hold.holding() && !hold.tracking());
    }

    #[test]
    fn a_short_press_shows_the_bar_on_release() {
        let mut hold = HoldFast::default();
        hold.down(0);
        assert_eq!(hold.up(150, None), Release::ShowBar);
        // A release without its press (it went down with the bar up).
        assert_eq!(hold.up(250, None), Release::Nothing);
        assert!(!hold.held(5000, Some(&state(false, 600.0, 1.0))));
    }

    #[test]
    fn no_hold_on_a_paused_live_or_fast_video() {
        for refused in [state(true, 600.0, 1.0), state(false, 0.0, 1.0), state(false, 600.0, 2.0)] {
            let mut hold = HoldFast::default();
            hold.down(0);
            assert!(!hold.held(1000, Some(&refused)), "{refused:?}");
            assert_eq!(hold.up(1000, Some(&refused)), Release::ShowBar);
        }
        let mut hold = HoldFast::default();
        hold.down(0);
        assert!(!hold.held(1000, None));
        // A video that starts to play while OK is held speeds up then.
        assert!(hold.held(2000, Some(&state(false, 600.0, 1.0))));
        assert_eq!(hold.stop(), Some(1.0));
        assert_eq!(hold.stop(), None);
        assert_eq!(hold.up(2100, None), Release::Nothing);
    }

    #[test]
    fn still_loading_shows_after_a_quiet_quarter_minute() {
        let mut still = StillLoading::default();
        still.shown(1000);
        // Never reported: perhaps no video at all.
        assert!(!still.shows(60_000, None, 0));
        // Paused: it isn't meant to move.
        assert!(!still.shows(60_000, Some(true), 2000));
        assert!(!still.shows(16_999, Some(false), 2000));
        assert!(still.shows(17_000, Some(false), 2000));
        // A report from before this full screen counts from when it began.
        assert!(!still.shows(15_999, Some(false), 0));
        assert!(still.shows(16_000, Some(false), 0));
    }

    fn full_screen() -> FullScreen {
        let mut fs = FullScreen::default();
        assert_eq!(fs.enter(0), [Effect::ShowBar { scrub: false }]);
        fs
    }

    #[test]
    fn keys_do_nothing_outside_full_screen() {
        let mut fs = FullScreen::default();
        assert!(fs.key(Key::Left, true, 0).is_empty());
        assert!(fs.exit().is_empty());
        assert!(fs.use_pointer().is_empty());
        assert_eq!(fs.tick(100_000, true), None);
    }

    #[test]
    fn arrows_with_the_bar_hidden_seek_or_show_it() {
        let mut fs = full_screen();
        assert_eq!(
            fs.key(Key::Left, true, 0),
            [Effect::Command(Command::SeekBy(-10.0)), Effect::ShowBar { scrub: true }]
        );
        assert_eq!(
            fs.key(Key::Right, true, 0),
            [Effect::Command(Command::SeekBy(10.0)), Effect::ShowBar { scrub: true }]
        );
        assert!(fs.key(Key::Right, false, 0).is_empty());
        assert_eq!(fs.key(Key::Up, true, 0), [Effect::ShowBar { scrub: false }]);
        assert_eq!(fs.key(Key::Down, true, 0), [Effect::ShowBar { scrub: false }]);
    }

    #[test]
    fn keys_are_the_bars_while_it_is_up() {
        let mut fs = full_screen();
        fs.set_bar(true);
        for key in [Key::Left, Key::Right, Key::Up, Key::Down, Key::Ok] {
            assert_eq!(fs.key(key, true, 0), [Effect::ToBar], "{key:?}");
            assert_eq!(fs.key(key, false, 0), [Effect::ToBar], "{key:?}");
        }
        assert_eq!(fs.key(Key::Back, true, 0), [Effect::HideBar]);
        assert!(fs.key(Key::Back, false, 0).is_empty());
        fs.set_bar(false);
        assert_eq!(fs.key(Key::Back, true, 0), [Effect::Exit]);
    }

    #[test]
    fn media_keys_work_with_or_without_the_bar() {
        for bar in [false, true] {
            let mut fs = full_screen();
            fs.set_bar(bar);
            let show = Effect::ShowBar { scrub: false };
            assert_eq!(fs.key(Key::PlayPause, true, 0), [Effect::Command(Command::Toggle), show.clone()]);
            assert_eq!(fs.key(Key::Play, true, 0), [Effect::Command(Command::Play), show.clone()]);
            assert_eq!(fs.key(Key::Pause, true, 0), [Effect::Command(Command::Pause), show.clone()]);
            assert_eq!(fs.key(Key::Stop, true, 0), [Effect::Command(Command::Pause), show.clone()]);
            assert_eq!(fs.key(Key::Forward, true, 0), [Effect::Command(Command::SeekBy(10.0)), show.clone()]);
            assert_eq!(fs.key(Key::Rewind, true, 0), [Effect::Command(Command::SeekBy(-10.0)), show.clone()]);
            assert_eq!(fs.key(Key::Subtitles, true, 0), [Effect::Command(Command::Subtitles), show]);
            assert!(fs.key(Key::PlayPause, false, 0).is_empty());
            assert!(fs.key(Key::Subtitles, false, 0).is_empty());
        }
    }

    #[test]
    fn ok_pressed_shows_the_bar_when_let_go() {
        let mut fs = full_screen();
        assert!(fs.report(state(false, 600.0, 1.0), 0).is_empty());
        assert_eq!(fs.key(Key::Ok, true, 1000), [Effect::WatchHold]);
        assert!(fs.watching_hold());
        assert!(fs.ok_held(1100).is_empty());
        assert_eq!(fs.key(Key::Ok, false, 1200), [Effect::ShowBar { scrub: false }]);
        assert!(!fs.watching_hold());
    }

    #[test]
    fn ok_held_plays_fast_until_let_go() {
        let mut fs = full_screen();
        assert!(fs.report(state(false, 600.0, 1.5), 0).is_empty());
        assert_eq!(fs.key(Key::Ok, true, 1000), [Effect::WatchHold]);
        assert_eq!(fs.ok_held(1300), [Effect::Command(Command::Rate(2.0)), Effect::FastSign(true)]);
        assert!(fs.ok_held(1400).is_empty());
        // A held key repeats.
        fs.ok_repeated();
        // The bar coming up meanwhile (a media key, say) doesn't take the release away.
        fs.set_bar(true);
        assert_eq!(fs.key(Key::Ok, false, 3000), [Effect::FastSign(false), Effect::Command(Command::Rate(1.5))]);
    }

    #[test]
    fn a_long_press_without_repeats_plays_fast_until_the_next_key() {
        let fast = [Effect::Command(Command::Rate(2.0)), Effect::FastSign(true)];
        let back = [Effect::FastSign(false), Effect::Command(Command::Rate(1.5))];
        let mut fs = full_screen();
        assert!(fs.report(state(false, 600.0, 1.5), 0).is_empty());
        // OK sent once, let go half a second later: the hold that started stays on.
        let _ = fs.key(Key::Ok, true, 1000);
        assert_eq!(fs.ok_held(1300), fast);
        assert!(fs.key(Key::Ok, false, 1550).is_empty());
        assert!(fs.ok_held(1700).is_empty());
        // The next OK only ends it: no bar, no new hold, nothing on its release.
        assert_eq!(fs.key(Key::Ok, true, 9000), back);
        assert!(fs.key(Key::Ok, false, 9100).is_empty());
        assert!(!fs.watching_hold());
        // A press let go before the hold's check came starts it on its release.
        let _ = fs.key(Key::Ok, true, 10_000);
        assert_eq!(fs.key(Key::Ok, false, 10_460), fast);
        // Any other key ends it and then does what it does.
        assert_eq!(
            fs.key(Key::Left, true, 20_000),
            [
                back[0].clone(),
                back[1].clone(),
                Effect::Command(Command::SeekBy(-10.0)),
                Effect::ShowBar { scrub: true }
            ]
        );
        // Shorter, or with a repeat, it is a press or a hold as before.
        let _ = fs.key(Key::Ok, true, 30_000);
        assert_eq!(fs.key(Key::Ok, false, 30_440), [Effect::ShowBar { scrub: false }]);
        let _ = fs.key(Key::Ok, true, 40_000);
        assert_eq!(fs.ok_held(40_300), fast);
        fs.ok_repeated();
        assert_eq!(fs.key(Key::Ok, false, 40_550), back);
        // On a paused video a long press brings the bar up.
        assert!(fs.report(state(true, 600.0, 1.0), 41_000).is_empty());
        let _ = fs.key(Key::Ok, true, 50_000);
        assert_eq!(fs.key(Key::Ok, false, 50_600), [Effect::ShowBar { scrub: false }]);
    }

    #[test]
    fn fast_until_the_next_key_follows_the_video() {
        let mut fs = full_screen();
        assert!(fs.report(state(false, 600.0, 1.0), 0).is_empty());
        let _ = fs.key(Key::Ok, true, 1000);
        let _ = fs.ok_held(1300);
        let _ = fs.key(Key::Ok, false, 1600);
        // A report from before the video took 2× isn't the site's own speed.
        assert!(fs.report(state(false, 600.0, 1.0), 1650).is_empty());
        assert!(fs.report(state(false, 600.0, 2.0), 2000).is_empty());
        // Paused: the speed from before comes back.
        assert_eq!(
            fs.report(state(true, 600.0, 2.0), 3000),
            [Effect::FastSign(false), Effect::Command(Command::Rate(1.0))]
        );
        // The site sets a speed of its own after 2× took: it stays, and only the sign goes.
        assert!(fs.report(state(false, 600.0, 1.0), 4000).is_empty());
        let _ = fs.key(Key::Ok, true, 5000);
        let _ = fs.ok_held(5300);
        let _ = fs.key(Key::Ok, false, 5600);
        assert!(fs.report(state(false, 600.0, 2.0), 6000).is_empty());
        assert_eq!(fs.report(state(false, 600.0, 1.25), 7000), [Effect::FastSign(false)]);
        // Ended, the next OK is a press of its own again.
        assert_eq!(fs.key(Key::Ok, true, 8000), [Effect::WatchHold]);
        assert_eq!(fs.key(Key::Ok, false, 8100), [Effect::ShowBar { scrub: false }]);
        // Leaving full screen ends it too.
        let _ = fs.key(Key::Ok, true, 9000);
        let _ = fs.ok_held(9300);
        let _ = fs.key(Key::Ok, false, 9600);
        assert_eq!(
            fs.exit(),
            [Effect::FastSign(false), Effect::Command(Command::Rate(1.25)), Effect::Command(Command::Unwatch)]
        );
    }

    #[test]
    fn another_key_or_leaving_ends_a_hold() {
        let mut fs = full_screen();
        assert!(fs.report(state(false, 600.0, 1.0), 0).is_empty());
        let _ = fs.key(Key::Ok, true, 0);
        let _ = fs.ok_held(500);
        assert_eq!(
            fs.key(Key::Right, true, 600),
            [
                Effect::FastSign(false),
                Effect::Command(Command::Rate(1.0)),
                Effect::Command(Command::SeekBy(10.0)),
                Effect::ShowBar { scrub: true }
            ]
        );
        // OK's release then finds nothing to do.
        assert!(fs.key(Key::Ok, false, 700).is_empty());

        let _ = fs.key(Key::Ok, true, 1000);
        let _ = fs.ok_held(1500);
        assert_eq!(
            fs.exit(),
            [Effect::FastSign(false), Effect::Command(Command::Rate(1.0)), Effect::Command(Command::Unwatch)]
        );
        assert!(!fs.on());
    }

    #[test]
    fn the_pointer_takes_the_keys_until_back() {
        let mut fs = full_screen();
        fs.set_bar(true);
        assert_eq!(fs.use_pointer(), [Effect::Command(Command::Unwatch), Effect::HideBar]);
        fs.set_bar(false);
        assert!(fs.pointer());
        for key in [Key::Left, Key::Ok, Key::Up] {
            assert_eq!(fs.key(key, true, 0), [Effect::ToPointer], "{key:?}");
            assert_eq!(fs.key(key, false, 0), [Effect::ToPointer], "{key:?}");
        }
        // The media keys still drive the video.
        assert_eq!(
            fs.key(Key::PlayPause, true, 0),
            [Effect::Command(Command::Toggle), Effect::ShowBar { scrub: false }]
        );
        fs.set_bar(false);
        assert_eq!(
            fs.key(Key::Back, true, 0),
            [Effect::PointerOff, Effect::Command(Command::Watch), Effect::ShowBar { scrub: false }]
        );
        assert!(!fs.pointer());
        assert!(fs.key(Key::Back, false, 0).is_empty());
    }

    #[test]
    fn the_still_loading_line_comes_and_goes() {
        let mut fs = full_screen();
        // Nothing reported yet.
        assert_eq!(fs.tick(20_000, true), None);
        assert!(fs.report(state(false, 600.0, 1.0), 21_000).is_empty());
        assert_eq!(fs.tick(35_000, true), None);
        assert_eq!(fs.tick(36_000, true), Some(true));
        assert_eq!(fs.tick(37_000, true), None);
        // It moves again.
        assert!(fs.report(state(false, 600.0, 1.0), 37_500).is_empty());
        assert_eq!(fs.tick(38_000, true), Some(false));
        // Out of sight it never shows, and the wait starts over once back.
        assert_eq!(fs.tick(60_000, false), None);
        assert_eq!(fs.tick(61_000, true), None);
        assert_eq!(fs.tick(75_000, true), Some(true));
        assert_eq!(fs.tick(76_000, false), Some(false));
        // A report outside full screen is not kept.
        let _ = fs.exit();
        assert!(fs.report(state(false, 600.0, 1.0), 80_000).is_empty());
        assert!(fs.state().is_none());
    }
}
