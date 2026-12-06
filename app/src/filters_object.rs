//! `FilterLists`, the QML singleton for the ad blocker's lists: "Stronger ad blocking", the Filter lists screen and
//! automatic updates. The lists and the thread that downloads and compiles them are [`crate::filters`].

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        /// The ad blocker's filter lists.
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        type FilterLists = super::FilterListsRust;

        /// Has `changed` and `finished` follow the work on the lists. Once, when the window is made.
        #[qinvokable]
        fn start(self: Pin<&mut Self>);
        /// `{lists: [{id, name, enabled, rules, updated, error, bundled, stronger, downloaded, hasAddress, busy}],
        /// rules, stronger, strongerChosen, busy}`: `updated` in milliseconds since 1970 (0: never), `error` a
        /// sentence ("" for none), `rules` at the top the number in use.
        #[qinvokable]
        fn state(&self) -> QString;
        /// Switches "Stronger ad blocking" (EasyList and EasyPrivacy) on or off; switched on, the lists not
        /// downloaded yet are. Returns whether a download began.
        #[qinvokable]
        #[cxx_name = "setStronger"]
        fn set_stronger(self: Pin<&mut Self>, on: bool) -> bool;
        /// Switches one list; switched on without ever having been downloaded, it is. Returns whether a download
        /// began.
        #[qinvokable]
        #[cxx_name = "setEnabled"]
        fn set_enabled(self: Pin<&mut Self>, id: &QString, on: bool) -> bool;
        /// Adds the list at the address typed and downloads it. "" when the download began, else why not, as a
        /// sentence.
        #[qinvokable]
        fn add(self: Pin<&mut Self>, typed: &QString) -> QString;
        #[qinvokable]
        fn remove(self: Pin<&mut Self>, id: &QString);
        /// Goes back to the copy of a built-in list that came with Sofa.
        #[qinvokable]
        #[cxx_name = "useBuiltIn"]
        fn use_built_in(self: Pin<&mut Self>, id: &QString);
        /// Downloads one list again.
        #[qinvokable]
        fn update(self: Pin<&mut Self>, id: &QString);
        /// Downloads every list that is on again. False when there is none to download.
        #[qinvokable]
        #[cxx_name = "updateAll"]
        fn update_all(self: Pin<&mut Self>) -> bool;
        /// Automatic updates: downloads the lists that are due, when `on` and the last look was hours ago.
        #[qinvokable]
        #[cxx_name = "checkDue"]
        fn check_due(self: Pin<&mut Self>, on: bool);

        /// A console message from a page of the tab whose page is at `page`: when it is the hiding script asking
        /// what to hide, the script that answers it (to run in every frame of the tab, in the world the page's
        /// own scripts can't reach); "" for any other message, and when there is nothing to hide.
        #[qinvokable]
        #[cxx_name = "hidingAnswer"]
        fn hiding_answer(&self, message: &QString, page: &QString) -> QString;

        /// How many requests ad blocking stopped on the site of the page at `page` since this was last asked for
        /// it. A tab adds them up for the page it shows.
        #[qinvokable]
        #[cxx_name = "takeBlocked"]
        fn take_blocked(&self, page: &QString) -> i32;

        /// The lists or what is known about them changed: `state` reads differently.
        #[qsignal]
        fn changed(self: Pin<&mut Self>);
        /// The lists in use were compiled again: requests and pages follow them from now on.
        #[qsignal]
        fn compiled(self: Pin<&mut Self>);
        /// Downloads asked for ended: `purpose` is "one", "all", "stronger" or "add", `lists` is
        /// `[{name, rules, error}]` (`error` a sentence, "" when the list is in).
        #[qsignal]
        fn finished(self: Pin<&mut Self>, purpose: QString, lists: QString);
    }

    impl cxx_qt::Threading for FilterLists {}
}

use std::pin::Pin;

use cxx_qt::Threading;
use cxx_qt_lib::QString;
use serde_json::{Value, json};
use sofa_core::fetch::{self, FetchRequest};
use sofa_core::filter_lists::{self, FilterList, ListError, MAX_LIST_BYTES};
use sofa_core::hiding;

use crate::filters::{self, Purpose, Round, filters};
use crate::reply::text;

/// State behind [`qobject::FilterLists`]: none of its own, the lists are [`crate::filters`]'.
#[derive(Debug, Default)]
pub struct FilterListsRust;

fn warn(result: Result<(), ListError>) {
    if let Err(error) = result {
        eprintln!("sofa-tv-browser: {error}");
    }
}

fn list_json(list: &FilterList, downloaded: bool, busy: bool) -> Value {
    json!({
        "id": list.id,
        "name": list.name,
        "enabled": list.enabled,
        "rules": list.rules,
        "updated": list.updated,
        "error": list.error.as_deref().map(ListError::sentence_for).unwrap_or_default(),
        "bundled": list.is_bundled(),
        "stronger": list.is_stronger(),
        "downloaded": downloaded,
        "hasAddress": list.url.is_some(),
        "busy": busy,
    })
}

