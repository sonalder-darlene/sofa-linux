//! The menu of a link or picture held on a page (OK held still on it, or a right click): what it offers, its title,
//! and the other programs a link can be opened in.
//!
//! Only addresses another program or Sofa can use make it in: no `javascript:` links, and a picture held in the page
//! itself (`data:` and `blob:` addresses) can be saved and used as the start page's background, but not opened or
//! copied, since those addresses mean nothing anywhere else.

use std::collections::HashSet;
use std::path::PathBuf;

use crate::players::{Player, Request};

/// What the menu can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// The link in a tab of its own (web pages only).
    OpenNewTab,
    /// The link in another program on the computer.
    OpenElsewhere,
    /// The link's address to the clipboard.
    CopyLink,
    /// The link saved instead of opened.
    DownloadLink,
    /// The picture on its own, in this tab.
    OpenImage,
    /// The picture saved.
    DownloadImage,
    /// The picture's address to the clipboard.
    CopyImage,
    /// The picture as the start page's background.
    SetBackground,
}

impl Action {
    /// The name the window knows the action by.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::OpenNewTab => "open_new_tab",
            Self::OpenElsewhere => "open_elsewhere",
            Self::CopyLink => "copy_link",
            Self::DownloadLink => "download_link",
            Self::OpenImage => "open_image",
            Self::DownloadImage => "download_image",
            Self::CopyImage => "copy_image",
            Self::SetBackground => "set_background",
        }
    }
}

/// The menu for a press that found `link` (its address, "" for none) and `image` (the picture's address, "" for
/// none), in the order shown; empty when there is nothing to offer.
#[must_use]
pub fn actions(link: &str, image: &str) -> Vec<Action> {
    let mut out = Vec::with_capacity(8);
    let link = link.trim();
    let image = image.trim();
    if !link.is_empty() && !starts_with_ignore_case(link, "javascript:") {
        if in_page(link) {
            out.push(Action::DownloadLink);
        } else {
            if is_web(link) {
                out.push(Action::OpenNewTab);
            }
            out.extend([Action::OpenElsewhere, Action::CopyLink]);
            if is_web(link) && looks_like_file(link) {
                out.push(Action::DownloadLink);
            }
        }
    }
    if !image.is_empty() {
        if in_page(image) {
            out.extend([Action::DownloadImage, Action::SetBackground]);
        } else if is_web(image) {
            out.extend([Action::OpenImage, Action::DownloadImage, Action::CopyImage, Action::SetBackground]);
        }
    }
    out
}

