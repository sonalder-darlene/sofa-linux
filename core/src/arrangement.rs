//! An order of things and which of them are shown, as the user arranged them in Settings: the menu's buttons
//! ([`MENU`]), the start page's rows and buttons ([`HomeLayout`]).
//!
//! Stored as one string: ids in order, separated by commas, a hidden one prefixed with `-`, for example
//! `watch,home,-back`. "" is the default, so someone who never changed it gets a later version's default. The ids
//! never change and match Sofa on Android, so a stored value or a settings backup stays readable: unknown ids are
//! skipped, and a thing added in a later version shows up at its default place.

/// Something to arrange.
#[derive(Debug, PartialEq, Eq)]
pub struct Item {
    /// The name it is stored under.
    pub id: &'static str,
    /// Can't be hidden.
    pub locked: bool,
}

const fn item(id: &'static str) -> Item {
    Item { id, locked: false }
}

const fn locked(id: &'static str) -> Item {
    Item { id, locked: true }
}

/// The menu's buttons in their default order (`menu_buttons`). `zoom` is the zoom group (smaller, the percentage,
/// larger), moved as one. Home and Settings can't be hidden: without Settings there would be no way back to this
/// choice, without Home no way to the start page.
pub const MENU: &[Item] = &[
    locked("home"),
    item("watch"),
    // Only in Sofa for Linux. A stored order from Sofa on Android doesn't name it, so it takes this place there.
    item("play_in"),
    item("back"),
    item("forward"),
    item("reload"),
    item("find"),
    item("bookmark"),
    item("pin"),
    item("app"),
    item("history"),
    item("bookmarks"),
    item("downloads"),
    item("adblock"),
    item("auto_watch"),
    item("user_agent"),
    item("scroll"),
    item("pointer"),
    item("zoom"),
    locked("settings"),
];

/// The start page's rows in their default order (the first part of `home_layout`).
pub const HOME_ROWS: &[Item] = &[item("quick_access"), item("apps"), item("most_visited"), item("bookmarks")];

/// The start page's buttons after the search button, in their default order (the second part of `home_layout`).
pub const HOME_BUTTONS: &[Item] = &[
    item("bookmarks"),
    item("history"),
    item("downloads"),
    item("private"),
    item("adblock"),
    locked("settings"),
    item("exit"),
];

/// One thing of an [`Arrangement`] and whether it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// The thing.
    pub item: &'static Item,
    /// Whether it is shown.
    pub shown: bool,
}

/// The things of one list in the user's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrangement {
    all: &'static [Item],
    entries: Vec<Entry>,
}

impl Arrangement {
    /// Everything of `all`, in that order, shown.
    #[must_use]
    pub fn default_of(all: &'static [Item]) -> Self {
        Self { all, entries: all.iter().map(|item| Entry { item, shown: true }).collect() }
    }

    /// `stored` as [`Self::encode`] wrote it. Ids it doesn't know and repeats are skipped; a locked one is shown
    /// whatever the text says; one the text doesn't name goes after the one before it in the default order.
    #[must_use]
    pub fn decode(all: &'static [Item], stored: &str) -> Self {
        if stored.trim().is_empty() {
            return Self::default_of(all);
        }
        let mut entries: Vec<Entry> = Vec::with_capacity(all.len());
        for raw in stored.split(',') {
            let token = raw.trim();
            let (hidden, id) = token.strip_prefix('-').map_or((false, token), |id| (true, id));
            let Some(item) = all.iter().find(|i| i.id == id) else { continue };
            if !entries.iter().any(|e| e.item == item) {
                entries.push(Entry { item, shown: !hidden || item.locked });
            }
        }
        for (i, item) in all.iter().enumerate() {
            if entries.iter().any(|e| e.item == item) {
                continue;
            }
            let before = all[..i].iter().rev().find_map(|b| entries.iter().position(|e| e.item == b));
            entries.insert(before.map_or(0, |at| at + 1), Entry { item, shown: true });
        }
        Self { all, entries }
    }

    /// The text Settings keep: "" for the default.
    #[must_use]
    pub fn encode(&self) -> String {
        if self.is_default() {
            return String::new();
        }
        let ids: Vec<String> =
            self.entries.iter().map(|e| format!("{}{}", if e.shown { "" } else { "-" }, e.item.id)).collect();
        ids.join(",")
    }