fn round_json(round: &Round) -> Value {
    let lists: Vec<Value> = round
        .lists
        .iter()
        .map(|(name, result)| match result {
            Ok(rules) => json!({ "name": name, "rules": rules, "error": "" }),
            Err(error) => json!({ "name": name, "rules": 0, "error": error.sentence() }),
        })
        .collect();
    Value::Array(lists)
}

impl qobject::FilterLists {
    fn start(mut self: Pin<&mut Self>) {
        let thread = self.qt_thread();
        filters().listen(move |rounds| {
            let queued = thread.queue(move |mut lists| {
                lists.as_mut().compiled();
                lists.as_mut().changed();
                for round in rounds.iter().filter(|round| round.purpose != Purpose::Auto) {
                    lists.as_mut().finished(QString::from(round.purpose.id()), text(&round_json(round)));
                }
            });
            // Refused only once the window (and this object with it) is gone: nobody is left to tell.
            drop(queued);
        });
        // The first lists may be in already; nobody was listening then.
        if crate::ad_blocker().is_ready() {
            self.as_mut().compiled();
        }
    }

    fn state(&self) -> QString {
        let filters = filters();
        let store = filters.store();
        let lists: Vec<Value> = store
            .lists()
            .iter()
            .filter(|list| !list.site)
            .map(|list| list_json(list, store.is_downloaded(&list.id), filters.is_busy(&list.id)))
            .collect();
        text(&json!({
            "lists": lists,
            "rules": filter_lists::rules_in_use(store.lists()),
            "stronger": filter_lists::stronger_on(store.lists()),
            "strongerChosen": filter_lists::stronger_chosen(store.lists()),
            "busy": filters.any_busy(),
        }))
    }

    fn set_stronger(self: Pin<&mut Self>, on: bool) -> bool {
        let filters = filters();
        let missing = {
            let mut store = filters.store();
            let ids: Vec<String> =
                store.lists().iter().filter(|list| list.is_stronger()).map(|list| list.id.clone()).collect();
            for id in &ids {
                warn(store.set_enabled(id, on));
            }
            ids.into_iter().filter(|id| on && !store.has_text(id)).collect::<Vec<_>>()
        };
        let downloading = !missing.is_empty();
        filters.download(missing, Purpose::Stronger);
        filters.compile_soon();
        self.changed();
        downloading
    }

    fn set_enabled(self: Pin<&mut Self>, id: &QString, on: bool) -> bool {
        let id = String::from(id);
        let filters = filters();
        let missing = {
            let mut store = filters.store();
            warn(store.set_enabled(&id, on));
            on && !store.has_text(&id) && store.get(&id).is_some()
        };
        if missing {
            filters.download(vec![id], Purpose::One);
        }
        filters.compile_soon();
        self.changed();
        missing
    }

    fn add(self: Pin<&mut Self>, typed: &QString) -> QString {
        let Some(address) = fetch::typed_address(&String::from(typed)) else {
            return QString::from("Type the address of a list, such as lists.example/ads.txt.");
        };
        if let Err(error) = FetchRequest::new(&address, MAX_LIST_BYTES, crate::fetch::plain_http_allowed()) {
            return QString::from(error.sentence().as_str());
        }
        let filters = filters();
        let added = filters.store().add(&address, filters::now_ms());
        match added {
            Ok(id) => {
                filters.download(vec![id], Purpose::Add);
                self.changed();
                QString::default()
            }
            Err(error) => QString::from(error.sentence().as_str()),
        }
    }

    fn remove(self: Pin<&mut Self>, id: &QString) {
        let filters = filters();
        warn(filters.store().remove(&String::from(id)));
        filters.compile_soon();
        self.changed();
    }

    fn use_built_in(self: Pin<&mut Self>, id: &QString) {
        let filters = filters();
        warn(filters.store().reset_to_bundled(&String::from(id)));
        filters.compile_soon();
        self.changed();
    }

    fn update(self: Pin<&mut Self>, id: &QString) {
        filters().download(vec![String::from(id)], Purpose::One);
        self.changed();
    }

    fn update_all(self: Pin<&mut Self>) -> bool {
        let filters = filters();
        let ids: Vec<String> = filters
            .store()
            .lists()
            .iter()
            .filter(|list| list.enabled && !list.site && list.url.is_some())
            .map(|list| list.id.clone())
            .collect();
        let any = !ids.is_empty();
        filters.download(ids, Purpose::All);
        self.changed();
        any
    }

    fn hiding_answer(&self, message: &QString, page: &QString) -> QString {
        let answer = crate::hide_tag()
            .read(&String::from(message))
            .and_then(|question| hiding::answer(crate::ad_blocker(), &String::from(page), &question));
        answer.map_or_else(QString::default, |script| QString::from(script.as_str()))
    }

    fn take_blocked(&self, page: &QString) -> i32 {
        i32::try_from(crate::ad_blocker().take_blocked(&String::from(page))).unwrap_or(i32::MAX)
    }

    fn check_due(self: Pin<&mut Self>, on: bool) {
        if !on {
            return;
        }
        let filters = filters();
        let due = filters.store().take_due(filters::installed_ms(), filters::now_ms());
        if !due.is_empty() {
            filters.download(due, Purpose::Auto);
            self.changed();
        }
    }
}
