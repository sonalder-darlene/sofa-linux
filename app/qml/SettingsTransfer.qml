// SPDX-License-Identifier: GPL-3.0-only
//
// Settings → Export settings and Import settings: the questions around `Backup`. Export asks for a password ("No
// password" is the way out, never the default) and saves the file into the Downloads folder. Import takes a file
// from the Downloads folder, a file dialog or a web address, asks for its password when it has one, says where it
// comes from, and only then changes anything: the settings become the file's (each through `Session`, as Settings
// sets it), and its lists, sites, tiles, bookmarks and web apps are added.

import QtQuick
import QtQuick.Dialogs
import Sofa
import "texts.js" as Texts

QtObject {
    id: transfer

    // The screen the dialogs show over; its `lastRow` gets the focus back when they close.
    required property Item host

    // Something to say in passing (a toast).
    signal say(string words)
    // Settings were restored: what shows them reads them again.
    signal restored()

    // What the "No password" button answers: nothing a keyboard types.
    readonly property string noPassword: "\u0001"
    readonly property int minPassword: 8
    readonly property int maxPassword: 1024

    function focusBack() {
        if (host.visible && !choice.visible && !text.visible) {
            host.lastRow.forceActiveFocus();
        }
    }

    // Export

    function exportSettings() {
        text.ask({
            title: qsTr("Export settings"),
            message: qsTr("Choose a password for the file. The file can only be imported with it, and Sofa can't find it again if it is forgotten. Your PIN, history and cookies are never in the file."),
            placeholder: qsTr("Password, at least %n characters", "", minPassword),
            saveText: qsTr("Export"),
            extraText: qsTr("No password"),
            extraValue: noPassword,
            visiblePassword: true,
            maxLength: maxPassword
        }, typed => {
            const password = typed === noPassword ? "" : typed;
            const problem = Backup.save(password);
            if (problem === "short") {
                return qsTr("The password needs at least %n characters.", "", minPassword);
            }
            if (password !== "") {
                transfer.say(qsTr("Encrypting…"));
            }
            return "";
        });
    }

    function saved(r) {
        if (r.error) {
            choice.tell(qsTr("Export settings"), qsTr("The settings file could not be written."));
            return;
        }
        const lines = [r.protected ? qsTr("Saved in %1 as %2, protected with your password.").arg(r.folder).arg(r.name)
                                   : qsTr("Saved in %1 as %2, without a password: anyone who has the file can read the sites and bookmarks in it.").arg(r.folder).arg(r.name)];
        if (r.picture) {
            lines.push(qsTr("The start page picture isn't in the file: the start page will use the theme's background."));
        }
        choice.tell(qsTr("Export settings"), lines.join("\n\n"));
    }

    // Import

    function importSettings() {
        const files = JSON.parse(Backup.files());
        const options = files.map(f => ({ text: f.name, detail: qsTr("In your Downloads folder"), value: f.path }));
        options.push({ text: qsTr("Choose a file…"), value: "" });
        options.push({ text: qsTr("From a web address"), value: "address" });
        choice.ask(qsTr("Import settings"), qsTr("From a file Sofa saved, on this computer or another one."), options,
                   path => path === "" ? fileDialog.open() : path === "address" ? Qt.callLater(askAddress) : open(path));
    }

    function askAddress() {
        text.ask({
            title: qsTr("From a web address"),
            message: qsTr("The address of a settings file that Sofa saved."),
            text: "https://",
            saveText: qsTr("Import"),
            address: true
        }, typed => {
            // Nothing typed (the field starts with "https://"): asked here, in words about settings files.
            const bare = typed.trim();
            if (bare === "" || bare === "https://") {
                return qsTr("Type the address of a settings file.");
            }
            const problem = fetcher.start(typed);
            if (problem === "") {
                transfer.say(qsTr("Getting the file…"));
                return "";
            }
            return problem === "type-bookmarks" ? qsTr("Type the address of a settings file.") : Texts.problem(problem);
        });
    }

    readonly property var refusals: ({
        large: qsTr("This file is too large to be a Sofa settings file."),
        notSettings: qsTr("This isn't a Sofa settings file. Choose a file saved with Export settings."),
        newer: qsTr("This file was saved by a newer version of Sofa. Update Sofa, then import it."),
        unreadable: qsTr("The file could not be read.")
    })

    function refuse(code) {
        choice.tell(qsTr("Import settings"), refusals[code] || refusals.notSettings);
    }

    function open(path) {
        const r = JSON.parse(Backup.open(path));
        if (r.error) {
            refuse(r.error);
        } else if (r.locked) {
            Qt.callLater(askPassword, false);
        } else {
            Qt.callLater(confirm, r);
        }
    }

    function askPassword(wrong) {
        text.ask({
            title: qsTr("Import settings"),
            message: wrong ? qsTr("Wrong password, or the file was changed after it was saved. Try again.")
                           : qsTr("This file is protected with a password."),
            placeholder: qsTr("Password"),
            saveText: qsTr("Import"),
            visiblePassword: true,
            maxLength: maxPassword
        }, typed => {
            transfer.say(qsTr("Opening the file…"));
            Backup.unlock(typed);
            return "";
        });
    }

    function unlocked(r) {
        if (r.error === "wrongPassword") {
            askPassword(true);
        } else if (r.error) {
            refuse(r.error);
        } else {
            confirm(r);
        }
    }

    function confirm(r) {
        const from = [];
        //: %1 is the version that saved the file, as written in it, such as "0.1.0 for Linux"
        if (r.app) from.push(qsTr("From Sofa %1").arg(r.app));
        //: After "From Sofa 0.1.0, ": %1 is the date the file was saved
        if (r.saved > 0) from.push(qsTr("saved %1").arg(new Date(r.saved).toLocaleDateString(Qt.locale(), Locale.ShortFormat)));
        const message = [from.join(", "),
                         qsTr("Your settings become the file's. Its filter lists, allowed sites, Quick access, bookmarks and web apps are added to yours; nothing is removed. Your PIN, history and cookies stay as they are.")]
            .filter(line => line !== "").join("\n\n");
        choice.ask(qsTr("Import settings"), message, [
            { text: qsTr("Import"), value: true },
            { text: qsTr("Cancel"), value: false }
        ], yes => yes ? apply() : Backup.forget(), 0);
    }

    // The page switches the web engine is told about when they change (as Settings does).
    readonly property var switches: ["cookies", "block_3p_cookies", "send_gpc", "javascript", "autoplay"]

    function apply() {
        const r = JSON.parse(Backup.restore());
        if (r.error) {
            refuse(r.error);
            return;
        }
        for (const [key, value] of r.settings) {
            Session.setValue(key, value);
            if (switches.includes(key)) {
                Switches.switched(key, value === "true");
            }
        }
        Library.keepHistoryFor(Number(Session.value("history_days")));
        Dns.apply(Session.value("dns_main"), Session.value("dns_fallback"), Session.value("dns_strict") === "true");
        if (r.keysToPage) {
            PointerSites.reload();
        }
        transfer.restored();
        const lines = [qsTr("Settings imported.")];
        if (r.bookmarks > 0) lines.push(qsTr("Added %n bookmark(s).", "", r.bookmarks));
        if (r.tiles > 0) lines.push(qsTr("Added %n site(s) to Quick access.", "", r.tiles));
        if (r.apps > 0) lines.push(qsTr("Added %n web app(s).", "", r.apps));
        if (r.leftOut > 0) lines.push(qsTr("%n settings were left out: this computer or this version of Sofa can't use them.", "", r.leftOut));
        if (r.listsOn) lines.push(qsTr("Filter lists that are now on download in the background."));
        choice.tell(qsTr("Import settings"), lines.join(" "));
    }

    readonly property Connections backupAnswers: Connections {
        target: Backup
        function onSaved(result) {
            if (transfer.host.visible) {
                transfer.saved(JSON.parse(result));
            }
        }
        function onUnlocked(result) {
            if (transfer.host.visible) {
                transfer.unlocked(JSON.parse(result));
            } else {
                Backup.forget();
            }
        }
    }

    // An opened file is held only while its question is on screen: Back on a question, or leaving Settings, lets go
    // of it, so the settings read from a protected file don't stay in memory until the next import.
    readonly property Connections hostShown: Connections {
        target: transfer.host
        function onVisibleChanged() {
            if (!transfer.host.visible) {
                Backup.forget();
            }
        }
    }

    readonly property ChoiceDialog choice: ChoiceDialog {
        parent: transfer.host
        onClosed: Qt.callLater(transfer.focusBack)
        onCancelled: Backup.forget()
    }

    readonly property TextDialog text: TextDialog {
        parent: transfer.host
        onClosed: Qt.callLater(transfer.focusBack)
        onCancelled: Backup.forget()
    }

    readonly property FileDialog fileDialog: FileDialog {
        title: qsTr("Import settings")
        nameFilters: [qsTr("Sofa settings files (*.json)")]
        onAccepted: transfer.open(selectedFile.toString())
    }

    readonly property BookmarkFetch fetcher: BookmarkFetch {
        // Told only while Settings is still the screen in front, like any answer to a question asked there.
        onFetched: path => {
            if (transfer.host.visible) {
                transfer.open(path);
            }
            release();
        }
        onFailed: (why, tooLarge) => {
            if (transfer.host.visible) {
                choice.tell(qsTr("Import settings"), tooLarge ? transfer.refusals.large : qsTr("Couldn't get the file. %1").arg(Texts.problem(why)));
            }
        }
    }
}
