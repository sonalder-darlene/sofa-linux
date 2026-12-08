//! `VideoControl`, Sofa's controls for the video of one tab ([`sofa_core::video`]) as QML sees them. Each page view
//! has one; the view hands it what the page's video script reports and the keys while the page is in full screen,
//! and carries out what it signals.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        /// One tab's video controls.
        #[qobject]
        #[qml_element]
        #[qproperty(bool, playing)]
        #[qproperty(bool, full_screen, cxx_name = "fullScreen")]
        #[qproperty(bool, pointer_mode, cxx_name = "pointerMode")]
        #[qproperty(bool, known)]
        #[qproperty(f64, position)]
        #[qproperty(f64, duration)]
        #[qproperty(bool, paused)]
        #[qproperty(f64, rate)]
        #[qproperty(i32, subtitle_tracks, cxx_name = "subtitleTracks")]
        #[qproperty(bool, subtitles_on, cxx_name = "subtitlesOn")]
        type VideoControl = super::VideoControlRust;

        /// A console message from the page: true when it was the video script's.
        #[qinvokable]
        fn report(self: Pin<&mut Self>, message: &QString) -> bool;
        /// Another page loads in the tab, or its process ended: nothing plays any more.
        #[qinvokable]
        #[cxx_name = "pageStarted"]
        fn page_started(self: Pin<&mut Self>);
        /// The line of script that gives one frame `cmd` with its number (NaN: none), for the frame named `frame`
        /// when one is meant; `under` is what the frame around it answered. "" when there is nothing to run.
        #[qinvokable]
        fn call(&self, cmd: &QString, value: f64, frame: &QString, under: &QString) -> QString;
        /// Whether a frame's answer to a command keeps it from the frames inside it.
        #[qinvokable]
        fn taken(&self, answer: &QString) -> bool;

        /// The page went to full screen.
        #[qinvokable]
        fn enter(self: Pin<&mut Self>);
        /// The page's full screen ended.
        #[qinvokable]
        fn exit(self: Pin<&mut Self>);
        /// The window says whether the control bar shows.
        #[qinvokable]
        #[cxx_name = "setBarShown"]
        fn set_bar_shown(self: Pin<&mut Self>, shown: bool);
        /// A key (a `Qt::Key`) went down or up while the page is in full screen. False for a key the controls
        /// don't know.
        #[qinvokable]
        fn key(self: Pin<&mut Self>, key: i32, pressed: bool) -> bool;
        /// A media key went down or up while the page is in front, in full screen or not. False for a key the
        /// controls don't know.
        #[qinvokable]
        #[cxx_name = "mediaKey"]
        fn media_key(self: Pin<&mut Self>, key: i32, pressed: bool) -> bool;
        /// OK is still down (every tenth of a second after `holdWatched`, until OK's release).
        #[qinvokable]
        #[cxx_name = "okHeld"]
        fn ok_held(self: Pin<&mut Self>);
        /// A key (a `Qt::Key`), still down, repeated while the page is in full screen.
        #[qinvokable]
        #[cxx_name = "keyRepeated"]
        fn key_repeated(self: Pin<&mut Self>, key: i32);
        /// Whether OK is down from a press that may become a hold.
        #[qinvokable]
        #[cxx_name = "watchingHold"]
        fn watching_hold(&self) -> bool;
        /// A hold of OK ends without its release (Sofa goes out of sight, something covers the video).
        #[qinvokable]
        #[cxx_name = "stopFast"]
        fn stop_fast(self: Pin<&mut Self>);
        /// The bar's "Pointer" button.
        #[qinvokable]
        #[cxx_name = "usePointer"]
        fn use_pointer(self: Pin<&mut Self>);
        /// Once a second in full screen; `in_sight`: the video can be seen.
        #[qinvokable]
        fn tick(self: Pin<&mut Self>, in_sight: bool);

        /// "1:05" for a place in a video.
        #[qinvokable]
        #[cxx_name = "timeLabel"]
        fn time_label(&self, seconds: f64) -> QString;
        /// "1.5x" for a speed.
        #[qinvokable]
        #[cxx_name = "rateLabel"]
        fn rate_label(&self, rate: f64) -> QString;
        /// The speed after `rate` on the speed button.
        #[qinvokable]
        #[cxx_name = "nextRate"]
        fn next_rate(&self, rate: f64) -> f64;
        /// How far one step on the timeline goes, in seconds, `steps` steps after the key went down.
        #[qinvokable]
        #[cxx_name = "scrubStep"]
        fn scrub_step(&self, steps: i32, duration: f64) -> f64;
        /// How long a notice over the video stays, in milliseconds.
        #[qinvokable]
        #[cxx_name = "noticeTime"]
        fn notice_time(&self, text: &QString) -> i32;
        /// Watch's choice among the frames' answers to "locate" (one a line), in a window of `width` × `height` CSS
        /// pixels: the answer of the frame with the page's main video, or "" when the page has none.
        #[qinvokable]
        #[cxx_name = "watchChoice"]
        fn watch_choice(&self, answers: &QString, width: f64, height: f64) -> QString;
        /// What the page's main video shows, from its frames' answers to "info" (one a line), as JSON:
        /// `{"width", "height", "frames", "dropped"` (null when not counted)`, "measured"` (enough frame times came)`,
        /// "rate"` ("" when none could be worked out)`, "codecs"` (the engine answered)`, "hardware", "software"`
        /// (codec names)`, "ratio", "screenWidth", "screenHeight", "viewport", "videoWidth"}`; "" when the page has
        /// no video.
        #[qinvokable]
        #[cxx_name = "videoInfo"]
        fn video_info(&self, answers: &QString) -> QString;
        /// Whether the screen should be kept awake for this page's video: one plays, the page is the one in front
        /// (`page_in_front`) and Sofa's window can be seen (`window_shown`).
        #[qinvokable]
        #[cxx_name = "keepsAwake"]
        fn keeps_awake(&self, page_in_front: bool, window_shown: bool) -> bool;
        /// The name of the frame that gave `answer` to "locate".
        #[qinvokable]
        #[cxx_name = "watchFrame"]
        fn watch_frame(&self, answer: &QString) -> QString;
        /// Where Watch presses for the video of `answer`, as "X,Y" in the window's CSS pixels: `offsets` are the
        /// answers to "where" of the frames around it (one a line, outermost first). "" when the video is out of
        /// sight, or an answer isn't one.
        #[qinvokable]
        #[cxx_name = "watchPress"]
        fn watch_press(&self, answer: &QString, offsets: &QString, width: f64, height: f64) -> QString;

        /// A play key on a page where nothing plays: Watch should start.
        #[qsignal]
        #[cxx_name = "watchWanted"]
        fn watch_wanted(self: Pin<&mut Self>);
        /// `cmd` goes to the page's video, with `value` when `has_value`.
        #[qsignal]
        fn command(self: Pin<&mut Self>, cmd: QString, value: f64, has_value: bool);
        /// The control bar comes up (or stays five more seconds), on the timeline when `scrub`.
        #[qsignal]
        #[cxx_name = "barWanted"]
        fn bar_wanted(self: Pin<&mut Self>, scrub: bool);
        /// The control bar goes.
        #[qsignal]
        #[cxx_name = "barUnwanted"]
        fn bar_unwanted(self: Pin<&mut Self>);
        /// Full screen is to end.
        #[qsignal]
        #[cxx_name = "exitWanted"]
        fn exit_wanted(self: Pin<&mut Self>);
        /// The "Playing at 2x" sign shows or goes.
        #[qsignal]
        #[cxx_name = "fastSign"]
        fn fast_sign(self: Pin<&mut Self>, on: bool);
        /// OK went down with the bar hidden: `okHeld` is to be called until its release.
        #[qsignal]
        #[cxx_name = "holdWatched"]
        fn hold_watched(self: Pin<&mut Self>);
        /// The key is the pointer's.
        #[qsignal]
        #[cxx_name = "pointerKey"]
        fn pointer_key(self: Pin<&mut Self>, key: i32, pressed: bool);
        /// The key is the control bar's.
        #[qsignal]
        #[cxx_name = "barKey"]
        fn bar_key(self: Pin<&mut Self>, key: i32, pressed: bool);
        /// The "still loading" line shows or goes.
        #[qsignal]
        #[cxx_name = "stillLoading"]
        fn still_loading(self: Pin<&mut Self>, on: bool);
    }
}

