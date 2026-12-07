//! `SiteFilters`, the QML singleton for Site filters: the Settings page (categories, the user's own lists, allowed
//! sites) and the block screen (why a site is blocked, "Allow this site"). The lists are kept, downloaded and
//! compiled with the ad lists ([`crate::filters`]); downloads end with `FilterLists.finished`.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        /// Site filters.
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        type SiteFilters = super::SiteFiltersRust;

        /// `{lists: [{id, name, category, enabled, rules, updated, error, downloaded, busy, size}], allowed: [site],
        /// on: [{category, name}]}`: `name` the list's own name, `category` the category's id ("" for a list the
        /// user added; `siteList` in texts.js names it), `updated` in milliseconds since 1970 (0: never), `error` a
        /// code (`problem` in texts.js, "" for none), `size` the gambling list's size (0 popular, 1 more, 2 all; -1 for
        /// other lists), `on` the lists that are on.
        #[qinvokable]
        fn state(&self) -> QString;
        /// Switches the list `id` on or off; switched on without a copy, it is downloaded (and stays off if that
        /// fails). Returns whether a download began.
        #[qinvokable]
        #[cxx_name = "setOn"]
        fn set_on(self: Pin<&mut Self>, id: &QString, on: bool) -> bool;
        /// The gambling list's size: -1 off, 0 popular sites, 1 more sites, 2 all known sites. A new size is
        /// downloaded first; until it is in, the old one blocks. Returns whether a download began.
        #[qinvokable]
        #[cxx_name = "setGambling"]
        fn set_gambling(self: Pin<&mut Self>, size: i32) -> bool;
        /// Adds the list at the address typed to Site filters and downloads it. "" when the download began, else
        /// why not, as a code (`problem` in texts.js).
        #[qinvokable]
        fn add(self: Pin<&mut Self>, typed: &QString) -> QString;
        /// Why the site at `url` is blocked, `{site, host, list, category}`, or "" when it isn't.
        #[qinvokable]
        fn listed(&self, url: &QString) -> QString;
        /// Lets the site of `url` through, until private browsing ends when `in_private`. Returns the site ("" for
        /// an address without one).
        #[qinvokable]
        fn allow(self: Pin<&mut Self>, url: &QString, in_private: bool) -> QString;
        /// Blocks `site`, from the allowed sites, again.
        #[qinvokable]
        #[cxx_name = "blockAgain"]
        fn block_again(self: Pin<&mut Self>, site: &QString);
        /// Whether the video the frames' `answers` name (as `Players` reads them), on the page at `page`, may go to
        /// another player: "" yes, `{site, host, list, category}` no, or "wait" while Sofa looks where its address
        /// leads (redirects, a playlist's variants and segments); `videoChecked` then answers.
        #[qinvokable]
        #[cxx_name = "checkVideo"]
        fn check_video(self: Pin<&mut Self>, answers: &QString, page: &QString) -> QString;

        /// The allowed sites changed.
        #[qsignal]
        fn changed(self: Pin<&mut Self>);
        /// The answer to `checkVideo` for `answers`: "" or `{site, host, list, category}`.
        #[qsignal]
        #[cxx_name = "videoChecked"]
        fn video_checked(self: Pin<&mut Self>, answers: QString, blocked: QString);
    }

    impl cxx_qt::Threading for SiteFilters {}
}

use std::pin::Pin;

use cxx_qt::Threading;
use cxx_qt_lib::QString;
use serde_json::{Value, json};
use sofa_core::fetch::{self, FetchError, FetchRequest};
use sofa_core::filter_lists::{FilterList, ListError, MAX_LIST_BYTES};
use sofa_core::players::{self, Source};
use sofa_core::site_filters::{self, Blocked, GAMBLING, GAMBLING_URLS};

use crate::filters::{self, Purpose, filters};
use crate::reply::text;

/// State behind [`qobject::SiteFilters`]: none of its own, the lists are [`crate::filters`]' and the allowed sites
/// [`crate::site_filter`]'s.
#[derive(Debug, Default)]
pub struct SiteFiltersRust;