/// The menu's title: the link's address, else the picture's, without `https://` and `www.`, shortened to `max`
/// characters; "" when neither has one worth showing.
#[must_use]
pub fn title(link: &str, image: &str, max: usize) -> String {
    let shown = [link.trim(), image.trim()].into_iter().find(|a| !a.is_empty() && !in_page(a));
    let Some(address) = shown else { return String::new() };
    let address = address.strip_prefix("https://").or_else(|| address.strip_prefix("http://")).unwrap_or(address);
    let address = address.strip_prefix("www.").unwrap_or(address);
    if address.chars().count() <= max {
        return address.to_owned();
    }
    let mut cut: String = address.chars().take(max.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

/// Whether `url` names a file (an ending that isn't a web page's), so "Download link" saves something useful rather
/// than a page. Links to files a site serves without a name still download when pressed.
#[must_use]
pub fn looks_like_file(url: &str) -> bool {
    const PAGES: [&str; 10] = ["htm", "html", "xhtml", "shtml", "php", "asp", "aspx", "jsp", "cgi", "pl"];
    let before_query = url.split(['#', '?']).next().unwrap_or_default();
    let after_scheme = before_query.split_once("://").map_or(before_query, |(_, rest)| rest);
    let Some((_, path)) = after_scheme.split_once('/') else { return false };
    let name = path.rsplit('/').next().unwrap_or_default();
    let Some((_, ending)) = name.rsplit_once('.') else { return false };
    let ending = ending.to_ascii_lowercase();
    !ending.is_empty()
        && ending.len() <= 5
        && ending.chars().all(|c| c.is_ascii_alphanumeric())
        && !PAGES.contains(&ending.as_str())
}

/// The bytes a `data:` address holds (base64 or percent-encoded), at most `max` of them; `None` for another kind of
/// address, a broken one, or one that holds more.
#[must_use]
pub fn data_url_bytes(url: &str, max: usize) -> Option<Vec<u8>> {
    if !starts_with_ignore_case(url, "data:") {
        return None;
    }
    let (head, body) = url.get(5..)?.split_once(',')?;
    let bytes = if head.to_ascii_lowercase().ends_with(";base64") { base64(body)? } else { percent_decoded(body)? };
    (bytes.len() <= max).then_some(bytes)
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some(u32::from(c - b'A')),
            b'a'..=b'z' => Some(u32::from(c - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(c - b'0') + 52),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    };
    let digits: Vec<u8> = text.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=' && *c != b'%').collect();
    if digits.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(digits.len() / 4 * 3 + 2);
    for chunk in digits.chunks(4) {
        let mut n: u32 = 0;
        for (i, c) in chunk.iter().enumerate() {
            n |= value(*c)? << (18 - 6 * i);
        }
        let [_, a, b, c] = n.to_be_bytes();
        out.extend_from_slice(&[a, b, c][..chunk.len() - 1]);
    }
    Some(out)
}

fn percent_decoded(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    Some(out)
}

fn starts_with_ignore_case(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len()).is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

/// Whether `link` may be handed to another program: a link the menu offers to open elsewhere, written as a whole
/// address with its scheme, so the program can't take it for one of its options.
#[must_use]
pub fn can_open_elsewhere(link: &str) -> bool {
    url::Url::parse(link).is_ok() && actions(link, "").contains(&Action::OpenElsewhere)
}

fn is_web(url: &str) -> bool {
    starts_with_ignore_case(url, "http://") || starts_with_ignore_case(url, "https://")
}

fn in_page(url: &str) -> bool {
    starts_with_ignore_case(url, "data:") || starts_with_ignore_case(url, "blob:")
}

/// A program on the computer that opens web addresses (another browser), found by its desktop entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opener {
    /// Its desktop entry's name, without `.desktop`.
    pub id: String,
    /// Its name for people.
    pub name: String,
    program: Player,
}

impl Opener {
    /// The program of the desktop entry `text` named `id`, when it says it opens `https:` addresses and can be
    /// started; `None` otherwise.
    #[must_use]
    pub fn from_entry(id: &str, text: &str) -> Option<Self> {
        let mut in_group = false;
        let mut opens_web = false;
        let mut no_display = false;
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                in_group = line == "[Desktop Entry]";
                continue;
            }
            let Some((key, value)) = line.split_once('=').filter(|_| in_group) else { continue };
            match key.trim() {
                "MimeType" => opens_web = value.split(';').any(|m| m.trim() == "x-scheme-handler/https"),
                "NoDisplay" => no_display = value.trim() == "true",
                _ => {}
            }
        }
        if !opens_web || no_display {
            return None;
        }
        let program = Player::from_entry(id, text)?;
        Some(Self { id: id.to_owned(), name: program.name.clone(), program })
    }

    /// The command line that opens `address` in this program, the address one argument of its own.
    #[must_use]
    pub fn command(&self, address: &str) -> Vec<String> {
        self.program.command(&Request { address: address.to_owned(), start: None })
    }
}

