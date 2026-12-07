//! Builds the QML module `Sofa`, the Rust ↔ C++ bridges and the thin C++ layer, and links Qt.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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
        "qml/texts.js",
    ];
    let builder = CxxQtBuilder::new_qml_module(QmlModule::new("Sofa").qml_files(qml).depend("QtQuick"))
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
        .cpp_file("cpp/sofa/translations.h")
        .cpp_file("cpp/sofa/translations.cpp")
        .qrc("resources.qrc")
        .qrc(translations())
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
        .qt_module("Network");
    // The settings backup's password protection (PBKDF2 and AES-GCM), from the system's crypto library: its headers
    // and the library itself from the folders CMake found them in (SOFA_OPENSSL_INCLUDE_DIR, SOFA_LIBCRYPTO_DIR),
    // else from the compiler's and the linker's own search paths.
    println!("cargo::rerun-if-env-changed=SOFA_OPENSSL_INCLUDE_DIR");
    // A plain search path for the compiler: `include_dir` would copy the whole folder (often /usr/include) into the
    // crate's exported headers.
    let builder = match env::var_os("SOFA_OPENSSL_INCLUDE_DIR").filter(|d| !d.is_empty()) {
        // SAFETY: `cc_builder` is unsafe only because the closure could change any of the build's settings; this
        // one adds a single include folder and leaves the rest as cxx-qt set it.
        Some(dir) => unsafe {
            builder.cc_builder(|cc| {
                cc.include(&dir);
            })
        },
        None => builder,
    };
    builder.build();
    println!("cargo::rerun-if-env-changed=SOFA_LIBCRYPTO_DIR");
    if let Some(dir) = env::var_os("SOFA_LIBCRYPTO_DIR").filter(|d| !d.is_empty()) {
        println!("cargo::rustc-link-search=native={}", Path::new(&dir).display());
    }
    println!("cargo::rustc-link-lib=crypto");
}

/// Compiles each catalogue `translations/sofa_<language>.ts` into a `.qm` file with Qt's `lrelease` and lists them in
/// a resource file, so they are built into the program under `:/sofa/i18n/`. Returns that resource file.
fn translations() -> PathBuf {
    println!("cargo::rerun-if-changed=../translations");
    println!("cargo::rerun-if-env-changed=SOFA_LRELEASE");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR")).join("i18n");
    fs::create_dir_all(&out).expect("the build folder can be written");
    let mut catalogues: Vec<PathBuf> = fs::read_dir("../translations")
        .expect("the translations folder at the top of the repository")
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            path.extension().is_some_and(|e| e == "ts")
                && path.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.starts_with("sofa_"))
        })
        .collect();
    catalogues.sort();
    let lrelease = lrelease();
    let mut qrc = String::from("<!DOCTYPE RCC>\n<RCC version=\"1.0\">\n  <qresource prefix=\"/sofa/i18n\">\n");
    for ts in &catalogues {
        println!("cargo::rerun-if-changed={}", ts.display());
        let name = format!("{}.qm", ts.file_stem().and_then(|s| s.to_str()).unwrap_or_default());
        let status =
            Command::new(&lrelease).arg("-silent").arg(ts).arg("-qm").arg(out.join(&name)).status().unwrap_or_else(
                |e| {
                    panic!(
                        "{} could not run ({e}): install Qt's translation tools, or set SOFA_LRELEASE",
                        lrelease.display()
                    )
                },
            );
        assert!(status.success(), "lrelease failed on {}", ts.display());
        qrc.push_str(&format!("    <file>{name}</file>\n"));
    }
    qrc.push_str("  </qresource>\n</RCC>\n");
    let path = out.join("i18n.qrc");
    fs::write(&path, qrc).expect("the build folder can be written");
    path
}

/// Qt's `lrelease`: `SOFA_LRELEASE`, else the one beside Qt's other tools (asked from qmake), else from `PATH`.
fn lrelease() -> PathBuf {
    if let Some(path) = env::var_os("SOFA_LRELEASE").filter(|p| !p.is_empty()) {
        return PathBuf::from(path);
    }
    let qmake = env::var_os("QMAKE").unwrap_or_else(|| "qmake6".into());
    for query in ["QT_HOST_BINS", "QT_INSTALL_BINS"] {
        for qmake in [qmake.clone(), "qmake".into()] {
            let Ok(output) = Command::new(&qmake).args(["-query", query]).output() else { continue };
            let dir = String::from_utf8_lossy(&output.stdout).trim().to_owned();
            let candidate = Path::new(&dir).join("lrelease");
            if output.status.success() && !dir.is_empty() && candidate.is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from("lrelease")
}