use std::pin::Pin;
use std::time::Instant;

use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use sofa_core::video::{self, Candidate, Command, Effect, FullScreen, Key, Playing, Report};
use sofa_core::video_info::{Info, frame_rate, rate_label};

/// State behind [`qobject::VideoControl`].
#[derive(Debug)]
pub struct VideoControlRust {
    playing: bool,
    full_screen: bool,
    pointer_mode: bool,
    /// Whether the video in full screen has reported its state.
    known: bool,
    position: f64,
    duration: f64,
    paused: bool,
    rate: f64,
    subtitle_tracks: i32,
    subtitles_on: bool,
    frames: Playing,
    screen: FullScreen,
    started: Instant,
}

impl Default for VideoControlRust {
    fn default() -> Self {
        Self {
            playing: false,
            full_screen: false,
            pointer_mode: false,
            known: false,
            position: 0.0,
            duration: 0.0,
            paused: true,
            rate: 1.0,
            subtitle_tracks: 0,
            subtitles_on: false,
            frames: Playing::default(),
            screen: FullScreen::default(),
            started: Instant::now(),
        }
    }
}

impl VideoControlRust {
    /// Milliseconds since these controls were made.
    fn now(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

/// The key of the video controls for a `Qt::Key`.
fn key_of(qt: i32) -> Option<Key> {
    // Qt::Key values (qnamespace.h).
    Some(match qt {
        0x0100_0004 | 0x0100_0005 | 0x0101_0000 => Key::Ok, // Return, Enter, Select
        0x0100_0012 => Key::Left,
        0x0100_0014 => Key::Right,
        0x0100_0013 => Key::Up,
        0x0100_0015 => Key::Down,
        0x0100_0000 | 0x0100_0061 => Key::Back, // Escape, Back
        _ => return media_key_of(qt),
    })
}

/// The key of the video controls for a media `Qt::Key`.
fn media_key_of(qt: i32) -> Option<Key> {
    Some(match qt {
        0x0100_0080 => Key::Play,      // MediaPlay
        0x0100_0085 => Key::Pause,     // MediaPause
        0x0100_0086 => Key::PlayPause, // MediaTogglePlayPause
        0x0100_0081 => Key::Stop,      // MediaStop
        0x0100_0102 => Key::Forward,   // AudioForward
        0x0100_00c5 => Key::Rewind,    // AudioRewind
        0x0100_0105 => Key::Subtitles, // Subtitle
        _ => return None,
    })
}

impl qobject::VideoControl {
    fn report(mut self: Pin<&mut Self>, message: &QString) -> bool {
        let message = String::from(message);
        match crate::video_key().read(&message) {
            None => false,
            Some(Report::Playing { frame, on }) => {
                if self.as_mut().rust_mut().frames.report(&frame, on) {
                    let any = self.frames.any();
                    self.set_playing(any);
                }
                true
            }
            Some(Report::State(state)) => {
                if !self.screen.on() {
                    return true;
                }
                self.as_mut().set_position(state.position);
                self.as_mut().set_duration(state.duration);
                self.as_mut().set_paused(state.paused);
                self.as_mut().set_rate(state.rate);
                self.as_mut().set_subtitle_tracks(i32::try_from(state.subtitle_tracks).unwrap_or(i32::MAX));
                self.as_mut().set_subtitles_on(state.subtitles_on);
                self.as_mut().set_known(true);
                let effects = {
                    let mut this = self.as_mut().rust_mut();
                    let now = this.now();
                    this.screen.report(state, now)
                };
                self.carry_out(effects, 0, true);
                true
            }
        }
    }

    fn page_started(mut self: Pin<&mut Self>) {
        if self.as_mut().rust_mut().frames.clear() {
            self.set_playing(false);
        }
    }

    fn call(&self, cmd: &QString, value: f64, frame: &QString, under: &QString) -> QString {
        let value = (!value.is_nan()).then_some(value);
        let script = Command::parse(&String::from(cmd), value)
            .and_then(|command| video::call(command, &String::from(frame), &String::from(under)));
        QString::from(script.unwrap_or_default().as_str())
    }

    fn taken(&self, answer: &QString) -> bool {
        String::from(answer) == video::TAKEN
    }

    fn enter(mut self: Pin<&mut Self>) {
        let effects = {
            let mut this = self.as_mut().rust_mut();
            let now = this.now();
            this.screen.enter(now)
        };
        self.as_mut().set_known(false);
        self.as_mut().set_pointer_mode(false);
        self.as_mut().set_full_screen(true);
        self.carry_out(effects, 0, true);
    }

    fn exit(mut self: Pin<&mut Self>) {
        let effects = self.as_mut().rust_mut().screen.exit();
        self.as_mut().carry_out(effects, 0, false);
        self.as_mut().set_full_screen(false);
        self.as_mut().set_pointer_mode(false);
        self.set_known(false);
    }

    fn set_bar_shown(self: Pin<&mut Self>, shown: bool) {
        self.rust_mut().screen.set_bar(shown);
    }

    fn key(mut self: Pin<&mut Self>, key: i32, pressed: bool) -> bool {
        let Some(known) = key_of(key) else { return false };
        let effects = {
            let mut this = self.as_mut().rust_mut();
            let now = this.now();
            this.screen.key(known, pressed, now)
        };
        self.carry_out(effects, key, pressed);
        true
    }

    fn media_key(mut self: Pin<&mut Self>, key: i32, pressed: bool) -> bool {
        let Some(known) = media_key_of(key) else { return false };
        if self.screen.on() {
            return self.key(key, pressed);
        }
        // On the page, outside full screen: a play key with nothing playing starts Watch; otherwise the key goes to
        // the page's video as it is.
        if pressed && known.starts_watch(*self.playing(), false) {
            self.as_mut().watch_wanted();
        } else if pressed && let Some(command) = known.media_command() {
            self.as_mut().send(command);
        }
        true
    }

    fn ok_held(mut self: Pin<&mut Self>) {
        let effects = {
            let mut this = self.as_mut().rust_mut();
            let now = this.now();
            this.screen.ok_held(now)
        };
        self.carry_out(effects, 0, true);
    }

    fn key_repeated(self: Pin<&mut Self>, key: i32) {
        if key_of(key) == Some(Key::Ok) {
            self.rust_mut().screen.ok_repeated();
        }
    }

    fn watching_hold(&self) -> bool {
        self.screen.watching_hold()
    }

    fn stop_fast(mut self: Pin<&mut Self>) {
        let effects = self.as_mut().rust_mut().screen.stop_fast();
        self.carry_out(effects, 0, true);
    }

    fn use_pointer(mut self: Pin<&mut Self>) {
        let effects = self.as_mut().rust_mut().screen.use_pointer();
        let pointer = self.screen.pointer();
        self.as_mut().set_pointer_mode(pointer);
        self.carry_out(effects, 0, true);
    }

    fn tick(mut self: Pin<&mut Self>, in_sight: bool) {
        let change = {
            let mut this = self.as_mut().rust_mut();
            let now = this.now();
            this.screen.tick(now, in_sight)
        };
        if let Some(on) = change {
            self.still_loading(on);
        }
    }

    fn time_label(&self, seconds: f64) -> QString {
        QString::from(video::time_label(seconds).as_str())
    }

    fn rate_label(&self, rate: f64) -> QString {
        QString::from(video::rate_label(rate).as_str())
    }

    fn next_rate(&self, rate: f64) -> f64 {
        video::next_rate(rate)
    }

    fn scrub_step(&self, steps: i32, duration: f64) -> f64 {
        video::scrub_step(u32::try_from(steps).unwrap_or(0), duration)
    }

    fn watch_choice(&self, answers: &QString, width: f64, height: f64) -> QString {
        let answers = String::from(answers);
        let found: Vec<(Candidate, &str)> = answers
            .lines()
            .filter_map(|line| Candidate::parse(line, width, height).map(|candidate| (candidate, line)))
            .collect();
        let candidates: Vec<Candidate> = found.iter().map(|(candidate, _)| candidate.clone()).collect();
        let line = video::choose(&candidates)
            .and_then(|best| found.iter().find(|(candidate, _)| candidate == best))
            .map_or("", |(_, line)| line);
        QString::from(line)
    }

    fn watch_frame(&self, answer: &QString) -> QString {
        let found = Candidate::parse(&String::from(answer), 0.0, 0.0);
        QString::from(found.map(|candidate| candidate.frame).unwrap_or_default().as_str())
    }

    fn watch_press(&self, answer: &QString, offsets: &QString, width: f64, height: f64) -> QString {
        let point = || {
            let video = Candidate::parse(&String::from(answer), width, height)?;
            let offsets: Vec<(f64, f64)> =
                String::from(offsets).lines().map(video::frame_offset).collect::<Option<_>>()?;
            video::press_point(&video, &offsets, width, height)
        };
        QString::from(point().map(|(x, y)| format!("{x},{y}")).unwrap_or_default().as_str())
    }

    fn video_info(&self, answers: &QString) -> QString {
        let Some(info) = Info::of_page(String::from(answers).lines()) else { return QString::from("") };
        let rate = info.frame_times.as_deref().and_then(frame_rate).map(rate_label).unwrap_or_default();
        let json = serde_json::json!({
            "width": info.width, "height": info.height,
            "frames": info.frames.map(|(total, _)| total), "dropped": info.frames.map(|(_, dropped)| dropped),
            "measured": info.frame_times.is_some(), "rate": rate,
            "codecs": !info.codecs.is_empty(),
            "hardware": info.hardware().collect::<Vec<_>>(), "software": info.software().collect::<Vec<_>>(),
            "ratio": info.pixel_ratio, "screenWidth": info.screen.0, "screenHeight": info.screen.1,
            "viewport": info.viewport_width, "videoWidth": info.video_width,
        });
        QString::from(json.to_string().as_str())
    }

    fn keeps_awake(&self, page_in_front: bool, window_shown: bool) -> bool {
        video::keeps_awake(self.playing, page_in_front, window_shown)
    }

    fn notice_time(&self, text: &QString) -> i32 {
        i32::try_from(video::notice_ms(&String::from(text))).unwrap_or(i32::MAX)
    }

    /// Signals a command for the page's video.
    fn send(self: Pin<&mut Self>, command: Command) {
        let value = command.value();
        self.command(QString::from(command.name()), value.unwrap_or_default(), value.is_some());
    }

    /// Signals what a key led to, in order. `key` and `pressed` are the key's own, for the effects that pass it on.
    fn carry_out(mut self: Pin<&mut Self>, effects: Vec<Effect>, key: i32, pressed: bool) {
        for effect in effects {
            match effect {
                Effect::Command(command) => self.as_mut().send(command),
                Effect::ShowBar { scrub } => self.as_mut().bar_wanted(scrub),
                Effect::HideBar => self.as_mut().bar_unwanted(),
                Effect::Exit => self.as_mut().exit_wanted(),
                Effect::FastSign(on) => self.as_mut().fast_sign(on),
                Effect::WatchHold => self.as_mut().hold_watched(),
                Effect::PointerOff => self.as_mut().set_pointer_mode(false),
                Effect::ToPointer => self.as_mut().pointer_key(key, pressed),
                Effect::ToBar => self.as_mut().bar_key(key, pressed),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qt_keys_map_to_the_controls_keys() {
        assert_eq!(key_of(0x0100_0004), Some(Key::Ok));
        assert_eq!(key_of(0x0101_0000), Some(Key::Ok));
        assert_eq!(key_of(0x0100_0000), Some(Key::Back));
        assert_eq!(key_of(0x0100_0061), Some(Key::Back));
        assert_eq!(key_of(0x0100_0012), Some(Key::Left));
        assert_eq!(key_of(0x0100_0086), Some(Key::PlayPause));
        assert_eq!(key_of(0x0100_0080), Some(Key::Play));
        assert_eq!(key_of(0x0100_0085), Some(Key::Pause));
        assert_eq!(key_of(0x0100_0081), Some(Key::Stop));
        assert_eq!(key_of(0x0100_0102), Some(Key::Forward));
        assert_eq!(key_of(0x0100_00c5), Some(Key::Rewind));
        assert_eq!(key_of(0x0100_0105), Some(Key::Subtitles));
        // A letter, and the keys that stay the page's.
        assert_eq!(key_of(0x41), None);
        assert_eq!(media_key_of(0x0100_0004), None);
        assert_eq!(media_key_of(0x0100_0083), None); // MediaNext
    }
}
