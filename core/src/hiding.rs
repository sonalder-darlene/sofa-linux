//! Hiding what ads leave behind on a page: the empty boxes, the "Advertisement" labels, the banners a site serves
//! from its own address. The filter lists name them by CSS selector ([`crate::ads`]); this is how a page asks and
//! how it is answered.
//!
//! A small script runs at the start of every document, in a world of its own that the page's scripts can't reach.
//! It asks once for the selectors of its page, and then, as the page grows, for the selectors that go with the class
//! and id names it sees: of the tens of thousands of rules that start with a class or an id, only those the page
//! has a use for. It asks through the console, marked with a tag the page can't read, and is answered with a script
//! run in the same world. All it ever does with an answer is put selectors in one style sheet of its own, each as
//! `selector { display: none !important }`. A page can still show such an element with an inline style marked
//! important; the lists' procedural rules and scriptlets are not applied.

use std::fmt;
use std::hash::{BuildHasher, RandomState};

use serde_json::{Value, json};

use crate::ads::{AdBlocker, MAX_NAMES};

/// The longest class or id name the lists are asked about.
const MAX_NAME_CHARS: usize = 200;
/// The most selectors one answer carries; a page's own rules are a few hundred at most.
const MAX_SELECTORS: usize = 20_000;

/// The secret that marks the questions of the hiding script, for one run of Sofa. A page's scripts can write to the
/// console too, but can't read the tag, so they can't ask in the script's name.
#[derive(Clone, PartialEq, Eq)]
pub struct HideTag(String);

impl fmt::Debug for HideTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("HideTag(…)")
    }
}

/// One question from a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// The document's own key: the answer is addressed to it, so no other frame takes it.
    pub key: String,
    /// The document's address.
    pub url: String,
    /// The class names it asks about; none in its first question, which is about the page itself.
    pub classes: Vec<String>,
    /// The id names it asks about.
    pub ids: Vec<String>,
    /// Whether this is the document's first question.
    pub first: bool,
}

impl HideTag {
    /// A new random tag.
    #[must_use]
    pub fn random() -> Self {
        // Each RandomState is keyed from the system's random source; two give 128 bits.
        let half = || RandomState::new().hash_one(0_u8);
        Self(format!("sofa-hide:{:016x}{:016x} ", half(), half()))
    }

    /// The hiding script, to run at the start of every document in every frame, after the press script, in the same
    /// world.
    #[must_use]
    pub fn script(&self) -> String {
        SCRIPT.replace("__TAG__", &self.0).replace("__MOST__", &MAX_NAMES.to_string())
    }

    /// Reads a console message: a question from the hiding script, or `None` for anything else (a page's own
    /// message, a question that isn't well formed).
    #[must_use]
    pub fn read(&self, message: &str) -> Option<Question> {
        let value: Value = serde_json::from_str(message.strip_prefix(self.0.as_str())?).ok()?;
        let key = value.get("k")?.as_str().filter(|k| is_key(k))?;
        let url = value.get("u")?.as_str().filter(|u| u.starts_with("http://") || u.starts_with("https://"))?;
        let names = |field: &str| -> Vec<String> {
            let listed = value.get(field).and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
            listed
                .iter()
                .filter_map(Value::as_str)
                .filter(|name| !name.is_empty() && name.len() <= MAX_NAME_CHARS)
                .take(MAX_NAMES)
                .map(str::to_owned)
                .collect()
        };
        Some(Question {
            key: key.to_owned(),
            url: url.to_owned(),
            classes: names("c"),
            ids: names("i"),
            first: value.get("f").and_then(Value::as_bool).unwrap_or(false),
        })
    }
}