fn list_json(list: &FilterList, downloaded: bool, busy: bool) -> Value {
    json!({
        "id": list.id,
        "name": list.name,
        "category": category_of(&list.id),
        "enabled": list.enabled,
        "rules": list.rules,
        "updated": list.updated,
        "error": list.error.as_deref().map(|code| ListError::from_code(code).code()).unwrap_or_default(),
        "downloaded": downloaded,
        "busy": busy,
        "size": gambling_size(list),
    })
}

/// The gambling list's size (0, 1, 2), or -1 for another list.
fn gambling_size(list: &FilterList) -> i64 {
    let size = (list.id == GAMBLING).then(|| list.url.as_deref().and_then(site_filters::gambling_size)).flatten();
    size.and_then(|size| i64::try_from(size).ok()).unwrap_or(-1)
}

/// `id` when it is one of the Site filters categories, which the screens name in the user's language (`siteList` in
/// texts.js); "" for a list the user added.
fn category_of(id: &str) -> &str {
    if site_filters::is_category(id) { id } else { "" }
}

fn blocked_json(blocked: &Blocked) -> QString {
    let category = category_of(&blocked.list_id);
    text(&json!({ "site": blocked.site, "host": blocked.host, "list": blocked.list, "category": category }))
}

/// How much of a video's address is read to see where it leads: a playlist is smaller, a video file is cut off.
const PEEK_BYTES: u64 = 512 << 10;
/// The most addresses of a playlist looked at, and the most variant playlists read.
const MAX_ADDRESSES: usize = 2000;
const MAX_VARIANTS: usize = 8;

/// Reads the start of `address` the way Sofa fetches its own files, so every redirect hop is held to Site filters
/// before it is contacted. `Err` names the blocked site; `Ok(None)` when nothing could be read (the address is let
/// through: another player would meet the same failure).
fn peek(address: &str) -> Result<Option<(String, String)>, Blocked> {
    let Ok(request) = FetchRequest::new(address, PEEK_BYTES, crate::fetch::plain_http_allowed()) else {
        return Ok(None);
    };
    match crate::fetch::fetch_and_wait(request) {
        Ok(file) => {
            let body = file.bytes().map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
            Ok(Some((body, file.address.clone())))
        }
        Err(FetchError::Blocked(host)) => {
            let at = if host.is_empty() { address.to_owned() } else { format!("https://{host}/") };
            let unknown = Blocked { site: host.clone(), host, list: String::new(), list_id: String::new() };
            Err(crate::site_filter().listed(&at).unwrap_or(unknown))
        }
        Err(_) => Ok(None),
    }
}

/// Where the video at `address` leads, on a worker thread: its redirects, and for a playlist its variants,
/// renditions, keys and segments, each held to Site filters. The first blocked site, if any.
fn walk(address: &str) -> Option<Blocked> {
    let sites = crate::site_filter();
    let (body, at) = match peek(address) {
        Err(blocked) => return Some(blocked),
        Ok(None) => return None,
        Ok(Some(read)) => read,
    };
    let found = site_filters::playlist_addresses(&body, &at, MAX_ADDRESSES);
    if let Some((_, blocked)) = sites.first_listed(found.iter().map(String::as_str)) {
        return Some(blocked);
    }
    for variant in
        found.iter().filter(|a| a.split(['?', '#']).next().is_some_and(|p| p.ends_with(".m3u8"))).take(MAX_VARIANTS)
    {
        match peek(variant) {
            Err(blocked) => return Some(blocked),
            Ok(None) => {}
            Ok(Some((body, at))) => {
                let inner = site_filters::playlist_addresses(&body, &at, MAX_ADDRESSES);
                if let Some((_, blocked)) = sites.first_listed(inner.iter().map(String::as_str)) {
                    return Some(blocked);
                }
            }
        }
    }
    None
}

