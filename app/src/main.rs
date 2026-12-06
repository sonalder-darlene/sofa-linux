//! Sofa for Linux: a TV web browser for KDE Plasma Bigscreen, driven by a remote.

mod arrange_object;
mod backdrop_object;
mod backup_object;
mod bookmark_fetch_object;
mod browsing_data;
mod core_object;
mod dns_object;
mod downloads_object;
mod fetch;
mod filters;
mod filters_object;
mod install;
mod library_object;
mod link_menu_object;
mod lock_object;
mod options;
mod other_apps_object;
mod page_rules_object;
mod paths;
mod players_object;
mod pointer_object;
mod popup_object;
#[cfg(test)]
mod qml_texts;
mod reply;
mod resume_object;
mod session_object;
mod shell;
mod site_filters_object;
mod video_object;
mod webapps_object;

use std::process::ExitCode;
use std::sync::{Arc, OnceLock};

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};
use sofa_core::ad_allowlist::AdAllowlist;
use sofa_core::address::{self, SearchEngine};
use sofa_core::ads::AdBlocker;
use sofa_core::engine_age;
use sofa_core::fetch::FetchRequest;
use sofa_core::hiding::HideTag;
use sofa_core::popups::PressTag;
use sofa_core::requests;
use sofa_core::settings::{KeyFile, SETTINGS};
use sofa_core::site_filters::{SiteAllowlist, SiteFilter};
use sofa_core::video::PageKey;

use options::{Mode, Options};

/// The reverse-DNS app ID: Wayland app ID, `.desktop` file name and data folder name.
pub const APP_ID: &str = env!("SOFA_APP_ID");
/// QtWebEngine's name for the profile that keeps cookies, cache and site data; the profiles that follow it after
/// browsing data was cleared are counted up from this name.
pub const PROFILE_NAME: &str = "default";
const MAIN_QML: &str = "qrc:/qt/qml/Sofa/qml/Main.qml";
const CHECK_QML: &str = "qrc:/qt/qml/Sofa/qml/Check.qml";
/// The sites where ad blocking is off, in the config folder beside `settings.conf`.
const AD_ALLOWLIST_FILE: &str = "ad-blocking-off.txt";
/// The sites let through Site filters from the block screen, in the config folder.
const SITE_ALLOWLIST_FILE: &str = "site-filters-allowed.txt";

fn main() -> ExitCode {
    let options = match Options::parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{}", options::usage_error(&message));
            return ExitCode::from(2);
        }
    };
    match options.mode {
        Mode::Help => {
            println!("{}", options::USAGE);
            ExitCode::SUCCESS
        }
        Mode::Version => {
            println!("{}", options::version_line());
            ExitCode::SUCCESS
        }
        Mode::Browse | Mode::Check | Mode::Fetch => run(&options),
    }
}

