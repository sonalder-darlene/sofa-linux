// SPDX-License-Identifier: GPL-3.0-only
//
// The menu of a link or picture held on a page (OK held still on it, or a right click): open the link in a new tab
// or in another program, copy its address, download it; open the picture, download it, copy its address, or make it
// the start page's background. What is offered comes from LinkMenu (only what can be used: a page's own pictures,
// `data:` and `blob:`, can't be opened or copied).

import QtQuick
import QtWebEngine
import Sofa
import "texts.js" as Texts

Item {
    id: actions

    // The browser window: its tabs, notices, dialogs and the parental PIN.
    required property var main
    // The dialog the menu and the list of programs are asked in.
    required property var dialog

    // Whether a press on `link` and `image` (either may be "") has a menu.
    function offers(link, image) {
        return actionsFor(link, image).length > 0;
    }

    // What the menu offers. A web app's window has no start page to set a background on.
    function actionsFor(link, image) {
        return LinkMenu.actions(link, image).split(",").filter(id => id !== "" && !(main.appMode && id === "set_background"));
    }

    function ask(link, text, image) {
        const ids = actionsFor(link, image);
        if (ids.length === 0) {
            return;
        }
        const options = ids.map(id => ({ text: label(id), value: id }));
        // Kept from earlier versions of Sofa for Linux: a web link can be bookmarked from here (not in a web app's
        // window: bookmarks are the browser's).
        if (Session.isWebUrl(link) && !main.appMode) {
            options.push({ text: Library.isBookmarked(link) ? qsTr("Remove bookmark") : qsTr("Bookmark link"), value: "bookmark" });
        }
        const title = LinkMenu.title(link, image);
        dialog.ask(title !== "" ? title : qsTr("Image"), "", options, id => act(id, link, text, image));
    }

    function label(id) {
        switch (id) {
        // A web app's window has one page: the link opens in the browser.
        case "open_new_tab": return main.appMode ? qsTr("Open in Sofa") : qsTr("Open in new tab");
        case "open_elsewhere": return qsTr("Open in another app");
        case "copy_link": return qsTr("Copy link");
        case "download_link": return qsTr("Download link");
        case "open_image": return qsTr("Open image");
        case "download_image": return qsTr("Download image");
        case "copy_image": return qsTr("Copy image address");
        case "set_background": return qsTr("Set as start page background");
        }
        return id;
    }

    function act(id, link, text, image) {
        const view = main.currentView;
        switch (id) {
        case "open_new_tab":
            if (main.appMode) {
                WebApps.openInBrowser(link);
                main.notify(qsTr("Opened in Sofa"));
            } else {
                main.openInNewTab(link);
            }
            break;
        case "open_elsewhere": if (!siteFiltered(link, false)) Qt.callLater(() => openElsewhere(link)); break;
        case "copy_link": clipboard.put(link); main.notify(qsTr("Link copied")); break;
        // The engine saves what the menu was opened on.
        case "download_link": if (view && !siteFiltered(link, true)) view.triggerWebAction(WebEngineView.DownloadLinkToDisk); break;
        case "open_image": main.openInCurrent(image); break;
        case "download_image": if (view && !siteFiltered(image, true)) view.triggerWebAction(WebEngineView.DownloadImageToDisk); break;
        case "copy_image": clipboard.put(image); main.notify(qsTr("Image address copied")); break;
        case "set_background":
            main.withPin(qsTr("Change the start page background"), false,
                         () => setBackground(image, view ? view.url.toString() : ""));
            break;
        case "bookmark": {
            const name = text && text.trim() !== "" ? text.trim() : link;
            main.notify(Library.toggleBookmark(name, link) ? qsTr("Bookmarked") : qsTr("Bookmark removed"));
            break;
        }
        }
    }

    // Whether Site filters block `address`'s site; if so, says so. Nothing from such a site is downloaded (`download`)
    // or handed to another program.
    function siteFiltered(address, download) {
        const listed = SiteFilters.listed(address);
        if (listed === "") {
            return false;
        }
        const why = JSON.parse(listed);
        main.notify(download ? qsTr("%1 is on the %2 list in Site filters, so Sofa doesn't download from it.").arg(why.site).arg(Texts.siteList(why.category, why.list))
                             : qsTr("%1 is on the %2 list in Site filters, so Sofa doesn't open it in another app.").arg(why.site).arg(Texts.siteList(why.category, why.list)));
        return true;
    }

    // The other programs that open web addresses (Sofa left out); the one picked opens the link.
    function openElsewhere(link) {
        const programs = JSON.parse(LinkMenu.openers());
        if (programs.length === 0) {
            main.notify(qsTr("No other app on this computer can open it"));
            return;
        }
        dialog.ask(qsTr("Open in another app"), "", programs.map(p => ({ text: p.name, value: p.id })), id => {
            const why = LinkMenu.openIn(id, link);
            if (why !== "") {
                main.notify(why === "gone" ? qsTr("That app isn't installed any more.") : qsTr("The app could not be started."));
            }
        });
    }

    // The picture held becomes the start page's own picture: one picture of the page, read from it or fetched once,
    // never from a site the blockers stop.
    function setBackground(image, page) {
        main.notify(qsTr("Setting the start page background…"));
        pictureFetch.start(image, page);
    }

    Clipboard {
        id: clipboard
    }

    PictureFetch {
        id: pictureFetch
        onFetched: path => {
            const before = Session.value("home_background");
            // Set first: the start page reads both when the picture changes.
            Session.setValue("home_background", "image");
            const why = Backdrop.setPicture(path);
            release();
            if (why === "") {
                actions.main.notify(qsTr("Start page background set"));
            } else {
                Session.setValue("home_background", before);
                actions.main.notify(why === "large" ? qsTr("This picture is too large for a background")
                                                    : qsTr("This picture couldn't be read"));
            }
        }
        onFailed: why => actions.main.notify(why === "blocked" ? qsTr("This picture comes from a site the blockers stop")
                                             : why === "large" ? qsTr("This picture is too large for a background")
                                             : qsTr("This picture couldn't be read"))
    }
}
