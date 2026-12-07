//! "Continue from 12:30": where the user stopped long videos, on this computer only, so the place can be offered
//! when the same page's video plays in full screen again.
//!
//! Pages are named by a hash of their address, so the file holds no readable addresses. Only long videos count (ten
//! minutes or more), only past their first minute (starting a film again doesn't wipe the place it can be continued
//! from), and a place in the last minute forgets the page (the film is over). Private browsing writes nothing. A
//! place is offered for 30 days; the 100 most recent pages are kept.

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

use crate::settings::write_replacing;
use crate::sha256;
use crate::shared_file;

/// Shorter videos (clips) start over.
const MIN_DURATION: f64 = 600.0;
/// The first and last minute change nothing, and forget the page.
const START_SKIP: f64 = 60.0;
const END_SKIP: f64 = 60.0;
const MAX_ENTRIES: usize = 100;
const MAX_AGE_MS: u64 = 30 * 24 * 3600 * 1000;
/// Query parameters that don't name the video: tracking, and the place to start from.
const IGNORED_PARAMS: [&str; 11] =
    ["fbclid", "gclid", "dclid", "msclkid", "mc_cid", "mc_eid", "si", "ref", "t", "start", "time_continue"];
/// An offer only for a place at least this far past where the video already is.
const OFFER_AHEAD: f64 = 30.0;

/// A remembered place: where (seconds) and when it was saved (milliseconds since 1970).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Place {
    position: f64,
    saved_at: u64,
}

/// Where long videos were left, kept in a small text file (`KEY POSITION SAVED_AT` a line).
#[derive(Debug, Default, Clone)]
pub struct ResumePoints {
    path: Option<PathBuf>,
    places: BTreeMap<String, Place>,
    // The same, as the file held them when last read or written: a web app's window, a process of its own, keeps
    // its places in this file too, and clearing browsing data in the browser empties it.
    on_disk: BTreeMap<String, Place>,
}

impl ResumePoints {
    /// The places kept at `path` (`None`: memory only). A missing or unreadable file gives none; lines that don't
    /// read are dropped.
    #[must_use]
    pub fn load(path: Option<PathBuf>) -> Self {
        let text = path.as_deref().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        let places = parse(&text);
        Self { path, on_disk: places.clone(), places }
    }

    /// Takes in what another process wrote since the file was last read or written here ([`crate::shared_file`]):
    /// places it forgot (all of them, when it cleared browsing data) are not written back from here.
    fn take_in_others(&mut self) {
        let Some(text) = self.path.as_deref().and_then(shared_file::read_now) else { return };
        let theirs = parse(&text);
        self.places = shared_file::merge_map(&self.on_disk, &self.places, theirs.clone());
        self.on_disk = theirs;
    }

    /// Remembers `position` (seconds) of a video of `duration` on the page at `page_url`, or forgets the page when
    /// there is nothing worth offering. `now` is milliseconds since 1970.
    ///
    /// # Errors
    ///
    /// The file can't be written.
    pub fn save(&mut self, page_url: &str, position: f64, duration: f64, private: bool, now: u64) -> io::Result<()> {
        if private || !position.is_finite() || position < START_SKIP {
            return Ok(());
        }
        let key = key_for(page_url);
        self.take_in_others();
        if !duration.is_finite() || duration < MIN_DURATION || position > duration - END_SKIP {
            if self.places.remove(&key).is_none() {
                return Ok(());
            }
        } else {
            self.places.insert(key, Place { position, saved_at: now });
            while self.places.len() > MAX_ENTRIES {
                let Some(oldest) = self.places.iter().min_by_key(|(_, p)| p.saved_at).map(|(k, _)| k.clone()) else {
                    break;
                };
                self.places.remove(&oldest);
            }
        }
        self.write()
    }

    /// The place to offer on the page at `page_url` while its video is at `position`: none when there is no
    /// remembered place, it is older than 30 days, or it isn't well ahead of where the video is.
    #[must_use]
    pub fn offer(&self, page_url: &str, position: f64, now: u64) -> Option<f64> {
        let place = self.places.get(&key_for(page_url))?;
        (now.saturating_sub(place.saved_at) <= MAX_AGE_MS && place.position > position + OFFER_AHEAD)
            .then_some(place.position)
    }

    /// Forgets every place.
    ///
    /// # Errors
    ///
    /// The file can't be written.
    pub fn clear(&mut self) -> io::Result<()> {
        self.places.clear();
        self.write()
    }

    fn write(&mut self) -> io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        let text: String =
            self.places.iter().map(|(key, p)| format!("{key} {} {}\n", p.position, p.saved_at)).collect();
        write_replacing(path, text.as_bytes())?;
        self.on_disk.clone_from(&self.places);
        Ok(())
    }
}

/// The places a file holds; lines that don't read are dropped.
fn parse(text: &str) -> BTreeMap<String, Place> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split(' ');
            let (key, position, saved_at) = (parts.next()?, parts.next()?, parts.next()?);
            let key_ok = key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit());
            let position = position.parse::<f64>().ok().filter(|p| p.is_finite() && *p >= 0.0)?;
            (key_ok && parts.next().is_none())
                .then(|| Some((key.to_owned(), Place { position, saved_at: saved_at.parse().ok()? })))?
        })
        .collect()
}