fn run(options: &Options) -> ExitCode {
    // A web app (`--app`): only one on the saved list, before anything is set up for it.
    let web_app = match options.app.as_deref().map(webapps_object::open_current).transpose() {
        Ok(app) => app,
        Err(message) => {
            eprintln!("{}", options::usage_error(&message));
            return ExitCode::from(2);
        }
    };

    shell::ffi::init_web_engine();

    let mut app = QGuiApplication::new();
    let Some(mut app_ref) = app.as_mut() else {
        eprintln!("sofa-tv-browser: Qt could not start");
        return ExitCode::FAILURE;
    };
    // No organisation and the app ID as name: data goes to ~/.local/share/<app ID>, settings to ~/.config.
    app_ref.as_mut().set_organization_name(&QString::default());
    app_ref.as_mut().set_application_name(&QString::from(APP_ID));
    app_ref.as_mut().set_application_version(&QString::from(env!("CARGO_PKG_VERSION")));
    app_ref.as_mut().set_application_display_name(&QString::from(web_app.map_or("Sofa", |a| a.name.as_str())));
    // Lets the compositor match the window to its .desktop file (icon, name, Bigscreen's task list). A web app has
    // a launcher, a window and a single-instance name of its own.
    let desktop_id = web_app.map_or_else(|| APP_ID.to_owned(), |a| a.id.desktop_id(APP_ID));
    QGuiApplication::set_desktop_file_name(&QString::from(desktop_id.as_str()));

    shell::ffi::install_translations();

    if options.mode == Mode::Fetch {
        return fetch_and_report(options.start.as_deref().unwrap_or_default(), app_ref);
    }

    let mut engine = QQmlApplicationEngine::new();
    let Some(mut engine_ref) = engine.as_mut() else {
        eprintln!("sofa-tv-browser: the QML engine could not start");
        return ExitCode::FAILURE;
    };
    // KDE's TV components, when Sofa was installed with its own copy of them: a folder only Sofa looks in.
    if let Some(dir) = install::private_qml_dir() {
        engine_ref.as_mut().add_import_path(&QString::from(dir.to_string_lossy().as_ref()));
    }

    let page = match options.mode {
        Mode::Check => {
            report_versions();
            CHECK_QML
        }
        _ => {
            paths::make_own_folders_private();
            let start_url = match web_app {
                Some(app) => app.start_url.clone(),
                None => options.start.as_deref().map(start_address).unwrap_or_default(),
            };
            let profile_name = web_app.map_or_else(|| PROFILE_NAME.to_owned(), |a| a.id.profile_name());
            // Before the profile exists: its page script says where ad blocking is on.
            read_ad_choices();
            let first = shell::ffi::prepare_engine(
                engine_ref.as_mut(),
                &QString::from(profile_name.as_str()),
                shell::RequestPolicy::new(request_policy().clone()),
                &QString::from(start_url.as_str()),
                !options.windowed,
                &QString::from(page_script().as_str()),
            );
            if !first {
                // The Sofa already running opens it.
                return ExitCode::SUCCESS;
            }
            if web_app.is_none() {
                webapps_object::remove_left_behind();
            }
            start_ad_blocker();
            // Before the first page loads: the chosen DNS services look its name up.
            dns_object::apply_saved();
            // And the page switches say which cookies it may keep and what its requests carry.
            page_rules_object::apply_saved();
            MAIN_QML
        }
    };
    engine_ref.as_mut().load(&QUrl::from(page));
    if !shell::ffi::has_window(&engine_ref) {
        eprintln!("sofa-tv-browser: the window could not be loaded (see the QML errors above)");
        return ExitCode::FAILURE;
    }

    let code = app_ref.exec();
    if matches!(options.mode, Mode::Browse) {
        // The window, its pages and the web profile go with the QML engine. Only then can what "Clear browsing data
        // on exit" promises be removed for good.
        drop(engine);
        match web_app {
            Some(app) => webapps_object::at_app_exit(app),
            None => browsing_data::at_exit(PROFILE_NAME),
        }
    }
    // Qt's exit codes are small; anything outside 0–255 is a failure all the same.
    u8::try_from(code).map_or(ExitCode::FAILURE, ExitCode::from)
}

/// The address to open at start for a command-line argument, as if it had been typed. Local files (`file:` URLs,
/// as a file manager passes them) open as they are.
fn start_address(arg: &str) -> String {
    if arg.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("file:")) {
        return arg.to_owned();
    }
    address::resolve(arg, chosen_engine()).unwrap_or_default()
}

/// The search engine chosen in Settings, or the default until one is.
fn chosen_engine() -> &'static SearchEngine {
    let settings = KeyFile::load(paths::config_dir().map(|d| d.join("settings.conf")), SETTINGS);
    address::engine(settings.get("search_engine")).unwrap_or(&SearchEngine::DUCKDUCKGO)
}

/// The request rules, for what pages ask for and for what Sofa fetches itself: the ad blocker, and
/// `SOFA_BLOCK_HOSTS`, a comma-separated host list for development, to see whole hosts blocked (pages included),
/// and Site filters.
pub fn request_policy() -> &'static requests::RequestPolicy {
    static POLICY: OnceLock<requests::RequestPolicy> = OnceLock::new();
    POLICY.get_or_init(|| {
        let hosts = std::env::var("SOFA_BLOCK_HOSTS").unwrap_or_default();
        requests::RequestPolicy::with_blocked_hosts(hosts.split(','))
            .with_ad_blocker(Arc::clone(ad_blocker()))
            .with_site_filter(Arc::clone(site_filter()))
    })
}

/// The largest file `--fetch` takes.
const FETCH_CHECK_MAX_BYTES: u64 = 30 << 20;

/// `--fetch`: fetches one file the way Sofa fetches its own (through the web engine and the request rules), says
/// what came back and ends. A check for whoever sets Sofa up behind a proxy or a filtering resolver.
fn fetch_and_report(address: &str, app: std::pin::Pin<&mut QGuiApplication>) -> ExitCode {
    let request = match FetchRequest::new(address, FETCH_CHECK_MAX_BYTES, fetch::plain_http_allowed()) {
        Ok(request) => request,
        Err(error) => {
            println!("Not fetched: {error}");
            return ExitCode::FAILURE;
        }
    };
    paths::make_own_folders_private();
    fetch::fetch(request, |outcome| match outcome {
        Ok(file) => {
            let size = std::fs::metadata(file.path()).map_or(0, |m| m.len());
            let kind = if file.kind.is_empty() { "no type given" } else { file.kind.as_str() };
            println!("Fetched {size} bytes ({kind}) from {}", file.address);
            fetch::ffi::end_app(0);
        }
        Err(error) => {
            println!("Not fetched: {error}");
            fetch::ffi::end_app(1);
        }
    });
    let code = app.exec();
    u8::try_from(code).map_or(ExitCode::FAILURE, ExitCode::from)
}

