// SPDX-License-Identifier: GPL-3.0-only
//
// The texts for the short codes the Rust side answers with. Rust keeps no English for the screens: it says what
// happened as a code ("timed-out", "unreachable lists.example") and the words are chosen here, through qsTr, so
// translations/update.sh puts them in the catalogues with every other text.

.pragma library

// A code and what follows its first space (a host name, a number), as [word, rest].
function split(code) {
    const space = code.indexOf(" ");
    return space < 0 ? [code, ""] : [code.slice(0, space), code.slice(space + 1)];
}

// Why a file (a filter list, a bookmarks or settings file) couldn't be fetched or a list couldn't be kept, as one
// sentence; "" for no problem. Codes from core/src/fetch.rs (FetchError::code), core/src/filter_lists.rs
// (ListError::code) and the typed-address answers of the Rust objects.
function problem(code) {
    if (!code) {
        return "";
    }
    const [word, host] = split(code);
    switch (word) {
    case "not-https": return qsTr("Only https:// addresses are allowed.");
    case "bad-address": return qsTr("This isn't a web address Sofa can fetch.");
    case "downgrade": return qsTr("The server sent Sofa on to an address that isn't secure (http://).");
    case "blocked": return host ? qsTr("Blocked by Site filters (%1).").arg(host) : qsTr("Blocked by Site filters.");
    case "too-large": return qsTr("The file is too large.");
    case "timed-out": return qsTr("The server took too long to answer.");
    case "unreachable": return host ? qsTr("Couldn't reach %1: it wasn't found or didn't answer.").arg(host)
                                    : qsTr("The server wasn't found or didn't answer.");
    case "offline": return qsTr("There is no network connection.");
    case "not-found": return qsTr("There's nothing at this address.");
    case "forbidden": return qsTr("The server refused to give the file.");
    case "server-error": return qsTr("The server answered with an error.");
    case "secure": return qsTr("Couldn't make a secure connection to the server.");
    case "disk": return qsTr("The file couldn't be kept on this computer.");
    case "cancelled": return qsTr("Stopped because Sofa was closing.");
    case "no-rules": return qsTr("No rules found: this doesn't look like a filter list.");
    case "save": return qsTr("The list couldn't be saved on this computer.");
    case "already-added": return qsTr("This list is already added.");
    case "too-many": return qsTr("There are too many lists; remove one first.");
    case "no-address": return qsTr("This list has no address to download from.");
    case "no-such-list": return qsTr("This list is no longer there.");
    case "type-list": return qsTr("Type the address of a list, such as lists.example/ads.txt.");
    case "type-site-list": return qsTr("Type the address of a list, such as lists.example/sites.txt.");
    case "type-bookmarks": return qsTr("Type the address of a bookmarks file.");
    default: return qsTr("The file couldn't be fetched.");
    }
}

// Why a web app couldn't be added or removed; codes from app/src/webapps_object.rs.
function app(code) {
    switch (code) {
    case "": return "";
    case "not-a-page": return qsTr("Only a web page can become an app.");
    case "too-many": return qsTr("There are as many apps as Sofa keeps: remove one first.");
    case "no-such-app": return qsTr("There is no such app.");
    case "remove-disk": return qsTr("The app could not be removed: Sofa's data folder can't be written.");
    default: return qsTr("The app could not be added: Sofa's data folder can't be written.");
    }
}

// What a Site filters list is called on the screens: a category by its own words, a list the user added by its
// own name. `category` is the category's id from core/src/site_filters.rs, "" for a list the user added.
function siteList(category, name) {
    switch (category) {
    case "site-adult": return qsTr("Adult sites");
    case "site-gambling": return qsTr("Gambling");
    case "site-unsafe": return qsTr("Unsafe sites");
    case "site-drugs": return qsTr("Drugs");
    default: return name;
    }
}

// Why a DNS service didn't answer the test, as a few words in brackets; codes from core/src/dns.rs
// (NoAnswer::code). After "unreached" come the network's own words, already in the user's language.
function dnsReason(code) {
    const [word, rest] = split(code);
    switch (word) {
    case "unreached": return rest;
    case "no-address": return qsTr("no address");
    case "name": return qsTr("a name that can't be asked");
    case "short": return qsTr("a DNS message cut short");
    case "not-an-answer": return qsTr("not a DNS answer");
    case "truncated": return qsTr("a DNS answer cut short by the server");
    case "label": return qsTr("a badly formed DNS name");
    case "dns-error": return qsTr("DNS error %1").arg(rest);
    default: return code;
    }
}