/// Whether `key` is a document's key as the script makes it: a few letters and digits.
fn is_key(key: &str) -> bool {
    (1..=24).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// The script that answers `question`, asked by a document of the tab whose page is at `page`; `None` when there is
/// nothing to hide (ad blocking is off there, or the lists have nothing for it). To run in the world the question
/// came from, in every frame of the tab: only the document with the question's key takes it.
#[must_use]
pub fn answer(ads: &AdBlocker, page: &str, question: &Question) -> Option<String> {
    let (mut selectors, by_name) = if question.first {
        let hiding = ads.page_hiding(page, &question.url)?;
        (hiding.selectors, hiding.by_name)
    } else {
        let classes: Vec<&str> = question.classes.iter().map(String::as_str).collect();
        let ids: Vec<&str> = question.ids.iter().map(String::as_str).collect();
        (ads.hiding_for_names(page, &question.url, &classes, &ids), true)
    };
    selectors.truncate(MAX_SELECTORS);
    if selectors.is_empty() && !(question.first && by_name) {
        return None;
    }
    // JSON is JavaScript here: the key is letters and digits, and the selectors are quoted strings in which the
    // two line separators JSON leaves bare are escaped too.
    let list = json!(selectors).to_string().replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029");
    Some(format!(
        "if (typeof sofaHide === \"function\") sofaHide(\"{}\", {list}, {});",
        question.key,
        question.first && by_name
    ))
}

/// See [`HideTag::script`]. `__TAG__` is the tag, `__MOST__` the most names one question carries.
const SCRIPT: &str = r##"(() => {
    if (!/^https?:$/.test(location.protocol)) {
        return;
    }
    const tag = "__TAG__", most = __MOST__, total = 20000;
    const key = Math.random().toString(36).slice(2, 14) || "k";
    const say = console.log.bind(console);
    const seen = new Set();
    let classes = [], ids = [], timer = 0, sheet = null, watching = false;
    const ask = (first) => {
        say(tag + JSON.stringify({ k: key, u: location.href, f: first, c: classes, i: ids }));
        classes = [];
        ids = [];
    };
    // The page may put a list of style sheets of its own in place of the document's: ours goes back in.
    const keep = () => {
        if (sheet && !document.adoptedStyleSheets.includes(sheet)) {
            document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
        }
    };
    const flush = () => {
        timer = 0;
        if (classes.length > 0 || ids.length > 0) {
            ask(false);
        }
    };
    const note = (list, mark, name) => {
        if (!name || name.length > 200 || seen.size >= total || seen.has(mark + name)) {
            return;
        }
        seen.add(mark + name);
        list.push(name);
        if (classes.length + ids.length >= most) {
            flush();
        } else if (!timer) {
            timer = setTimeout(flush, 80);
        }
    };
    const look = (element) => {
        if (element.id && typeof element.id === "string") {
            note(ids, "#", element.id);
        }
        const names = element.classList;
        for (let n = 0; names && n < names.length; n++) {
            note(classes, ".", names[n]);
        }
    };
    const lookAll = (root) => {
        if (root.nodeType !== 1) {
            return;
        }
        look(root);
        const all = root.querySelectorAll("[id], [class]");
        for (let n = 0; n < all.length; n++) {
            look(all[n]);
        }
    };
    const watch = () => {
        if (watching) {
            return;
        }
        watching = true;
        if (document.documentElement) {
            lookAll(document.documentElement);
        }
        new MutationObserver((changes) => {
            keep();
            for (const change of changes) {
                if (change.type === "attributes") {
                    look(change.target);
                } else {
                    for (const node of change.addedNodes) {
                        lookAll(node);
                    }
                }
            }
        }).observe(document, { childList: true, subtree: true, attributes: true, attributeFilter: ["id", "class"] });
    };
    globalThis.sofaHide = (to, selectors, names) => {
        if (to !== key) {
            return;
        }
        if (!sheet && selectors.length > 0) {
            sheet = new CSSStyleSheet();
        }
        keep();
        for (const selector of selectors) {
            // One rule each: a selector this engine doesn't know is left out alone.
            try {
                sheet.insertRule(selector + " { display: none !important; }", sheet.cssRules.length);
            } catch (error) {}
        }
        if (names) {
            watch();
        }
    };
    ask(true);
})();"##;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ads::CompiledLists;
    use crate::filter_lists::{ListFormat, ListText};

    fn ads(rules: &str) -> AdBlocker {
        let ads = AdBlocker::new(true);
        let text = ListText { id: "r".to_owned(), text: rules.to_owned().into(), format: ListFormat::Rules };
        ads.publish(CompiledLists::compile(&[text]));
        ads
    }

    fn question(tag: &HideTag, body: &str) -> Option<Question> {
        tag.read(&format!("{}{body}", tag.0))
    }

    #[test]
    fn the_script_carries_its_tag_and_only_messages_with_the_tag_are_questions() {
        let tag = HideTag::random();
        let script = tag.script();
        assert!(script.contains(&tag.0) && !script.contains("__TAG__") && !script.contains("__MOST__"));
        assert_ne!(tag, HideTag::random());
        let body = r#"{"k":"abc123","u":"https://news.example/a","f":true,"c":[],"i":[]}"#;
        let asked = question(&tag, body).expect("a question");
        assert_eq!((asked.key.as_str(), asked.url.as_str(), asked.first), ("abc123", "https://news.example/a", true));
        assert_eq!(tag.read(body), None);
        assert_eq!(HideTag::random().read(&format!("{}{body}", tag.0)), None);
        assert_eq!(format!("{tag:?}"), "HideTag(…)");
    }

    #[test]
    fn questions_that_are_not_well_formed_are_dropped() {
        let tag = HideTag::random();
        for bad in [
            "",
            "not json",
            r#"{"u":"https://news.example/"}"#,
            r#"{"k":"abc","u":"file:///etc/passwd"}"#,
            r#"{"k":"a\"); alert(1); (\"","u":"https://news.example/"}"#,
            r#"{"k":"ABC","u":"https://news.example/"}"#,
            r#"{"k":"","u":"https://news.example/"}"#,
        ] {
            assert_eq!(question(&tag, bad), None, "{bad}");
        }
        // Names that aren't text, are empty or are very long are left out; the rest stay.
        let long = "x".repeat(300);
        let body = format!(r#"{{"k":"abc","u":"https://news.example/","c":["ad-box",7,"","{long}"],"i":"no"}}"#);
        let asked = question(&tag, &body).expect("a question");
        assert_eq!(asked.classes, ["ad-box"]);
        assert!(asked.ids.is_empty() && !asked.first);
    }

    #[test]
    fn a_documents_first_question_gets_its_pages_selectors_and_the_go_ahead_for_names() {
        let ads = ads("news.example##.promo\n##.ad-box\n##div[data-ad]\n");
        let tag = HideTag::random();
        let page = "https://news.example/story";
        let first = question(&tag, r#"{"k":"k1","u":"https://news.example/story","f":true}"#).expect("a question");
        assert_eq!(
            answer(&ads, page, &first).as_deref(),
            Some(r#"if (typeof sofaHide === "function") sofaHide("k1", [".promo","div[data-ad]"], true);"#)
        );
        let names = question(&tag, r#"{"k":"k1","u":"https://news.example/story","c":["ad-box","story"],"i":["top"]}"#)
            .expect("a question");
        assert_eq!(
            answer(&ads, page, &names).as_deref(),
            Some(r#"if (typeof sofaHide === "function") sofaHide("k1", [".ad-box"], false);"#)
        );
        // Names the lists don't know get no answer at all.
        let none = question(&tag, r#"{"k":"k1","u":"https://news.example/story","c":["story"]}"#).expect("a question");
        assert_eq!(answer(&ads, page, &none), None);
    }

    #[test]
    fn nothing_is_answered_where_ad_blocking_is_off() -> std::io::Result<()> {
        let ads = ads("##.ad-box\n##div[data-ad]\n");
        let tag = HideTag::random();
        let page = "https://news.example/";
        let first = question(&tag, r#"{"k":"k1","u":"https://news.example/","f":true}"#).expect("a question");
        assert!(answer(&ads, page, &first).is_some());
        ads.allow_site(page, true, false)?;
        assert_eq!(answer(&ads, page, &first), None);
        // A frame is switched with the page it is shown in, not by its own address.
        assert!(answer(&ads, "https://other.example/", &first).is_some());
        ads.set_enabled(false);
        assert_eq!(answer(&ads, "https://other.example/", &first), None);
        Ok(())
    }

    #[test]
    fn selectors_reach_the_answer_as_quoted_text() {
        let ads = ads("news.example##a[title=\"x\\\"y\"]\nnews.example##div[data-x='</script>']\n");
        let tag = HideTag::random();
        let page = "https://news.example/";
        let first = question(&tag, r#"{"k":"k1","u":"https://news.example/","f":true}"#).expect("a question");
        let script = answer(&ads, page, &first).expect("an answer");
        // Each arrives inside a string, its quotes and backslashes escaped.
        assert!(script.contains(r#"["a[title=\"x\\\"y\"]","div[data-x='</script>']"]"#), "{script}");
    }
}