    /// Every thing, in the user's order.
    #[must_use]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The ids of the shown things, in the user's order.
    pub fn shown(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.entries.iter().filter(|e| e.shown).map(|e| e.item.id)
    }

    /// Whether everything is shown, in the default order.
    #[must_use]
    pub fn is_default(&self) -> bool {
        self.entries.len() == self.all.len() && self.entries.iter().zip(self.all).all(|(e, a)| e.shown && e.item == a)
    }

    /// How many things are hidden.
    #[must_use]
    pub fn hidden_count(&self) -> usize {
        self.entries.iter().filter(|e| !e.shown).count()
    }

    /// Whether the thing `id` is shown.
    #[must_use]
    pub fn is_shown(&self, id: &str) -> bool {
        self.entries.iter().any(|e| e.item.id == id && e.shown)
    }

    /// The thing at `from` moved to `to` (places in [`Self::entries`]); a move out of range changes nothing.
    #[must_use]
    pub fn moved(mut self, from: usize, to: usize) -> Self {
        if from < self.entries.len() && to < self.entries.len() && from != to {
            let entry = self.entries.remove(from);
            self.entries.insert(to, entry);
        }
        self
    }

    /// The thing at `index` shown or hidden; a locked one stays shown.
    #[must_use]
    pub fn with_shown_at(mut self, index: usize, on: bool) -> Self {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.shown = on || entry.item.locked;
        }
        self
    }

    /// The thing `id` shown or hidden, wherever it is.
    #[must_use]
    pub fn with_shown(self, id: &str, on: bool) -> Self {
        match self.entries.iter().position(|e| e.item.id == id) {
            Some(index) => self.with_shown_at(index, on),
            None => self,
        }
    }
}

/// The start page as arranged in Settings → Start page: its rows, its buttons, and how many lines of bookmarks it
/// shows.
///
/// Stored as one setting, `home_layout`: the rows, `;`, the buttons, `;`, the number of bookmark lines, for example
/// `bookmarks,quick_access,most_visited;history,-exit;2`. "" is the default page (a part left empty is that part's
/// default). Whether Most visited is shown is a setting of its own (`most_visited`), so the string only keeps its
/// place and the two can never disagree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeLayout {
    /// The rows, Most visited shown or hidden as its own setting says.
    pub rows: Arrangement,
    /// The buttons after the search button.
    pub buttons: Arrangement,
    /// How many lines of bookmarks, 1 to [`HomeLayout::MAX_BOOKMARK_ROWS`].
    pub bookmark_rows: usize,
}

impl HomeLayout {
    /// Bookmarks to a line.
    pub const PER_ROW: usize = 12;
    /// The most lines of bookmarks.
    pub const MAX_BOOKMARK_ROWS: usize = 4;

    /// `stored` as [`Self::encode`] wrote it, with Most visited shown or hidden as its setting says.
    #[must_use]
    pub fn decode(stored: &str, most_visited: bool) -> Self {
        let mut parts = stored.split(';');
        let rows = Arrangement::decode(HOME_ROWS, parts.next().unwrap_or_default());
        let buttons = Arrangement::decode(HOME_BUTTONS, parts.next().unwrap_or_default());
        let lines = parts.next().and_then(|n| n.trim().parse::<usize>().ok()).unwrap_or(1);
        Self {
            rows: rows.with_shown("most_visited", most_visited),
            buttons,
            bookmark_rows: lines.clamp(1, Self::MAX_BOOKMARK_ROWS),
        }
    }

    /// The text Settings keep: "" for the default page. Whether Most visited shows is not written here.
    #[must_use]
    pub fn encode(&self) -> String {
        if self.is_default() {
            return String::new();
        }
        let rows = self.rows.clone().with_shown("most_visited", true);
        format!("{};{};{}", rows.encode(), self.buttons.encode(), self.bookmark_rows)
    }

    /// Whether this is the default page, Most visited's own switch aside.
    #[must_use]
    pub fn is_default(&self) -> bool {
        self.rows.clone().with_shown("most_visited", true).is_default()
            && self.buttons.is_default()
            && self.bookmark_rows == 1
    }

