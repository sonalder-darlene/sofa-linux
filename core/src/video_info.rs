//! Video info: what the page's main video shows, for someone who wonders why it looks soft or stutters.
//!
//! Each frame's video script answers "info" with one line about its largest video (or the one in full screen):
//! the size of its picture, the frames shown and dropped, the page's geometry, which common codecs the engine says
//! it decodes in hardware at that size, and, once enough frames were shown, their media times. [`Info::of_page`]
//! picks the page's main video among the frames' answers, and [`frame_rate`] turns the times into a frame rate.

/// The rates video uses. Anything else (or a mix) is "unknown": no rate beats a wrong one.
const STANDARD_RATES: [f64; 8] = [24000.0 / 1001.0, 24.0, 25.0, 30000.0 / 1001.0, 30.0, 50.0, 60000.0 / 1001.0, 60.0];
/// A film at 23.976 and one at 24 differ by 0.1 %; times to the millisecond over 5 s stay within 0.02 %.
const SNAP: f64 = 0.0005;
/// Fewest frame times, and the shortest span of them in seconds, a rate is worked out from.
const MIN_FRAMES: usize = 100;
const MIN_SPAN: f64 = 5.0;
/// Most frame times an answer may carry (the script sends about 5.5 s of them).
const MAX_FRAMES: usize = 2000;
/// Most codecs an answer may name.
const MAX_CODECS: usize = 8;

/// A codec the engine was asked about, at the video's size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Codec {
    /// Its usual name: H.264, VP9, AV1, HEVC.
    pub name: String,
    /// The engine can play it.
    pub supported: bool,
    /// The engine says it plays it without much power: a hardware decoder exists for it.
    pub efficient: bool,
}

impl Codec {
    /// Reads `NAME:SUPPORTED:EFFICIENT` (the flags 0 or 1).
    fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split(':');
        let (name, supported, efficient) = (parts.next()?, parts.next()?, parts.next()?);
        let flag = |f: &str| match f {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        };
        let plain = !name.is_empty() && name.len() <= 16 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.');
        (parts.next().is_none() && plain).then_some(())?;
        Some(Self { name: name.to_owned(), supported: flag(supported)?, efficient: flag(efficient)? })
    }
}

/// What a frame's video shows, as the frame answers "info".
#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    /// How much of its frame the video covers, in CSS pixels squared.
    area: f64,
    /// The picture's size in its own pixels; 0 × 0 until the video has loaded that far.
    pub width: u32,
    /// See `width`.
    pub height: u32,
    /// Frames decoded so far and how many of them were dropped, when the engine counts them.
    pub frames: Option<(u64, u64)>,
    /// How many screen pixels one CSS pixel of the page takes.
    pub pixel_ratio: f64,
    /// The screen's size as the page sees it, in CSS pixels.
    pub screen: (u32, u32),
    /// The width of the page's viewport, in CSS pixels.
    pub viewport_width: u32,
    /// The width the video is drawn at, in CSS pixels.
    pub video_width: u32,
    /// The common codecs and what the engine says of them at this size; empty while it is being asked.
    pub codecs: Vec<Codec>,
    /// The media times of about five seconds of frames shown, once that many were; `None` before.
    pub frame_times: Option<Vec<f64>>,
}

