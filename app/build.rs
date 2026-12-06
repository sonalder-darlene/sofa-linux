//! Builds the QML module `Sofa`, the Rust ↔ C++ bridges and the thin C++ layer, and links Qt.

use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    // The app ID lives in one file at the top of the repository (see README, "App ID").
    println!("cargo::rerun-if-changed=../APP_ID");
    println!("cargo::rerun-if-env-changed=SOFA_APP_ID");
    let app_id = std::env::var("SOFA_APP_ID")
        .ok()
        .or_else(|| std::fs::read_to_string("../APP_ID").ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .expect("the app ID: set SOFA_APP_ID or keep the APP_ID file at the top of the repository");
    println!("cargo::rustc-env=SOFA_APP_ID={app_id}");

    let qml = [
        "qml/Main.qml",
        "qml/AdQuestions.qml",
        "qml/ArrangeEditor.qml",
        "qml/BackgroundLook.qml",
        "qml/BackgroundPage.qml",
        "qml/MenuButtonsPage.qml",
        "qml/SettingsPages.qml",
        "qml/SettingsRow.qml",
        "qml/StartBackground.qml",
        "qml/StartLayoutPage.qml",
        "qml/SupportPage.qml",
        "qml/Check.qml",
        "qml/DnsScreen.qml",
        "qml/DownloadList.qml",
        "qml/DownloadsScreen.qml",
        "qml/BookmarksScreen.qml",
        "qml/BrowseMenu.qml",
        "qml/ChoiceDialog.qml",
        "qml/Clipboard.qml",
        "qml/FilterListWatch.qml",
        "qml/FindBar.qml",
        "qml/FilterListsScreen.qml",
        "qml/HistoryScreen.qml",
        "qml/KeyboardShortcuts.qml",
        "qml/LinkActions.qml",
        "qml/ListRow.qml",
        "qml/LoadingBar.qml",
        "qml/LongTextDialog.qml",
        "qml/PageSwitches.qml",
        "qml/PageView.qml",
        "qml/PlayIn.qml",
        "qml/PinPad.qml",
        "qml/Pointer.qml",
        "qml/ScrollSign.qml",
        "qml/SearchScreen.qml",
        "qml/SettingsScreen.qml",
        "qml/SettingsTransfer.qml",
        "qml/SiteBlock.qml",
        "qml/SiteFiltersScreen.qml",
        "qml/SetupScreen.qml",
        "qml/SiteCard.qml",
        "qml/SiteIcon.qml",
        "qml/StartPage.qml",
        "qml/TextDialog.qml",
        "qml/VideoBar.qml",
        "qml/VideoInfo.qml",
        "qml/VideoLayer.qml",
        "qml/Watch.qml",
        "qml/WindowCatcher.qml",
        "qml/words.js",
    ];
    CxxQtBuilder::new_qml_module(QmlModule::new("Sofa").qml_files(qml).depend("QtQuick"))
        .files([
            "src/arrange_object.rs",
            "src/backdrop_object.rs",
            "src/core_object.rs",
            "src/shell.rs",
            "src/library_object.rs",
            "src/link_menu_object.rs",
            "src/lock_object.rs",
            "src/players_object.rs",
            "src/pointer_object.rs",
            "src/resume_object.rs",
            "src/downloads_object.rs",
            "src/session_object.rs",
            "src/popup_object.rs",
            "src/dns_object.rs",
            "src/other_apps_object.rs",
            "src/page_rules_object.rs",
            "src/fetch.rs",
            "src/filters_object.rs",
            "src/site_filters_object.rs",
            "src/bookmark_fetch_object.rs",
            "src/video_object.rs",
            "src/webapps_object.rs",
            "src/backup_object.rs",
        ])
        .cpp_file("cpp/sofa/host.h")
        .cpp_file("cpp/sofa/host.cpp")
        .cpp_file("cpp/sofa/awake.h")
        .cpp_file("cpp/sofa/awake.cpp")
        .qrc("resources.qrc")
        .include_dir("cpp")
        .cpp_file("cpp/sofa/shell.cpp")
        .cpp_file("cpp/sofa/dns.h")
        .cpp_file("cpp/sofa/dns.cpp")
        .cpp_file("cpp/sofa/page_rules.h")
        .cpp_file("cpp/sofa/page_rules.cpp")
        .cpp_file("cpp/sofa/picture.cpp")
        .cpp_file("cpp/sofa/pinhash.cpp")
        .cpp_file("cpp/sofa/fetcher.cpp")
        .cpp_file("cpp/sofa/standin.cpp")
        .cpp_file("cpp/sofa/backupcrypto.cpp")
        .qt_module("Quick")
        .qt_module("WebEngineCore")
        .qt_module("WebEngineQuick")
        .qt_module("DBus")
        // For Custom DNS's own questions and the PIN's hash (QPasswordDigestor).
        .qt_module("Network")
        .build();
    // The settings backup's password protection (PBKDF2 and AES-GCM), from the system's crypto library.
    println!("cargo::rustc-link-lib=crypto");
}