    /// How many rows and buttons are hidden.
    #[must_use]
    pub fn hidden_count(&self) -> usize {
        self.rows.hidden_count() + self.buttons.hidden_count()
    }

    /// How many bookmarks the page shows at most.
    #[must_use]
    pub const fn bookmark_slots(&self) -> usize {
        self.bookmark_rows * Self::PER_ROW
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(a: &Arrangement) -> Vec<String> {
        a.entries().iter().map(|e| format!("{}{}", if e.shown { "" } else { "-" }, e.item.id)).collect()
    }

    #[test]
    fn the_ids_never_change() {
        let menu: Vec<_> = MENU.iter().map(|i| i.id).collect();
        assert_eq!(
            menu.join(","),
            "home,watch,play_in,back,forward,reload,find,bookmark,pin,app,history,bookmarks,downloads,adblock,auto_watch,\
             user_agent,scroll,pointer,zoom,settings"
        );
        let rows: Vec<_> = HOME_ROWS.iter().map(|i| i.id).collect();
        assert_eq!(rows.join(","), "quick_access,apps,most_visited,bookmarks");
        let buttons: Vec<_> = HOME_BUTTONS.iter().map(|i| i.id).collect();
        assert_eq!(buttons.join(","), "bookmarks,history,downloads,private,adblock,settings,exit");
        let locked = |all: &[Item]| all.iter().filter(|i| i.locked).map(|i| i.id).collect::<Vec<_>>();
        assert_eq!(locked(MENU), ["home", "settings"]);
        assert_eq!(locked(HOME_BUTTONS), ["settings"]);
        assert!(locked(HOME_ROWS).is_empty());
    }

    #[test]
    fn nothing_stored_is_the_default_and_the_default_is_stored_as_nothing() {
        for stored in ["", "  "] {
            let a = Arrangement::decode(MENU, stored);
            assert!(a.is_default());
            assert_eq!(a.hidden_count(), 0);
            assert_eq!(a.encode(), "");
        }
        let written_out: Vec<_> = MENU.iter().map(|i| i.id).collect();
        assert_eq!(Arrangement::decode(MENU, &written_out.join(",")).encode(), "");
    }

    #[test]
    fn an_order_round_trips_with_its_hidden_ones() {
        let a = Arrangement::decode(MENU, "").moved(MENU.len() - 1, 0).with_shown("forward", false);
        let stored = a.encode();
        assert!(stored.starts_with("settings,home,watch,play_in,back,-forward,reload"), "{stored}");
        assert_eq!(Arrangement::decode(MENU, &stored), a);
        assert_eq!(a.hidden_count(), 1);
        assert!(!a.is_shown("forward"));
        assert!(!a.shown().any(|id| id == "forward"));
        assert_eq!(a.shown().next(), Some("settings"));
    }

    #[test]
    fn unknown_ids_and_repeats_are_skipped() {
        let a = Arrangement::decode(HOME_ROWS, "bookmarks, nonsense ,bookmarks,-bookmarks,quick_access,,most_visited");
        assert_eq!(ids(&a), ["bookmarks", "quick_access", "apps", "most_visited"]);
    }

    #[test]
    fn a_locked_one_can_not_be_hidden() {
        let a = Arrangement::decode(MENU, "-settings,-home,-back");
        assert!(a.is_shown("settings"));
        assert!(a.is_shown("home"));
        assert!(!a.is_shown("back"));
        let a = a.with_shown("home", false).with_shown_at(0, false);
        assert!(a.is_shown("home"));
        assert!(a.is_shown("settings"));
        assert_eq!(a.hidden_count(), 1);
    }

    #[test]
    fn one_the_stored_text_does_not_name_goes_after_the_one_before_it() {
        // "history" is not named: it follows "bookmarks", the one before it by default, wherever that one is.
        let a = Arrangement::decode(HOME_BUTTONS, "exit,settings,bookmarks,private,adblock,downloads");
        assert_eq!(ids(&a), ["exit", "settings", "bookmarks", "history", "private", "adblock", "downloads"]);
        // The first by default, not named: it goes first.
        let a = Arrangement::decode(HOME_BUTTONS, "exit,history");
        assert_eq!(ids(&a)[..3], ["bookmarks", "exit", "history"]);
        // After a hidden one too.
        let a = Arrangement::decode(HOME_ROWS, "-most_visited,quick_access");
        assert_eq!(ids(&a), ["-most_visited", "bookmarks", "quick_access", "apps"]);
    }

    #[test]
    fn an_order_without_play_in_reads_as_before_with_play_in_after_watch() {
        // An order written where Play in… doesn't exist: every other button keeps its place and its hidden mark, and
        // Play in… comes right after Watch, wherever Watch went.
        let a = Arrangement::decode(MENU, "settings,home,-back,watch,forward,reload,later_button,zoom");
        let got = ids(&a);
        assert_eq!(got[..6], ["settings", "home", "-back", "watch", "play_in", "forward"]);
        assert!(a.is_shown("play_in"));
        assert!(!got.iter().any(|id| id == "later_button"));
        // Every id written out in the old default order, Play in… left out: still the default.
        let old_default = MENU.iter().map(|i| i.id).filter(|id| *id != "play_in").collect::<Vec<_>>().join(",");
        assert_eq!(Arrangement::decode(MENU, &old_default).encode(), "");
        // Hidden, it stays hidden.
        let hidden = Arrangement::decode(MENU, "").with_shown("play_in", false);
        assert!(!Arrangement::decode(MENU, &hidden.encode()).is_shown("play_in"));
    }

    #[test]
    fn a_move_out_of_range_changes_nothing() {
        let a = Arrangement::default_of(HOME_ROWS);
        assert_eq!(a.clone().moved(0, 4), a);
        assert_eq!(a.clone().moved(5, 0), a);
        assert_eq!(a.clone().moved(1, 1), a);
        assert_eq!(ids(&a.clone().moved(0, 2)), ["apps", "most_visited", "quick_access", "bookmarks"]);
        assert_eq!(ids(&a.moved(2, 0)), ["most_visited", "quick_access", "apps", "bookmarks"]);
    }

    #[test]
    fn the_start_page_round_trips() {
        let home = HomeLayout::decode("bookmarks,quick_access,most_visited;settings,bookmarks,-exit;3", true);
        assert_eq!(ids(&home.rows), ["bookmarks", "quick_access", "apps", "most_visited"]);
        assert_eq!(home.buttons.shown().next(), Some("settings"));
        assert!(!home.buttons.is_shown("exit"));
        assert_eq!(home.bookmark_rows, 3);
        assert_eq!(home.bookmark_slots(), 36);
        assert_eq!(home.hidden_count(), 1);
        assert_eq!(HomeLayout::decode(&home.encode(), true), home);
        assert_eq!(
            home.encode(),
            "bookmarks,quick_access,apps,most_visited;settings,bookmarks,history,downloads,private,adblock,-exit;3"
        );
    }

    #[test]
    fn the_default_start_page_is_stored_as_nothing_and_parts_may_be_missing() {
        for stored in ["", ";", ";;1", ";;", "quick_access,most_visited,bookmarks;;1"] {
            let home = HomeLayout::decode(stored, true);
            assert!(home.is_default(), "{stored:?}");
            assert_eq!(home.encode(), "");
        }
        let home = HomeLayout::decode(";;2", true);
        assert_eq!(home.encode(), ";;2");
        for (stored, lines) in [(";;0", 1), (";;9", 4), (";;x", 1), (";; 4 ", 4)] {
            assert_eq!(HomeLayout::decode(stored, true).bookmark_rows, lines, "{stored:?}");
        }
    }

    #[test]
    fn most_visited_follows_its_own_setting_and_is_never_written_as_hidden() {
        let home = HomeLayout::decode("-most_visited,bookmarks,quick_access;;1", true);
        assert!(home.rows.is_shown("most_visited"));
        let home = HomeLayout::decode("", false);
        assert!(!home.rows.is_shown("most_visited"));
        assert_eq!(home.hidden_count(), 1);
        // Hidden by its own setting alone: still the default page, stored as nothing.
        assert!(home.is_default());
        assert_eq!(home.encode(), "");
        let home = HomeLayout::decode("most_visited,quick_access,bookmarks;;1", false);
        assert_eq!(home.encode(), "most_visited,quick_access,apps,bookmarks;;1");
    }
}
