//! The pointer per site and its speed.
//!
//! Pointer in the menu turns the pointer off for the site in sight: the remote's arrows and OK then go straight to
//! the page (a site made for the arrow keys), on every page of that site, until Pointer turns it back on there. The
//! sites are kept in a small text file, one per line. A site is a host without its `www.`, as for ad blocking.
//!
//! Pointer speed (Settings) is one of three steps, kept as `cursor_speed`: 1 slow, 2 normal, 3 fast.

use std::collections::BTreeSet;
use std::io;
use std::path::PathBuf;

use crate::settings::write_replacing;
use crate::shared_file;
use crate::sites;

/// The settings key of the pointer's speed.
pub const SPEED_KEY: &str = "cursor_speed";

/// The pointer's speed step stored as `value`, as a factor of the normal speed: 0.6 slow, 1 normal, 1.5 fast; an
/// unknown value is normal.
#[must_use]
pub fn speed_factor(value: &str) -> f64 {
    match value.trim() {
        "1" => 0.6,
        "3" => 1.5,
        _ => 1.0,
    }
}

/// Whether `value` is a speed step Settings keep.
#[must_use]
pub fn is_speed(value: &str) -> bool {
    matches!(value, "1" | "2" | "3")
}

/// The sites where the arrows go to the page instead of the pointer.
#[derive(Debug, Default, Clone)]
pub struct KeysToPage {
    path: Option<PathBuf>,
    sites: BTreeSet<String>,
    // The same, as the file held them when last read or written (another Sofa process writes it too).
    on_disk: BTreeSet<String>,
}

impl KeysToPage {
    /// The list kept at `path` (`None`: memory only). A missing or unreadable file gives an empty list; lines that
    /// aren't a host name are dropped.
    #[must_use]
    pub fn load(path: Option<PathBuf>) -> Self {
        let text = path.as_deref().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        let sites = parse(&text);
        Self { path, on_disk: sites.clone(), sites }
    }

    /// Takes in what another process wrote since the file was last read or written here ([`crate::shared_file`]).
    fn take_in_others(&mut self) {
        let Some(text) = self.path.as_deref().and_then(shared_file::read_now) else { return };
        let theirs = parse(&text);
        self.sites = shared_file::merge_set(&self.on_disk, &self.sites, theirs.clone());
        self.on_disk = theirs;
    }

    /// Whether the pointer is off on the page at `url` (any page of its site). Never for a page without a host.
    #[must_use]
    pub fn keys_to_page(&self, url: &str) -> bool {
        sites::host_of(url).is_some_and(|host| self.sites.contains(&host))
    }

    /// Turns the pointer off (`keys` true) or back on for the site of the page at `url`. Returns false for an
    /// address without a host: nothing changes then.
    ///
    /// # Errors
    ///
    /// The file can't be written. The choice still holds until Sofa ends.
    pub fn set(&mut self, url: &str, keys: bool) -> io::Result<bool> {
        let Some(host) = sites::host_of(url) else { return Ok(false) };
        self.take_in_others();
        let changed = if keys { self.sites.insert(host) } else { self.sites.remove(&host) };
        if changed {
            self.save()?;
        }
        Ok(true)
    }

    /// Makes the sites of `urls` the only ones where the pointer is off, writing the file once (a restored backup can
    /// name thousands).
    ///
    /// # Errors
    ///
    /// The file can't be written. The choice still holds until Sofa ends.
    pub fn set_all<'a>(&mut self, urls: impl IntoIterator<Item = &'a str>) -> io::Result<()> {
        let sites: BTreeSet<String> = urls.into_iter().filter_map(sites::host_of).collect();
        self.take_in_others();
        if sites != self.sites {
            self.sites = sites;
            self.save()?;
        }
        Ok(())
    }

    /// The sites, A to Z.
    pub fn sites(&self) -> impl Iterator<Item = &str> {
        self.sites.iter().map(String::as_str)
    }

    fn save(&mut self) -> io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        let mut text =
            String::from("# Sites where the remote's arrows go to the page, one per line. Written by Sofa.\n");
        for host in &self.sites {
            text.push_str(host);
            text.push('\n');
        }
        write_replacing(path, text.as_bytes())?;
        self.on_disk.clone_from(&self.sites);
        Ok(())
    }
}