impl Info {
    /// Reads a frame's answer:
    /// `AREA,WIDTH,HEIGHT,FRAMES,DROPPED,RATIO,SCREEN_W,SCREEN_H,VIEWPORT_W,VIDEO_W,CODECS,TIMES`, where the counts
    /// are -1 when the engine doesn't keep them, CODECS is `NAME:SUPPORTED:EFFICIENT` items joined by `;` and TIMES
    /// is seconds joined by `;` (both may be empty).
    #[must_use]
    pub fn parse(answer: &str) -> Option<Self> {
        let fields: Vec<&str> = answer.split(',').collect();
        let [area, width, height, total, dropped, ratio, screen_w, screen_h, viewport, video_w, codecs, times] =
            <[&str; 12]>::try_from(fields).ok()?;
        let number = |n: &str| n.parse::<f64>().ok().filter(|n| n.is_finite());
        // Sizes and counts from a page: whole, not negative, and far below what the casts could lose.
        let whole = |n: &str| number(n).filter(|n| *n >= 0.0 && n.fract() == 0.0 && *n < 1e15);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let size = |n: &str| whole(n).filter(|n| *n <= 100_000.0).map(|n| n as u32);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let count = |n: &str| whole(n).map(|n| n as u64);
        let area = number(area).filter(|a| *a > 0.0)?;
        let pixel_ratio = number(ratio).filter(|r| *r > 0.0)?;
        let codecs = if codecs.is_empty() {
            Vec::new()
        } else {
            codecs.split(';').take(MAX_CODECS).filter_map(Codec::parse).collect()
        };
        let frame_times = if times.is_empty() {
            None
        } else {
            let times: Vec<f64> = times.split(';').map(number).collect::<Option<_>>()?;
            (times.len() <= MAX_FRAMES).then_some(times)
        };
        Some(Self {
            area,
            width: size(width)?,
            height: size(height)?,
            frames: count(total).zip(count(dropped)),
            pixel_ratio,
            screen: (size(screen_w)?, size(screen_h)?),
            viewport_width: size(viewport)?,
            video_width: size(video_w)?,
            codecs,
            frame_times,
        })
    }

    /// The page's main video among its frames' answers: the one that covers the most.
    #[must_use]
    pub fn of_page<'a>(answers: impl IntoIterator<Item = &'a str>) -> Option<Self> {
        answers.into_iter().filter_map(Self::parse).max_by(|a, b| a.area.total_cmp(&b.area))
    }

    /// The codecs the engine plays with a hardware decoder at this size.
    pub fn hardware(&self) -> impl Iterator<Item = &str> {
        self.codecs.iter().filter(|c| c.supported && c.efficient).map(|c| c.name.as_str())
    }

    /// The codecs the engine plays only in software at this size.
    pub fn software(&self) -> impl Iterator<Item = &str> {
        self.codecs.iter().filter(|c| c.supported && !c.efficient).map(|c| c.name.as_str())
    }
}

/// The frame rate of a video from the media times (in seconds) of the frames the page showed. Frames the screen
/// skipped don't matter: each gap is counted in whole frame periods. `None` when there are too few, the times don't
/// go forward, or the rate isn't one of the rates video uses.
#[must_use]
pub fn frame_rate(times: &[f64]) -> Option<f64> {
    let (first, last) = (times.first()?, times.last()?);
    let span = last - first;
    if times.len() < MIN_FRAMES || span < MIN_SPAN {
        return None;
    }
    let gaps: Vec<f64> = times.windows(2).map(|w| w[1] - w[0]).collect();
    if gaps.iter().any(|g| *g <= 0.0) {
        return None;
    }
    // The shortest steady gap is one frame period; the 10th percentile ignores a stray short one.
    let mut sorted = gaps.clone();
    sorted.sort_by(f64::total_cmp);
    let period = sorted[gaps.len() / 10];
    let periods = gaps.iter().map(|g| g / period);
    let uneven = periods.clone().filter(|p| (p - p.round()).abs() > 0.1).count();
    if uneven > gaps.len() / 20 {
        return None;
    }
    let fps = periods.map(f64::round).sum::<f64>() / span;
    STANDARD_RATES.into_iter().find(|rate| (fps / rate - 1.0).abs() < SNAP)
}