/// The programs in `dirs` (desktop entry folders, most important first) that open web addresses, by name, leaving out
/// `own_id` (Sofa itself). An entry in an earlier folder hides one of the same name in a later folder.
#[must_use]
pub fn openers(dirs: &[PathBuf], own_id: &str) -> Vec<Opener> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<Opener> = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        let mut names: Vec<String> = entries
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter_map(|name| name.strip_suffix(".desktop").map(str::to_owned))
            .collect();
        names.sort();
        for id in names {
            if !seen.insert(id.clone()) || id == own_id {
                continue;
            }
            let text = std::fs::read_to_string(dir.join(format!("{id}.desktop"))).unwrap_or_default();
            out.extend(Opener::from_entry(&id, &text));
        }
    }
    out.sort_by_key(|o| o.name.to_lowercase());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_address_goes_to_another_program() {
        assert!(can_open_elsewhere("https://example.com/page"));
        assert!(can_open_elsewhere("mailto:someone@example.com"));
        assert!(!can_open_elsewhere("--new-instance"));
        assert!(!can_open_elsewhere("-e"));
        assert!(!can_open_elsewhere("page.html"));
        assert!(!can_open_elsewhere(""));
        assert!(!can_open_elsewhere("javascript:alert(1)"));
        assert!(!can_open_elsewhere("data:text/plain,x"));
    }

    #[test]
    fn a_web_link_offers_a_tab_another_program_and_its_address() {
        assert_eq!(
            actions("https://example.com/page", ""),
            [Action::OpenNewTab, Action::OpenElsewhere, Action::CopyLink]
        );
        // A file: Download link too.
        assert_eq!(
            actions("https://example.com/file.zip", ""),
            [Action::OpenNewTab, Action::OpenElsewhere, Action::CopyLink, Action::DownloadLink]
        );
        // Another kind of address: no tab, no download.
        assert_eq!(actions("ftp://example.com/a.zip", ""), [Action::OpenElsewhere, Action::CopyLink]);
    }

    #[test]
    fn script_links_and_nothing_found_offer_nothing() {
        assert!(actions("javascript:void(0)", "").is_empty());
        assert!(actions("JavaScript:go()", "").is_empty());
        assert!(actions("", "").is_empty());
        assert!(actions("  ", " ").is_empty());
    }

    #[test]
    fn a_picture_held_in_the_page_can_only_be_saved_or_used_as_background() {
        assert_eq!(actions("", "data:image/png;base64,AAAA"), [Action::DownloadImage, Action::SetBackground]);
        assert_eq!(actions("blob:https://example.com/x", ""), [Action::DownloadLink]);
        assert_eq!(
            actions("", "https://example.com/p.jpg"),
            [Action::OpenImage, Action::DownloadImage, Action::CopyImage, Action::SetBackground]
        );
        // A picture on a link: the link's actions, then the picture's.
        assert_eq!(
            actions("https://example.com/", "https://example.com/p.jpg"),
            [
                Action::OpenNewTab,
                Action::OpenElsewhere,
                Action::CopyLink,
                Action::OpenImage,
                Action::DownloadImage,
                Action::CopyImage,
                Action::SetBackground
            ]
        );
        // A picture address that isn't a web one nor in the page: nothing for it.
        assert!(actions("", "file:///etc/p.png").is_empty());
    }

    #[test]
    fn the_title_is_the_short_address() {
        assert_eq!(title("https://www.example.com/a", "", 80), "example.com/a");
        assert_eq!(title("", "http://example.com/p.jpg", 80), "example.com/p.jpg");
        assert_eq!(title("data:x", "https://example.com/p.jpg", 80), "example.com/p.jpg");
        assert_eq!(title("", "data:image/png;base64,AAAA", 80), "");
        assert_eq!(title("https://example.com/abcdefgh", "", 10), "example.c…");
    }

    #[test]
    fn files_are_told_from_pages_by_their_ending() {
        for file in ["https://e.com/a.zip", "https://e.com/d/movie.MKV?x=1", "https://e.com/a.tar.gz#top"] {
            assert!(looks_like_file(file), "{file}");
        }
        for page in [
            "https://e.com/",
            "https://e.com",
            "https://e.com/index.html",
            "https://e.com/a.php?f=x.zip",
            "https://e.com/dir.d/page",
            "https://e.com/a.toolong",
            "https://e.com/a.",
        ] {
            assert!(!looks_like_file(page), "{page}");
        }
    }

    #[test]
    fn a_data_address_gives_its_bytes() {
        assert_eq!(data_url_bytes("data:image/png;base64,SGVsbG8=", 100), Some(b"Hello".to_vec()));
        assert_eq!(data_url_bytes("DATA:x;BASE64,SGVsbG8h", 100), Some(b"Hello!".to_vec()));
        assert_eq!(data_url_bytes("data:image/png;base64,SGVs\nbG8", 100), Some(b"Hello".to_vec()));
        assert_eq!(data_url_bytes("data:text/plain,a%20b", 100), Some(b"a b".to_vec()));
        assert_eq!(data_url_bytes("data:image/png;base64,SGVsbG8=", 4), None);
        assert_eq!(data_url_bytes("data:image/png;base64,S", 100), None);
        assert_eq!(data_url_bytes("data:image/png;base64,SG*s", 100), None);
        assert_eq!(data_url_bytes("data:text/plain,%4", 100), None);
        assert_eq!(data_url_bytes("data:no-comma", 100), None);
        assert_eq!(data_url_bytes("https://example.com/p.png", 100), None);
    }

    const BROWSER: &str = "[Desktop Entry]\nType=Application\nName=Other Browser\nExec=other %U\n\
                           MimeType=text/html;x-scheme-handler/http;x-scheme-handler/https;\n";

    #[test]
    fn a_program_that_opens_web_addresses_is_an_opener() {
        let opener = Opener::from_entry("other", BROWSER).expect("an opener");
        assert_eq!(opener.name, "Other Browser");
        assert_eq!(opener.command("https://example.com/a b"), ["other", "https://example.com/a b"]);
        let no_web = BROWSER.replace("x-scheme-handler/https;", "");
        assert!(Opener::from_entry("other", &no_web).is_none());
        let hidden = format!("{BROWSER}NoDisplay=true\n");
        assert!(Opener::from_entry("other", &hidden).is_none());
        let other_group = BROWSER.replace("[Desktop Entry]", "[Desktop Action x]");
        assert!(Opener::from_entry("other", &other_group).is_none());
    }

    #[test]
    fn openers_leave_sofa_out_and_the_first_folder_wins() -> std::io::Result<()> {
        let root = std::env::temp_dir().join(format!("sofa-link-menu-{}", std::process::id()));
        let (a, b) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&a)?;
        std::fs::create_dir_all(&b)?;
        std::fs::write(a.join("other.desktop"), BROWSER)?;
        std::fs::write(b.join("other.desktop"), BROWSER.replace("Other Browser", "Older copy"))?;
        std::fs::write(b.join("sofa.desktop"), BROWSER.replace("Other Browser", "Sofa"))?;
        std::fs::write(b.join("again.desktop"), BROWSER.replace("Other Browser", "Another"))?;
        std::fs::write(b.join("player.desktop"), "[Desktop Entry]\nType=Application\nName=P\nExec=p %U\n")?;
        let found = openers(&[a.clone(), b.clone(), root.join("missing")], "sofa");
        let names: Vec<_> = found.iter().map(|o| o.name.as_str()).collect();
        assert_eq!(names, ["Another", "Other Browser"]);
        assert_eq!(found[1].id, "other");
        for (dir, files) in [(&a, &["other"][..]), (&b, &["other", "sofa", "again", "player"][..])] {
            for file in files {
                std::fs::remove_file(dir.join(format!("{file}.desktop")))?;
            }
            std::fs::remove_dir(dir)?;
        }
        std::fs::remove_dir(&root)?;
        Ok(())
    }
}