/// The sites a file names.
fn parse(text: &str) -> BTreeSet<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.contains(['/', ' ', '@', '?', '#', ':']))
        .filter_map(|host| sites::host_of(&format!("https://{host}/")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_speeds_and_anything_else_normal() {
        assert!((speed_factor("1") - 0.6).abs() < 1e-9);
        assert!((speed_factor("2") - 1.0).abs() < 1e-9);
        assert!((speed_factor("3") - 1.5).abs() < 1e-9);
        for other in ["", "0", "4", "fast"] {
            assert!((speed_factor(other) - 1.0).abs() < 1e-9, "{other}");
            assert!(!is_speed(other), "{other}");
        }
        assert!(is_speed("1") && is_speed("2") && is_speed("3"));
    }

    #[test]
    fn settings_keep_only_the_three_speeds_and_start_normal() -> io::Result<()> {
        use crate::settings::{KeyFile, SETTINGS};
        let mut settings = KeyFile::load(None, SETTINGS);
        assert_eq!(settings.get(SPEED_KEY), "2");
        assert!(settings.set(SPEED_KEY, "3")?);
        assert!(!settings.set(SPEED_KEY, "9")?);
        assert_eq!(settings.get(SPEED_KEY), "3");
        Ok(())
    }

    #[test]
    fn a_site_covers_its_pages_and_www_but_not_other_hosts() -> io::Result<()> {
        let mut list = KeysToPage::default();
        assert!(!list.keys_to_page("https://www.example.com/a"));
        assert!(list.set("https://www.example.com/a", true)?);
        assert!(list.keys_to_page("https://example.com/b?c"));
        assert!(list.keys_to_page("http://www.example.com/"));
        assert!(!list.keys_to_page("https://news.example.com/"));
        assert!(!list.keys_to_page("https://other.example/"));
        assert!(list.set("https://example.com/", false)?);
        assert!(!list.keys_to_page("https://www.example.com/a"));
        Ok(())
    }

    #[test]
    fn a_page_without_a_host_changes_nothing() -> io::Result<()> {
        let mut list = KeysToPage::default();
        assert!(!list.set("about:blank", true)?);
        assert!(!list.set("", true)?);
        assert_eq!(list.sites().count(), 0);
        Ok(())
    }

    #[test]
    fn a_whole_list_takes_the_place_of_the_old_one_in_one_write() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("sofa-pointer-sites-all-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("keys-to-page.txt");
        let mut list = KeysToPage::load(Some(file.clone()));
        list.set("https://old.example/", true)?;
        let pages: Vec<String> = (0..5_000).map(|i| format!("https://www.site{i}.example/")).collect();
        list.set_all(pages.iter().map(String::as_str).chain(["about:blank"]))?;
        let back = KeysToPage::load(Some(file.clone()));
        assert_eq!(back.sites().count(), 5_000);
        assert!(back.keys_to_page("https://site7.example/") && !back.keys_to_page("https://old.example/"));
        list.set_all([])?;
        assert_eq!(KeysToPage::load(Some(file.clone())).sites().count(), 0);
        std::fs::remove_file(&file)?;
        std::fs::remove_dir(&dir)?;
        Ok(())
    }

    #[test]
    fn the_list_is_kept_in_its_file_and_read_back() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("sofa-pointer-sites-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("keys-to-page.txt");
        let mut list = KeysToPage::load(Some(file.clone()));
        list.set("https://b.example/", true)?;
        list.set("https://www.a.example/x", true)?;
        let text = std::fs::read_to_string(&file)?;
        assert!(text.ends_with("a.example\nb.example\n"), "{text}");
        std::fs::write(&file, format!("{text}not a host/\nhttps://c.example/\n  \n"))?;
        let back = KeysToPage::load(Some(file.clone()));
        assert_eq!(back.sites().collect::<Vec<_>>(), ["a.example", "b.example"]);
        assert!(back.keys_to_page("https://a.example/page"));
        std::fs::remove_file(&file)?;
        std::fs::remove_dir(&dir)?;
        Ok(())
    }

    #[test]
    fn two_processes_keep_each_others_sites() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("sofa-pointer-sites-two-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("keys-to-page.txt");
        let mut browser = KeysToPage::load(Some(file.clone()));
        browser.set("https://both.example/", true)?;
        let mut app = KeysToPage::load(Some(file.clone()));
        app.set("https://app.example/", true)?;
        app.set("https://both.example/", false)?;
        browser.set("https://browser.example/", true)?;
        let back = KeysToPage::load(Some(file.clone()));
        assert_eq!(back.sites().collect::<Vec<_>>(), ["app.example", "browser.example"]);
        std::fs::remove_file(&file)?;
        std::fs::remove_dir(&dir)?;
        Ok(())
    }
}