/// The name a page is kept under: a hash of its address without the fragment and without query parameters that
/// don't name the video (the query often does: `watch?v=…`).
fn key_for(url: &str) -> String {
    let no_fragment = url.split('#').next().unwrap_or_default();
    let (page, query) = no_fragment.split_once('?').unwrap_or((no_fragment, ""));
    let params: Vec<&str> = query
        .split('&')
        .filter(|p| {
            let name = p.split('=').next().unwrap_or_default().to_lowercase();
            !p.is_empty() && !name.starts_with("utm_") && !IGNORED_PARAMS.contains(&name.as_str())
        })
        .collect();
    let named = if params.is_empty() { page.to_owned() } else { format!("{page}?{}", params.join("&")) };
    sha256::digest(named.as_bytes())[..16].iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://video.example/watch?v=abc";
    const DAY: u64 = 24 * 3600 * 1000;

    #[test]
    fn a_long_video_left_part_way_is_offered_again() {
        let mut points = ResumePoints::default();
        points.save(PAGE, 750.0, 3600.0, false, 1000).expect("saved");
        assert_eq!(points.offer(PAGE, 0.0, 2000), Some(750.0));
        // Tracking, start times and the fragment don't make another page; another video does.
        assert_eq!(points.offer("https://video.example/watch?utm_source=x&v=abc&t=10#top", 0.0, 2000), Some(750.0));
        assert_eq!(points.offer("https://video.example/watch?v=other", 0.0, 2000), None);
        // Not when the video is already about there, nor after 30 days.
        assert_eq!(points.offer(PAGE, 730.0, 2000), None);
        assert_eq!(points.offer(PAGE, 0.0, 1000 + 31 * DAY), None);
    }

    #[test]
    fn clips_first_minutes_and_private_browsing_are_not_kept() {
        let mut points = ResumePoints::default();
        points.save(PAGE, 300.0, 599.0, false, 0).expect("saved");
        points.save("https://a.example/", 300.0, 3600.0, true, 0).expect("saved");
        assert_eq!((points.offer(PAGE, 0.0, 0), points.offer("https://a.example/", 0.0, 0)), (None, None));
        points.save(PAGE, 900.0, 3600.0, false, 0).expect("saved");
        // Starting again changes nothing; the last minute means the film is over.
        points.save(PAGE, 10.0, 3600.0, false, 0).expect("saved");
        assert_eq!(points.offer(PAGE, 0.0, 0), Some(900.0));
        points.save(PAGE, 3550.0, 3600.0, false, 0).expect("saved");
        assert_eq!(points.offer(PAGE, 0.0, 0), None);
    }

    #[test]
    fn only_the_most_recent_pages_are_kept() {
        let mut points = ResumePoints::default();
        for i in 0..=100 {
            points.save(&format!("https://v.example/{i}"), 120.0, 3600.0, false, i).expect("saved");
        }
        assert_eq!(points.places.len(), 100);
        assert_eq!(points.offer("https://v.example/0", 0.0, 100), None);
        assert_eq!(points.offer("https://v.example/100", 0.0, 100), Some(120.0));
    }

    #[test]
    fn places_survive_in_a_file_without_addresses() {
        let dir = std::env::temp_dir().join(format!("sofa-resume-test-{}", std::process::id()));
        let path = dir.join("resume");
        let mut points = ResumePoints::load(Some(path.clone()));
        points.save(PAGE, 754.5, 3600.0, false, 7).expect("saved");
        let text = std::fs::read_to_string(&path).expect("file");
        assert!(!text.contains("example"), "{text}");
        assert_eq!(ResumePoints::load(Some(path.clone())).offer(PAGE, 0.0, 8), Some(754.5));
        points.clear().expect("cleared");
        assert_eq!(ResumePoints::load(Some(path.clone())).offer(PAGE, 0.0, 8), None);
        std::fs::remove_file(&path).expect("removed");
        std::fs::remove_dir(&dir).expect("removed");
    }

    #[test]
    fn places_cleared_by_another_process_are_not_written_back() {
        let dir = std::env::temp_dir().join(format!("sofa-resume-test-two-{}", std::process::id()));
        let path = dir.join("resume");
        let other = "https://video.example/watch?v=other";
        let mut browser = ResumePoints::load(Some(path.clone()));
        browser.save(PAGE, 754.5, 3600.0, false, 7).expect("saved");
        // A web app's window reads the file, then the browser clears browsing data.
        let mut app = ResumePoints::load(Some(path.clone()));
        browser.clear().expect("cleared");
        // The app's next place is kept; the one cleared doesn't come back, in the file or in the app.
        app.save(other, 900.0, 3600.0, false, 9).expect("saved");
        let read = ResumePoints::load(Some(path.clone()));
        assert_eq!(read.offer(PAGE, 0.0, 10), None);
        assert_eq!(read.offer(other, 0.0, 10), Some(900.0));
        assert_eq!(app.offer(PAGE, 0.0, 10), None);
        // And the browser's own next place keeps the app's.
        browser.save(PAGE, 700.0, 3600.0, false, 11).expect("saved");
        assert_eq!(ResumePoints::load(Some(path.clone())).offer(other, 0.0, 12), Some(900.0));
        std::fs::remove_file(&path).expect("removed");
        std::fs::remove_dir(&dir).expect("removed");
    }

    #[test]
    fn lines_that_dont_read_are_dropped() {
        let dir = std::env::temp_dir().join(format!("sofa-resume-test-bad-{}", std::process::id()));
        let path = dir.join("resume");
        write_replacing(
            &path,
            format!("{} 900 5\nnot a line\nzz 1 2\n{} NaN 5\n", key_for(PAGE), key_for("x")).as_bytes(),
        )
        .expect("written");
        let points = ResumePoints::load(Some(path.clone()));
        assert_eq!(points.places.len(), 1);
        assert_eq!(points.offer(PAGE, 0.0, 6), Some(900.0));
        std::fs::remove_file(&path).expect("removed");
        std::fs::remove_dir(&dir).expect("removed");
    }
}
