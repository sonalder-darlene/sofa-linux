// SPDX-License-Identifier: GPL-3.0-only
//
// The block screen of Site filters: the site and the list that blocks it. "Go back" (in focus) and Back leave it:
// a page already shown stays as it was, and a tab with no page of its own goes back to the start page. "Allow this
// site" asks for the parental PIN, then lets the site through from now on (Settings → Site filters → Allowed sites
// takes it back), or in private browsing until it ends, and opens it.

import QtQuick
import Sofa
import "texts.js" as Texts

Item {
    id: block

    // The browser window.
    required property var main
    readonly property bool shown: dialog.visible

    // The tab whose page asked for the blocked address, and that address.
    property var view: null
    property string url: ""
    property var why: null
    // The PIN is being asked for "Allow this site": the pad has the keys.
    property bool pinAsked: false
    // "Allow this site" was chosen: asked once the block screen has closed, so that its focus going back doesn't take
    // the keys from the PIN pad.
    property bool allowChosen: false

    // `view` was asked to open `url`, which Site filters block (`why`: {site, host, list}).
    function show(view, url, why) {
        block.view = view;
        block.url = url;
        block.why = why;
        if (main.screen === "page" && main.currentView === view) {
            main.closeMenu();
        }
        dialog.ask(qsTr("Sofa blocked this site"),
                   qsTr("%1 is on the %2 list in Site filters.").arg(why.site).arg(Texts.siteList(why.category, why.list)),
                   [{ text: qsTr("Go back"), value: "back" }, { text: qsTr("Allow this site"), value: "allow" }],
                   answer => {
            if (answer === "allow") {
                allowChosen = true;
            } else {
                leave();
            }
        }, 0);
    }

    // Another tab or address came into sight in front of it: the block screen goes without leaving.
    function dismiss() {
        allowChosen = false;
        if (dialog.visible) {
            dialog.choiceHandler = null;
            view = null;
            dialog.close();
        }
    }

    function leave() {
        const v = view;
        view = null;
        if (!v) {
            return;
        }
        const shown = v.url.toString();
        const tab = main.tabs[v.tabId];
        if (Session.isWebUrl(shown) && shown !== url) {
            // The page before is still there; the tab keeps its address.
            if (tab && tab.url !== shown) {
                tab.url = shown;
                main.revision++;
            }
            if (main.screen === "page" && main.currentView === v) {
                v.forceActiveFocus();
            }
            return;
        }
        if (v.canGoBack) {
            v.goBack();
            return;
        }
        // A web app's window whose own site is blocked has nothing to go back to: the app closes.
        if (main.appMode) {
            main.quit();
            return;
        }
        // A tab with no page of its own: the start page.
        if (tab) {
            tab.url = "";
            main.revision++;
        }
        if (main.currentView === v) {
            main.showStart();
        }
    }

    function allow() {
        const v = view;
        const target = url;
        const blocked = why;
        pinAsked = true;
        main.withPin(qsTr("Allow this site"), false, () => {
            pinAsked = false;
            view = null;
            const isPrivate = main.privateMode;
            const site = SiteFilters.allow(target, isPrivate) || blocked.site;
            main.notify(isPrivate ? qsTr("%1 allowed until you leave private browsing").arg(site)
                                  : qsTr("%1 allowed").arg(site));
            if (v && main.currentView === v) {
                main.openInCurrent(target);
            } else if (v) {
                v.url = target;
            }
        }, () => {
            pinAsked = false;
            // Not entered: back to the block screen, with Go back in focus.
            show(v, target, blocked);
        });
    }

    ChoiceDialog {
        id: dialog
        onCancelled: block.leave()
        onClosed: Qt.callLater(() => {
            if (block.allowChosen) {
                block.allowChosen = false;
                block.allow();
                return;
            }
            if (dialog.visible || block.main.dialogOpen || block.pinAsked) {
                return;
            }
            if (block.main.screen === "page" && block.main.currentView) {
                block.main.currentView.forceActiveFocus();
            }
        })
    }
}
