// SPDX-License-Identifier: GPL-3.0-only
//
// Settings → DNS: which DNS services look site names up. The page lists the main and the fallback choice, "Never
// use this computer's DNS" and Test; picking either choice opens the list of services, ranked in four privacy tiers,
// with an address typed in at the end. It also carries Custom DNS's questions to the network and back, and says when
// the chosen services stop answering.

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.bigscreen.ui as BigscreenUI
import Sofa
import "texts.js" as Texts

BigscreenUI.Page {
    id: screen

    // What sends a DNS question over HTTPS: ask(token, address, queryHex), then answered(token, error, answerHex, ms).
    required property QtObject client
    // Whether Sofa's window can be seen: nothing is said to an empty room.
    property bool windowShown: true
    // "" for the page itself, "main" or "fallback" while that choice is being picked.
    property string picking: ""
    // The rows on screen: {kind: "note" | "heading" | "row" | "switch", title, detail, trailing, color, checked, act}.
    property var rows: []
    // The saved choices, read again each time the rows are listed.
    property string main: ""
    property string fallback: ""
    property bool strict: false

    signal back()
    // Something to tell the user in a short notice.
    signal notice(string text)

    // What each variant of a service blocks.
    readonly property var variantWords: ({
        unfiltered: qsTr("Unfiltered"),
        unfiltered_court: qsTr("Unfiltered, except sites blocked by court order"),
        blocks_malware: qsTr("Blocks malware and phishing"),
        blocks_phishing: qsTr("Blocks phishing"),
        blocks_ads: qsTr("Blocks ads and trackers"),
        blocks_ads_malware: qsTr("Blocks ads, trackers and malware"),
        blocks_malware_adult: qsTr("Blocks malware and adult sites"),
        blocks_adult: qsTr("Blocks adult sites"),
        blocks_family: qsTr("Blocks adult sites, gambling, ads and malware"),
        blocks_family_safesearch: qsTr("Blocks adult sites, gambling, ads and malware; forces SafeSearch"),
        blocks_family_cleanbrowsing: qsTr("Blocks adult sites, proxies, VPNs and malware; forces SafeSearch")
    })
    // Who runs each service and what it keeps.
    readonly property var aboutWords: ({
        quad9: qsTr("Swiss non-profit; doesn't record IP addresses"),
        uncensoreddns: qsTr("Run by one person in Denmark; logs nothing"),
        digitalegesellschaft: qsTr("Swiss digital-rights non-profit; stores no lookups"),
        hagezi: qsTr("Run by one person in Germany; no query logs"),
        dnsforge: qsTr("adminForge, Germany; no query logs"),
        cloudflare: qsTr("Cloudflare, USA; logs deleted within 25 hours"),
        dnssb: qsTr("xTom, Germany; no query logs"),
        adguard: qsTr("AdGuard, Cyprus; names kept 24 hours, not linked to you"),
        cleanbrowsing: qsTr("CleanBrowsing, USA; no IP addresses logged"),
        bancuh: qsTr("Operator not named; your lookups kept 10 minutes"),
        tiarap: qsTr("Operator not named; says it keeps no logs"),
        controld: qsTr("Control D, Canada; no query logs on free DNS"),
        google: qsTr("Google, USA; full logs for 1 to 2 days, samples kept"),
        dns4eu: qsTr("Whalebone, Czech Republic; logs kept 6 months under a pseudonym"),
        opendns: qsTr("Cisco, USA; no privacy policy of its own for DNS"),
        dnsforfamily: qsTr("Operator not named; logs IP addresses, forwards lookups to Google")
    })
    readonly property var tierWords: ({
        "private": qsTr("Private"),
        trade_offs: qsTr("Private with trade-offs"),
        limited: qsTr("Limited privacy"),
        utility: qsTr("Utility-first")
    })

    // The name Settings shows for the main choice.
    function valueText() {
        return nameOf(Session.value("dns_main")) || qsTr("System DNS");
    }

    // A choice's short name: the service, or the typed address's host; "" for the system's DNS.
    function nameOf(choice) {
        return choice === "" ? "" : JSON.parse(Dns.describe(choice)).name;
    }

    // What a choice does and its privacy tier; for an address typed in, that its lookups are encrypted.
    function detailOf(choice) {
        const d = JSON.parse(Dns.describe(choice));
        return d.kind === "provider" ? qsTr("%1 · %2").arg(variantWords[d.variant]).arg(tierWords[d.tier])
             : d.kind === "custom" ? qsTr("%1 · %2").arg(qsTr("Custom address")).arg(qsTr("Encrypted (DNS over HTTPS)"))
                                   : "";
    }

    // Shows the page, its first row in focus.
    function start() {
        picking = "";
        build(-1);
    }

    // Lists the page's rows (or the choices of `picking`) and puts the row at `index` in focus; -1: the first row
    // of the page, or the current choice of the list.
    function build(index) {
        main = Session.value("dns_main");
        fallback = Session.value("dns_fallback");
        strict = Session.value("dns_strict") === "true";
        const list = picking === "" ? pageRows() : pickRows();
        rows = list;
        let at = index;
        if (at < 0 || at >= list.length || !isRow(list[at])) {
            at = list.findIndex(r => isRow(r) && r.current === true);
        }
        if (at < 0) {
            at = list.findIndex(isRow);
        }
        view.currentIndex = at;
        // The lines above the first row stay in sight with it.
        if (at === list.findIndex(isRow)) {
            view.positionViewAtBeginning();
        } else {
            view.positionViewAtIndex(at, picking === "" ? ListView.Contain : ListView.Center);
        }
        view.forceActiveFocus();
    }

    function isRow(entry) {
        return entry.kind === "row" || entry.kind === "switch";
    }

    function pageRows() {
        const list = [
            { kind: "note", title: qsTr("DNS turns a site's name into the address Sofa connects to. Sofa uses this computer's own DNS unless you choose a service here. The services listed use DNS over HTTPS: lookups are encrypted, so the network can't read or change them, but the service you choose sees the name of every site Sofa opens. An address you type in must use DNS over HTTPS too; DNS over TLS and plain DNS are set in this computer's network settings, for every app. Covers pages, video and downloads.") },
            { kind: "row", title: qsTr("Main DNS"), detail: detailOf(main) || qsTr("This computer's own DNS (default)"),
              trailing: valueText(), act: "main" }
        ];
        if (main === "") {
            return list;
        }
        list.push({ kind: "row", title: qsTr("Fallback DNS"),
                    detail: detailOf(fallback) || qsTr("Used when the main DNS doesn't answer"),
                    trailing: nameOf(fallback) || qsTr("None"), act: "fallback" });
        list.push({ kind: "switch", title: qsTr("Never use this computer's DNS"),
                    detail: qsTr("When no DNS chosen here answers, sites stop loading instead of being looked up by this computer's own DNS"),
                    checked: strict, act: "strict" });
        list.push({ kind: "row", title: qsTr("Test"), detail: qsTr("Looks up example.com with each DNS chosen here"),
                    trailing: "", act: "test" });
        list.push({ kind: "note", title: strict
            ? qsTr("If no DNS chosen here answers, sites don't load until one does, and Sofa tells you. Names on your home network (such as nas.lan) then don't load either, except those ending in .local. The address of the DNS service itself is looked up by this computer's DNS.")
            : qsTr("If no DNS chosen here answers, Sofa uses this computer's own DNS so pages keep loading, and tells you: that DNS then sees the site names too. Pages on your home network (such as printer.local or nas.lan) always use this computer's DNS, for everything they load. The address of the DNS service itself is looked up by this computer's DNS too.") });
        if (Dns.proxyInUse()) {
            list.push({ kind: "note", strong: true,
                        title: qsTr("Sofa reaches the web through a proxy, which looks sites up itself, so the DNS chosen here isn't used.") });
        }
        return list;
    }

    // Every choice for one slot: the system's DNS (or none), the four tiers in rank order, then a custom address.
    function pickRows() {
        const forFallback = picking === "fallback";
        const current = forFallback ? fallback : main;
        const list = [
            { kind: "note", title: qsTr("Ranked from most to least private, from each service's own privacy policy. Services that block sites stop them loading on top of Sofa's own blocking.") },
            forFallback
                ? { kind: "row", title: qsTr("None"),
                    detail: strict ? qsTr("When the main DNS doesn't answer, sites don't load")
                                   : qsTr("When the main DNS doesn't answer, this computer's own DNS is used"),
                    act: "choose", value: "", current: current === "" }
                : { kind: "row", title: qsTr("System DNS"), detail: qsTr("This computer's own DNS (default)"),
                    act: "choose", value: "", current: current === "" }
        ];
        let tier = "";
        for (const p of JSON.parse(Dns.providers())) {
            if (p.tier !== tier) {
                tier = p.tier;
                list.push({ kind: "heading", title: qsTr("● %1").arg(tierWords[p.tier]), color: p.color });
            }
            list.push({ kind: "row", title: p.name, detail: qsTr("%1 · %2").arg(variantWords[p.variant]).arg(aboutWords[p.about]),
                        act: "choose", value: p.id, current: p.id === current });
        }
        const custom = JSON.parse(Dns.describe(current));
        const typed = custom.kind === "custom";
        list.push({ kind: "heading", title: qsTr("Custom address"), color: "" });
        list.push({ kind: "row", title: qsTr("Custom address"),
                    detail: typed ? qsTr("%1 · %2").arg(custom.address).arg(qsTr("Encrypted (DNS over HTTPS)"))
                                  : qsTr("DNS over HTTPS, by its address"),
                    act: "custom", value: typed ? custom.address : "", current: typed });
        return list;
    }

    function act(entry, index) {
        switch (entry.act) {
        case "main":
        case "fallback":
            picking = entry.act;
            build(-1);
            break;
        case "strict":
            Session.setValue("dns_strict", strict ? "false" : "true");
            apply();
            build(index);
            break;
        case "test":
            test();
            break;
        case "choose":
            choose(entry.value);
            break;
        case "custom":
            enterAddress(entry.value);
            break;
        }
    }

    // Hands the saved choice to the web engine.
    function apply() {
        if (!Dns.apply(Session.value("dns_main"), Session.value("dns_fallback"), Session.value("dns_strict") === "true")) {
            screen.notice(qsTr("The web engine can't use that DNS: this computer's own DNS stays in use"));
        }
    }

    // Saves the choice being picked and applies it at once; the system's DNS as main also clears the fallback.
    function choose(value) {
        const forFallback = picking === "fallback";
        if (forFallback) {
            Session.setValue("dns_fallback", value);
        } else {
            Session.setValue("dns_main", value);
            if (value === "") {
                Session.setValue("dns_fallback", "");
            }
        }
        apply();
        picking = "";
        build(forFallback ? 2 : 1);
    }

    function enterAddress(current) {
        text.ask({
            title: qsTr("Custom address"),
            message: qsTr("The service's DNS over HTTPS address, such as https://dns.example/dns-query."),
            text: current !== "" ? current : "https://",
            address: true
        }, typed => {
            const address = Dns.typed(typed);
            if (address === "") {
                return qsTr("Sofa can't use that address: it must be a DNS over HTTPS address, starting with https://");
            }
            Qt.callLater(() => screen.choose(address));
            return "";
        });
    }

    // Looks one name up with the main and the fallback DNS, each on its own, and shows how each did.
    function test() {
        choice.tell(qsTr("Test"), qsTr("Testing…"));
        Dns.test();
    }

    function pageBack() {
        if (picking !== "") {
            const row = picking === "fallback" ? 2 : 1;
            picking = "";
            build(row);
        } else {
            screen.back();
        }
    }

    Connections {
        target: Dns
        function onAsk(token, address, query) {
            screen.client.ask(token, address, query);
        }
        function onTested(results) {
            if (!choice.visible) {
                return;
            }
            choice.message = JSON.parse(results).map(r => {
                const label = r.kind === "provider" ? qsTr("%1 · %2").arg(r.name).arg(screen.variantWords[r.variant]) : r.name;
                return qsTr("%1: %2").arg(label).arg(r.ok ? qsTr("answered in %1 ms").arg(r.ms)
                                                          : qsTr("didn't answer (%1)").arg(Texts.dnsReason(r.reason)));
            }).join("\n");
        }
        function onUnreachable(strict) {
            screen.notice(strict ? qsTr("Custom DNS isn't answering: sites won't load until it does")
                                 : qsTr("Custom DNS isn't answering: Sofa is using this computer's own DNS for now"));
        }
    }

    Connections {
        target: screen.client
        function onAnswered(token, error, answer, ms) {
            Dns.answer(token, error, answer, ms, screen.windowShown);
        }
        function onNetworkChanged() {
            Dns.networkChanged();
        }
    }

    background: BigscreenUI.AmbientBackground {}

    BigscreenUI.BackHandler.enabled: visible
    BigscreenUI.BackHandler.onActivated: screen.pageBack()

    ColumnLayout {
        anchors.fill: parent
        anchors.leftMargin: screen.contentMargins.left
        anchors.rightMargin: screen.contentMargins.right
        anchors.topMargin: screen.contentMargins.top
        spacing: Kirigami.Units.gridUnit

        BigscreenUI.Label {
            Layout.fillWidth: true
            text: screen.picking === "main" ? qsTr("Main DNS") : screen.picking === "fallback" ? qsTr("Fallback DNS") : qsTr("DNS")
            type: BigscreenUI.Label.Title
            Accessible.role: Accessible.Heading
        }

        ListView {
            id: view
            Layout.fillWidth: true
            Layout.fillHeight: true
            // The focused row's outline needs a little room at the sides.
            Layout.leftMargin: -Kirigami.Units.smallSpacing
            Layout.rightMargin: -Kirigami.Units.smallSpacing
            model: screen.rows
            clip: true
            spacing: Kirigami.Units.smallSpacing
            boundsBehavior: Flickable.StopAtBounds
            highlightRangeMode: ListView.ApplyRange
            preferredHighlightBegin: Kirigami.Units.gridUnit * 3
            preferredHighlightEnd: height - Kirigami.Units.gridUnit * 3
            highlightMoveDuration: 0
            bottomMargin: screen.contentMargins.bottom
            Accessible.role: Accessible.List
            Accessible.name: qsTr("DNS")

            // Up and Down step over the lines that are only text; at either end the text past the last row scrolls
            // into sight.
            Keys.onUpPressed: move(-1)
            Keys.onDownPressed: move(1)
            function move(delta) {
                let i = currentIndex + delta;
                while (i >= 0 && i < count && !screen.isRow(screen.rows[i])) {
                    i += delta;
                }
                if (i >= 0 && i < count) {
                    currentIndex = i;
                } else if (delta < 0) {
                    positionViewAtBeginning();
                } else {
                    positionViewAtEnd();
                }
            }

            delegate: FocusScope {
                id: entry

                required property var modelData
                required property int index
                readonly property bool isSwitch: modelData.kind === "switch"
                readonly property bool isText: modelData.kind === "note" || modelData.kind === "heading"

                width: ListView.view.width
                implicitHeight: isText ? line.implicitHeight : isSwitch ? toggle.implicitHeight : row.implicitHeight
                focus: ListView.isCurrentItem

                BigscreenUI.Label {
                    id: line
                    visible: entry.isText
                    width: parent.width
                    text: entry.modelData.title
                    wrapMode: Text.Wrap
                    type: entry.modelData.kind === "heading" ? BigscreenUI.Label.Heading : BigscreenUI.Label.Body
                    color: entry.modelData.kind === "heading" && entry.modelData.color
                           ? entry.modelData.color
                           : entry.modelData.strong === true ? Kirigami.Theme.textColor : Kirigami.Theme.disabledTextColor
                    topPadding: entry.modelData.kind === "heading" ? Kirigami.Units.gridUnit : Kirigami.Units.smallSpacing
                    bottomPadding: Kirigami.Units.smallSpacing
                    leftPadding: Kirigami.Units.smallSpacing
                    rightPadding: Kirigami.Units.smallSpacing
                    Accessible.role: entry.modelData.kind === "heading" ? Accessible.Heading : Accessible.StaticText
                }

                ListRow {
                    id: row
                    visible: entry.modelData.kind === "row"
                    width: parent.width
                    focus: visible
                    showIcon: false
                    title: entry.modelData.title
                    detail: entry.modelData.detail || ""
                    // The choice in use carries a check mark.
                    trailingText: entry.modelData.current === true ? "✓" : (entry.modelData.trailing || "")
                    Accessible.name: (entry.modelData.current === true ? qsTr("Chosen: ") : "") + title
                                     + (detail !== "" ? ", " + detail : "")
                    descriptionItem.wrapMode: Text.Wrap
                    descriptionItem.maximumLineCount: 3
                    descriptionItem.elide: Text.ElideRight
                    onActivated: screen.act(entry.modelData, entry.index)
                }

                BigscreenUI.SwitchDelegate {
                    id: toggle
                    visible: entry.isSwitch
                    width: parent.width
                    focus: visible
                    text: entry.modelData.title
                    description: entry.modelData.detail || ""
                    checked: entry.modelData.checked === true
                    onToggled: screen.act(entry.modelData, entry.index)
                }
            }
        }
    }

    ChoiceDialog {
        id: choice
        onClosed: if (screen.visible && !text.visible) view.forceActiveFocus()
    }

    TextDialog {
        id: text
        onClosed: if (screen.visible && !choice.visible) view.forceActiveFocus()
    }
}
