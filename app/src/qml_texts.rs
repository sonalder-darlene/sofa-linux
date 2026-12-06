//! A check that every text the screens show goes through Qt's translation (`qsTr` in QML and JavaScript), so that
//! `translations/update.sh` (lupdate) puts it in the catalogues. A text written as a plain string would stay in
//! English whatever the language.
//!
//! A text is a string literal that starts with a capital letter and has a small one in it ("Settings", "Turn on").
//! Strings that are not texts by that rule (icon names, settings keys, "#fff") are not looked at.

/// Where a text was found that is not passed to `qsTr`: the file, the line (from 1) and the text.
#[derive(Debug, PartialEq, Eq)]
struct Unwrapped {
    file: String,
    line: usize,
    text: String,
}

/// The literals of `line` that look like texts and are not passed to a translation function. Comments (`//` outside
/// a string) are left out.
fn unwrapped_in_line(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    // The end of the last translated literal: the one right after it (", ") is its disambiguation, not a text.
    let mut after_translated: Option<usize> = None;
    while i < chars.len() {
        let c = chars[i];
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            break;
        }
        if c != '"' && c != '\'' {
            i += 1;
            continue;
        }
        let start = i;
        let mut text = String::new();
        i += 1;
        while i < chars.len() && chars[i] != c {
            if chars[i] == '\\' {
                i += 1;
            }
            if let Some(&ch) = chars.get(i) {
                text.push(ch);
            }
            i += 1;
        }
        let end = i;
        i += 1;
        let before: String = chars[..start].iter().collect();
        let before = before.trim_end();
        let translated = ["qsTr(", "qsTranslate(", "qsTrId(", "QT_TR_NOOP(", "QT_TRANSLATE_NOOP("]
            .iter()
            .any(|f| before.ends_with(f))
            || (before.ends_with(',')
                && after_translated
                    .is_some_and(|e| chars[e + 1..start].iter().all(|ch| *ch == ',' || ch.is_whitespace())));
        if translated {
            after_translated = Some(end);
        } else if looks_like_text(&text) {
            out.push(text);
        }
    }
    out
}

/// A capital letter first and a small letter somewhere: a word or a sentence for people to read.
fn looks_like_text(s: &str) -> bool {
    s.chars().next().is_some_and(char::is_uppercase) && s.chars().any(char::is_lowercase)
}

/// Lines and files whose strings are not texts for the screens: key names of keyboard shortcuts, Sofa's name, and
/// the media check (`--check`), whose report is for the command line and its logs.
fn exempt(file: &str, line: &str, text: &str) -> bool {
    let trimmed = line.trim_start();
    file == "Check.qml" || trimmed.starts_with("sequence:") || trimmed.starts_with("sequences:") || text == "Sofa"
}

/// Every text in the QML and JavaScript files of `dir` that is not passed to `qsTr`.
fn unwrapped_in(dir: &std::path::Path) -> std::io::Result<Vec<Unwrapped>> {
    let mut found = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.filter_map(Result::ok).map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_owned) else { continue };
        if !name.ends_with(".qml") && !name.ends_with(".js") {
            continue;
        }
        for (n, line) in std::fs::read_to_string(&path)?.lines().enumerate() {
            for text in unwrapped_in_line(line) {
                if !exempt(&name, line, &text) {
                    found.push(Unwrapped { file: name.clone(), line: n + 1, text });
                }
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_text_is_found() {
        assert_eq!(unwrapped_in_line(r#"    text: "Turn on""#), ["Turn on"]);
        assert_eq!(unwrapped_in_line(r#"{ text: qsTr("Yes"), detail: "Not translated" }"#), ["Not translated"]);
        assert_eq!(unwrapped_in_line(r#"say(on ? "It is on" : qsTr("It is off"))"#), ["It is on"]);
    }

    #[test]
    fn translated_texts_and_other_strings_pass() {
        assert!(unwrapped_in_line(r#"    text: qsTr("Turn on")"#).is_empty());
        assert!(unwrapped_in_line(r#"    text: qsTr("Back", "the page before")"#).is_empty());
        assert!(unwrapped_in_line(r#"    text: qsTr("%n site(s)", "", n).arg("x")"#).is_empty());
        assert!(unwrapped_in_line(r#"    icon.name: "go-home"; Session.value("adblock") === "true""#).is_empty());
        assert!(unwrapped_in_line(r#"    // A comment with "Words" in it"#).is_empty());
        assert!(unwrapped_in_line(r#"    text: qsTr("Say \"Hello\" now")"#).is_empty());
    }

    #[test]
    fn every_text_of_the_screens_is_translatable() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("qml");
        let found = unwrapped_in(&dir).expect("the QML folder can be read");
        assert!(found.is_empty(), "texts not passed to qsTr (lupdate won't find them): {found:#?}");
    }
}
