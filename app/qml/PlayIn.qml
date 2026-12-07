// SPDX-License-Identifier: GPL-3.0-only
//
// "Play in…": hands the page's main video to another video player on the computer (mpv, Haruna, VLC, Kodi), and
// pauses it here. The first time it asks which player; that one is remembered (Settings → Play in… changes it,
// or asks every time). Only a video with a web address of its own can go; when it can't, a notice says why.

import QtQuick
import QtWebEngine
import Sofa
import "texts.js" as Texts

Item {
    id: playIn

    // The browser window.
    required property var main
    // The frames are being asked: a second press waits.
    property bool busy: false
    // The dialog that asks which player is open.
    readonly property bool asking: chooser.visible

    // `bySelf`: videos go by themselves ("Always play in another app"): a protected video stays without a word.
    function start(bySelf) {
        const view = main.currentView;
        if (!view || busy || asking) {
            return;
        }
        const script = view.video.call("source", NaN, "", "");
        if (script === "") {
            return;
        }
        busy = true;
        const answers = [];
        let waiting = 0;
        const ask = frame => {
            waiting++;
            frame.runJavaScript(script, WebEngineScript.ApplicationWorld, answer => {
                if (typeof answer === "string" && answer !== "") {
                    answers.push(answer);
                }
                if (--waiting === 0) {
                    busy = false;
                    if (view && main.currentView === view) {
                        found(view, answers.join("\n"), bySelf);
                    }
                }
            });
            for (const child of frame.children) {
                ask(child);
            }
        };
        ask(view.mainFrame);
    }

    function words(refusal) {
        switch (refusal) {
        case "no_video": return qsTr("No video found on this page.");
        case "in_page": return qsTr("This video can't be sent to another player.");
        case "protected": return qsTr("This video is protected: it can only play here, in the site's own player.");
        case "gone": return qsTr("That player isn't installed any more. Choose another one.");
        default: return qsTr("The player could not be started.");
        }
    }

    function found(view, answers, bySelf) {
        const refusal = Players.refusal(answers);
        if (refusal !== "") {
            if (!(bySelf && refusal === "protected")) {
                main.notify(words(refusal));
            }
            return;
        }
        // Site filters: a video from a blocked site, or led there by a redirect or its playlist, stays here.
        const blocked = SiteFilters.checkVideo(answers, view.url.toString());
        if (blocked === "wait") {
            busy = true;
            checking = { view: view, answers: answers, bySelf: bySelf };
            return;
        }
        if (blocked !== "") {
            tellBlocked(JSON.parse(blocked));
            return;
        }
        choose(view, answers);
    }

    // The video being checked against Site filters: {view, answers, bySelf}.
    property var checking: null

    function tellBlocked(why) {
        main.notify(qsTr("This video comes from %1, which is on the %2 list in Site filters.").arg(why.site).arg(Texts.siteList(why.category, why.list)));
    }

    Connections {
        target: SiteFilters
        function onVideoChecked(answers, blocked) {
            const asked = playIn.checking;
            if (!asked || asked.answers !== answers) {
                return;
            }
            playIn.checking = null;
            playIn.busy = false;
            if (blocked !== "") {
                playIn.tellBlocked(JSON.parse(blocked));
            } else if (playIn.main.currentView === asked.view) {
                playIn.choose(asked.view, answers);
            }
        }
    }

    function choose(view, answers) {
        const players = JSON.parse(Players.installed());
        if (players.length === 0) {
            main.notify(qsTr("No other video player is installed."));
            return;
        }
        const remembered = Session.value("video_player");
        if (remembered !== "" && remembered !== "ask") {
            if (players.some(p => p.id === remembered)) {
                open(view, remembered, answers);
                return;
            }
            Session.setValue("video_player", "");
            main.notify(words("gone"));
        }
        chooser.ask(qsTr("Play in…"), "", players.map(p => ({ text: p.name, value: p.id })), id => {
            if (Session.value("video_player") !== "ask") {
                Session.setValue("video_player", id);
            }
            open(view, id, answers);
        }, 0);
    }

    function open(view, id, answers) {
        const failure = Players.open(id, answers);
        if (failure !== "") {
            main.notify(words(failure));
        } else if (view) {
            view.videoCommand("pause", NaN, "");
        }
    }

    ChoiceDialog {
        id: chooser
        onClosed: if (playIn.main.screen === "page" && playIn.main.currentView) playIn.main.currentView.forceActiveFocus()
    }
}
