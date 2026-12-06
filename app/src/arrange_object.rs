//! `Arrange`, the QML singleton for the orders the user arranges in Settings (the menu's buttons, the start page's
//! rows and buttons). It keeps nothing itself: each call takes the stored text and gives the new one, and the rules
//! are all in `sofa_core::arrangement`.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        /// Orders of things, as QML sees them.
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        type Arrange = super::ArrangeRust;

        /// The list `kind` ("menu", "rows" or "buttons") as `stored` says: `{entries: [{id, shown, locked}],
        /// isDefault, hidden}`.
        #[qinvokable]
        fn list(&self, kind: &QString, stored: &QString) -> QString;
        /// `stored` with the thing at `from` moved to `to`.
        #[qinvokable]
        fn moved(&self, kind: &QString, stored: &QString, from: i32, to: i32) -> QString;
        /// `stored` with the thing at `index` shown or hidden.
        #[qinvokable]
        fn shown(&self, kind: &QString, stored: &QString, index: i32, on: bool) -> QString;
        /// The start page layout `stored` (the `home_layout` setting), Most visited shown as its own setting says:
        /// `{rows, buttons, bookmarkRows, bookmarkSlots, maxBookmarkRows, perRow, isDefault, hidden}`, `rows` and `buttons`
        /// being texts for [`Self::list`].
        #[qinvokable]
        fn home(&self, stored: &QString, most_visited: bool) -> QString;
        /// The `home_layout` setting for these rows, buttons and lines of bookmarks.
        #[qinvokable]
        #[cxx_name = "homeOf"]
        fn home_of(&self, rows: &QString, buttons: &QString, bookmark_rows: i32) -> QString;
    }
}

use cxx_qt_lib::QString;
use serde_json::{Value, json};
use sofa_core::arrangement::{Arrangement, HOME_BUTTONS, HOME_ROWS, HomeLayout, Item, MENU};

use crate::reply::text;

/// State behind [`qobject::Arrange`]: none.
#[derive(Debug, Default)]
pub struct ArrangeRust;

fn items(kind: &QString) -> &'static [Item] {
    match String::from(kind).as_str() {
        "rows" => HOME_ROWS,
        "buttons" => HOME_BUTTONS,
        _ => MENU,
    }
}

fn read(kind: &QString, stored: &QString) -> Arrangement {
    Arrangement::decode(items(kind), &String::from(stored))
}

/// An arrangement as the text Settings keep.
fn write(arrangement: &Arrangement) -> QString {
    QString::from(arrangement.encode().as_str())
}

impl qobject::Arrange {
    fn list(&self, kind: &QString, stored: &QString) -> QString {
        let arrangement = read(kind, stored);
        let entries: Vec<Value> = arrangement
            .entries()
            .iter()
            .map(|e| json!({ "id": e.item.id, "shown": e.shown, "locked": e.item.locked }))
            .collect();
        text(&json!({
            "entries": entries,
            "isDefault": arrangement.is_default(),
            "hidden": arrangement.hidden_count(),
        }))
    }

    fn moved(&self, kind: &QString, stored: &QString, from: i32, to: i32) -> QString {
        let arrangement = read(kind, stored);
        match (usize::try_from(from), usize::try_from(to)) {
            (Ok(from), Ok(to)) => write(&arrangement.moved(from, to)),
            _ => write(&arrangement),
        }
    }

    fn shown(&self, kind: &QString, stored: &QString, index: i32, on: bool) -> QString {
        let arrangement = read(kind, stored);
        match usize::try_from(index) {
            Ok(index) => write(&arrangement.with_shown_at(index, on)),
            Err(_) => write(&arrangement),
        }
    }

    fn home(&self, stored: &QString, most_visited: bool) -> QString {
        let home = HomeLayout::decode(&String::from(stored), most_visited);
        text(&json!({
            "rows": home.rows.encode(),
            "buttons": home.buttons.encode(),
            "bookmarkRows": home.bookmark_rows,
            "bookmarkSlots": home.bookmark_slots(),
            "maxBookmarkRows": HomeLayout::MAX_BOOKMARK_ROWS,
            "perRow": HomeLayout::PER_ROW,
            "isDefault": home.is_default(),
            "hidden": home.hidden_count(),
        }))
    }

    fn home_of(&self, rows: &QString, buttons: &QString, bookmark_rows: i32) -> QString {
        let home = HomeLayout {
            rows: Arrangement::decode(HOME_ROWS, &String::from(rows)),
            buttons: Arrangement::decode(HOME_BUTTONS, &String::from(buttons)),
            bookmark_rows: usize::try_from(bookmark_rows).unwrap_or(1).clamp(1, HomeLayout::MAX_BOOKMARK_ROWS),
        };
        QString::from(home.encode().as_str())
    }
}