/// A rate as rates are usually written: 23.976, 29.97, 24.
#[must_use]
pub fn rate_label(rate: f64) -> String {
    format!("{rate:.3}").trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Media times of `seconds` of a video at `fps`, to the millisecond as engines give them.
    fn times(fps: f64, seconds: f64) -> Vec<f64> {
        let frames = (fps * seconds) as usize;
        (0..frames).map(|i| (10.0 + i as f64 / fps) * 1000.0).map(|ms| ms.round() / 1000.0).collect()
    }

    #[test]
    fn video_info_reads_a_frames_answer() {
        let info =
            Info::parse("230400,1920,1080,1500,3,1.5,1280,720,1280,1280,H.264:1:1;VP9:1:0;AV1:0:0,").expect("info");
        assert_eq!((info.width, info.height, info.frames, info.pixel_ratio), (1920, 1080, Some((1500, 3)), 1.5));
        assert_eq!((info.screen, info.viewport_width, info.video_width), ((1280, 720), 1280, 1280));
        assert_eq!(info.hardware().collect::<Vec<_>>(), ["H.264"]);
        assert_eq!(info.software().collect::<Vec<_>>(), ["VP9"]);
        assert_eq!(info.frame_times, None);

        let early = Info::parse("100,0,0,-1,-1,1,1920,1080,1920,640,,").expect("info");
        assert_eq!((early.frames, early.codecs.len()), (None, 0));
        let timed = Info::parse("100,640,360,1,0,1,1920,1080,1920,640,,1.5;1.54;1.58").expect("info");
        assert_eq!(timed.frame_times, Some(vec![1.5, 1.54, 1.58]));
        // A codec that doesn't read is left out, not the answer.
        let odd = Info::parse("100,640,360,1,0,1,1920,1080,1920,640,H.264:1:1;bad name:1:1;VP9:2:0,").expect("info");
        assert_eq!(odd.codecs.len(), 1);
    }

    #[test]
    fn video_info_refuses_answers_that_dont_read() {
        for bad in [
            "",
            "0,1,1,1,1,1,1,1,1,1,,",
            "1,1,1,1,1,1,1,1,1,1,",
            "1,-1,1,1,1,1,1,1,1,1,,",
            "1,1.5,1,1,1,1,1,1,1,1,,",
            "1,1,1,1,1,0,1,1,1,1,,",
            "1,NaN,1,1,1,1,1,1,1,1,,",
            "1,1,1,1,1,1,1,1,1,1,,1;x",
            "1,1,1,1,1,1,1,1,1,1,,,",
        ] {
            assert_eq!(Info::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_main_video_is_the_one_that_covers_the_most() {
        let main = Info::of_page([
            "100,320,180,1,0,1,1920,1080,1920,320,,",
            "",
            "nonsense",
            "5000,1280,720,9,1,2,1920,1080,1920,1280,,",
        ])
        .expect("a video");
        assert_eq!((main.width, main.height), (1280, 720));
        assert_eq!(Info::of_page(["", "x"]), None);
    }

    #[test]
    fn frame_rates_are_the_ones_video_uses() {
        assert_eq!(frame_rate(&times(24.0, 6.0)), Some(24.0));
        assert_eq!(frame_rate(&times(25.0, 6.0)), Some(25.0));
        assert_eq!(frame_rate(&times(24000.0 / 1001.0, 6.0)).map(rate_label).as_deref(), Some("23.976"));
        assert_eq!(frame_rate(&times(60000.0 / 1001.0, 6.0)).map(rate_label).as_deref(), Some("59.94"));
        // Frames the screen skipped still count as frames of the video.
        let skipped: Vec<f64> =
            times(50.0, 8.0).into_iter().enumerate().filter(|(i, _)| i % 7 != 3).map(|(_, t)| t).collect();
        assert_eq!(frame_rate(&skipped), Some(50.0));
    }

    #[test]
    fn no_frame_rate_without_enough_steady_frames() {
        assert_eq!(frame_rate(&[]), None);
        assert_eq!(frame_rate(&times(30.0, 3.0)), None);
        assert_eq!(frame_rate(&times(27.0, 6.0)), None);
        let mut back = times(30.0, 6.0);
        back[50] = 0.0;
        assert_eq!(frame_rate(&back), None);
        assert_eq!(frame_rate(&[0.0; 200]), None);
    }

    #[test]
    fn rates_are_written_as_usual() {
        assert_eq!(rate_label(24.0), "24");
        assert_eq!(rate_label(30000.0 / 1001.0), "29.97");
        assert_eq!(rate_label(25.5), "25.5");
    }
}