/// The ad blocker every profile's requests go through (Settings → Block ads and trackers).
pub fn ad_blocker() -> &'static Arc<AdBlocker> {
    static ADS: OnceLock<Arc<AdBlocker>> = OnceLock::new();
    ADS.get_or_init(|| Arc::new(AdBlocker::new(true)))
}

/// Site filters: the whole sites every profile's requests, and Sofa's own fetches, may not reach.
pub fn site_filter() -> &'static Arc<SiteFilter> {
    static SITES: OnceLock<Arc<SiteFilter>> = OnceLock::new();
    SITES.get_or_init(|| Arc::new(SiteFilter::new()))
}

/// The tag of the press script's reports for this run (the pop-up rules, `PopupGuard`).
pub fn press_tag() -> &'static PressTag {
    static TAG: OnceLock<PressTag> = OnceLock::new();
    TAG.get_or_init(PressTag::random)
}

/// The tag of the hiding script's questions for this run (what the filter lists hide on pages).
pub fn hide_tag() -> &'static HideTag {
    static TAG: OnceLock<HideTag> = OnceLock::new();
    TAG.get_or_init(HideTag::random)
}

/// The secrets of the video script for this run (Sofa's controls over a page's video, `VideoControl`).
pub fn video_key() -> &'static PageKey {
    static KEY: OnceLock<PageKey> = OnceLock::new();
    KEY.get_or_init(PageKey::random)
}

/// The script every frame runs, for the ad blocker as it stands now: the press script (where trap links are taken
/// off pages) and, while the lists in use hide anything on pages, the script that asks what to hide (until the
/// first lists are in nobody knows whether they will, so the first pages ask as well); then the video script.
pub fn page_script() -> String {
    let ads = ad_blocker();
    let mut script = press_tag().script(ads.is_enabled(), &ads.sites_off());
    if ads.hides_elements() || (ads.is_enabled() && !ads.is_ready()) {
        script.push('\n');
        script.push_str(&hide_tag().script());
    }
    script.push('\n');
    script.push_str(&video_key().script());
    script
}

/// Switches the ad blocker as Settings say and reads the sites where it is switched off.
fn read_ad_choices() {
    let config = paths::config_dir();
    let settings = KeyFile::load(config.as_ref().map(|d| d.join("settings.conf")), SETTINGS);
    let ads = ad_blocker();
    ads.set_enabled(settings.get("adblock") == "true");
    ads.set_allowlist(AdAllowlist::load(config.as_ref().map(|d| d.join(AD_ALLOWLIST_FILE))));
    site_filter().set_allowlist(SiteAllowlist::load(config.map(|d| d.join(SITE_ALLOWLIST_FILE))));
}

/// Compiles the ad blocker's lists on a worker thread, so the window doesn't wait. The first pages' requests wait for
/// the lists instead (that tenth of a second), so they load without their ads.
fn start_ad_blocker() {
    filters::filters().start();
}

/// The first lines of `--check`: what this build runs on.
fn report_versions() {
    println!("Sofa for Linux {} ({APP_ID})", env!("CARGO_PKG_VERSION"));
    println!("Engine: {}", shell::ffi::engine_versions());
    let fixes = String::from(&shell::ffi::security_patch_version());
    let age = match engine_age::major(&fixes) {
        Some(major) if major < engine_age::MINIMUM => "out of date (Sofa tells the user once in a while)",
        Some(_) => "current enough",
        None => "unknown",
    };
    println!(
        "Engine age: {age} (security fixes up to Chromium {fixes}; Sofa asks for {} or newer)",
        engine_age::MINIMUM
    );
    println!("Qt platform: {}", shell::ffi::platform_name());
    let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "unknown".to_owned());
    println!("Session: {session}");
    println!("Engine sandbox: {}", sandbox_state());
    println!("Flatpak: {}", if paths::is_flatpak() { "yes" } else { "no" });
}

/// Whether Chromium's sandbox was switched off through the environment.
fn sandbox_state() -> &'static str {
    let disabled_by_env = std::env::var_os("QTWEBENGINE_DISABLE_SANDBOX").is_some_and(|v| v != "0");
    let disabled_by_flag = std::env::var("QTWEBENGINE_CHROMIUM_FLAGS").is_ok_and(|f| f.contains("--no-sandbox"));
    if disabled_by_env || disabled_by_flag { "OFF (switched off in the environment)" } else { "on" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_argument_is_read_as_typed_input() {
        assert_eq!(start_address("example.com"), "https://example.com");
        assert_eq!(start_address("https://example.com/x"), "https://example.com/x");
        assert_eq!(start_address("FILE:///tmp/page.html"), "FILE:///tmp/page.html");
        assert_eq!(start_address("  "), "");
    }
}