impl qobject::SiteFilters {
    fn state(&self) -> QString {
        let filters = filters();
        let store = filters.store();
        let sites: Vec<&FilterList> = store.lists().iter().filter(|list| list.site).collect();
        let lists: Vec<Value> = sites
            .iter()
            .map(|list| list_json(list, store.is_downloaded(&list.id), filters.is_busy(&list.id)))
            .collect();
        let on: Vec<Value> = sites
            .iter()
            .filter(|list| list.enabled)
            .map(|list| json!({ "category": category_of(&list.id), "name": list.name }))
            .collect();
        text(&json!({ "lists": lists, "allowed": crate::site_filter().allowed_sites(), "on": on }))
    }

    fn set_on(self: Pin<&mut Self>, id: &QString, on: bool) -> bool {
        let id = String::from(id);
        let filters = filters();
        if on {
            return filters.switch_site_on(&id, None);
        }
        if let Err(error) = filters.store().set_enabled(&id, false) {
            eprintln!("sofa-tv-browser: {error}");
        }
        filters.compile_soon();
        false
    }

    fn set_gambling(self: Pin<&mut Self>, size: i32) -> bool {
        let url = usize::try_from(size).ok().and_then(|size| GAMBLING_URLS.get(size));
        match url {
            Some(url) => filters().switch_site_on(GAMBLING, Some(url)),
            None => self.set_on(&QString::from(GAMBLING), false),
        }
    }

    fn add(self: Pin<&mut Self>, typed: &QString) -> QString {
        let Some(address) = fetch::typed_address(&String::from(typed)) else {
            return QString::from("type-site-list");
        };
        if let Err(error) = FetchRequest::new(&address, MAX_LIST_BYTES, crate::fetch::plain_http_allowed()) {
            return QString::from(error.code().as_str());
        }
        let filters = filters();
        let added = filters.store().add_site(&address, filters::now_ms());
        match added {
            Ok(id) => {
                filters.download(vec![id], Purpose::SiteAdd);
                QString::default()
            }
            Err(error) => QString::from(error.code().as_str()),
        }
    }

    fn listed(&self, url: &QString) -> QString {
        crate::site_filter().listed(&String::from(url)).map_or_else(QString::default, |blocked| blocked_json(&blocked))
    }

    fn check_video(self: Pin<&mut Self>, answers: &QString, page: &QString) -> QString {
        let sites = crate::site_filter();
        let sources: Vec<Source> = String::from(answers).lines().filter_map(Source::parse).collect();
        // A video that can't go anyway is said so by `Players`.
        let Ok(request) = players::request(&sources) else { return QString::default() };
        let page = String::from(page);
        if let Some((_, blocked)) = sites.first_listed([request.address.as_str(), page.as_str()]) {
            return blocked_json(&blocked);
        }
        // Where the address leads is only worth a look while a list is on.
        if !sites.is_on() {
            return QString::default();
        }
        let thread = self.qt_thread();
        let answers = answers.clone();
        let spawned = std::thread::Builder::new().name("sofa-video-check".to_owned()).spawn(move || {
            let blocked = walk(&request.address).map_or_else(QString::default, |b| blocked_json(&b));
            // Refused only once the window is gone: nobody is left to tell.
            drop(thread.queue(move |object| object.video_checked(answers, blocked)));
        });
        match spawned {
            Ok(_) => QString::from("wait"),
            Err(error) => {
                eprintln!("sofa-tv-browser: where a video leads could not be looked at ({error})");
                QString::default()
            }
        }
    }

    fn allow(self: Pin<&mut Self>, url: &QString, in_private: bool) -> QString {
        let site = crate::site_filter().allow(&String::from(url), in_private).unwrap_or_else(|error| {
            eprintln!("sofa-tv-browser: the allowed sites could not be written: {error}");
            site_filters_host(&String::from(url))
        });
        self.changed();
        QString::from(site.unwrap_or_default().as_str())
    }

    fn block_again(self: Pin<&mut Self>, site: &QString) {
        if let Err(error) = crate::site_filter().block_again(&String::from(site)) {
            eprintln!("sofa-tv-browser: the allowed sites could not be written: {error}");
        }
        self.changed();
    }
}

/// The site of `url` when it couldn't be written down (it is let through all the same, until Sofa ends).
fn site_filters_host(url: &str) -> Option<String> {
    sofa_core::sites::registrable_domain(url)
}
