//! The bridge to the thin C++ layer (`cpp/sofa/shell.*`): engine setup in C++, request decisions in Rust.

use sofa_core::requests;
use sofa_core::stand_in::StandIn;

#[cxx_qt::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string.
        type QString = cxx_qt_lib::QString;

        include!("cxx-qt-lib/qqmlapplicationengine.h");
        /// Qt's QML engine.
        type QQmlApplicationEngine = cxx_qt_lib::QQmlApplicationEngine;

        include!("sofa/shell.h");

        /// Sets up QtWebEngine. Must run before the application object exists.
        #[namespace = "sofa"]
        #[cxx_name = "initWebEngine"]
        fn init_web_engine();

        /// Creates the persistent profile (`storage_name`, or the one counted up from it that is in use), routes its requests through `policy`, runs `page_script` in every frame
        /// of its pages (and of private ones), and passes the profile and the start options to the QML root object.
        /// False when a Sofa already running took `start_url` instead.
        #[namespace = "sofa"]
        #[cxx_name = "prepareEngine"]
        fn prepare_engine(
            engine: Pin<&mut QQmlApplicationEngine>,
            storage_name: &QString,
            policy: Box<RequestPolicy>,
            start_url: &QString,
            full_screen: bool,
            page_script: &QString,
        ) -> bool;

        /// Whether loading the QML gave a root object (a window).
        #[namespace = "sofa"]
        #[cxx_name = "hasWindow"]
        fn has_window(engine: &QQmlApplicationEngine) -> bool;

        /// Qt, QtWebEngine and Chromium versions, for `--check`.
        #[namespace = "sofa"]
        #[cxx_name = "engineVersions"]
        fn engine_versions() -> QString;

        /// The Chromium version QtWebEngine is built from, such as `140.0.7339.264`.
        #[namespace = "sofa"]
        #[cxx_name = "chromiumVersion"]
        fn chromium_version() -> QString;

        /// The Chromium version QtWebEngine's security fixes reach, such as `157.0.8103.50`.
        #[namespace = "sofa"]
        #[cxx_name = "securityPatchVersion"]
        fn security_patch_version() -> QString;

        /// The Qt version Sofa runs on.
        #[namespace = "sofa"]
        #[cxx_name = "qtVersion"]
        fn qt_version() -> QString;

        /// The Qt platform plugin in use.
        #[namespace = "sofa"]
        #[cxx_name = "platformName"]
        fn platform_name() -> QString;

        include!("sofa/translations.h");

        /// Installs the catalogues for the system's language (English plural forms always). After the application
        /// object exists, before the QML is loaded.
        #[namespace = "sofa"]
        #[cxx_name = "installTranslations"]
        fn install_translations();
    }

    /// What a request is for. The C++ side maps Qt's resource types onto these.
    #[namespace = "sofa"]
    #[derive(Debug)]
    enum ResourceKind {
        Page,
        Frame,
        Stylesheet,
        Script,
        Image,
        Font,
        Media,
        Object,
        Xhr,
        Ping,
        WebSocket,
        CspReport,
        Other,
    }

    extern "Rust" {
        /// The request rules, owned by the C++ interceptor.
        #[namespace = "sofa"]
        type RequestPolicy;

        /// Whether the request for `url` (the encoded address), made for the page `first_party` (encoded, empty
        /// when there is none), must not be sent.
        #[namespace = "sofa"]
        #[cxx_name = "shouldBlock"]
        fn should_block(self: &RequestPolicy, url: &[u8], first_party: &[u8], kind: ResourceKind) -> bool;

        /// The storage name of the web profile to open, `base` or one counted up from it. Asked once this Sofa
        /// knows it is the only one running: what clearing browsing data left behind is removed first.
        #[namespace = "sofa"]
        #[cxx_name = "profileToOpen"]
        fn profile_to_open(base: &QString) -> QString;

        /// Where a blocked request of `kind` is sent on to for a harmless answer, or "" when it fails instead.
        #[namespace = "sofa"]
        #[cxx_name = "standInAddress"]
        fn stand_in_address(kind: ResourceKind) -> &'static str;

        /// The media type of the stand-in at `address` (encoded), or "" when there is none there.
        #[namespace = "sofa"]
        #[cxx_name = "standInType"]
        fn stand_in_type(address: &[u8]) -> &'static str;

        /// The content of the stand-in at `address` (encoded): empty when there is none there.
        #[namespace = "sofa"]
        #[cxx_name = "standInBody"]
        fn stand_in_body(address: &[u8]) -> &'static [u8];
    }
}

fn profile_to_open(base: &ffi::QString) -> ffi::QString {
    // A web app's profile is its own: the browser's clearing never moves it.
    if crate::webapps_object::current().is_some() {
        return base.clone();
    }
    ffi::QString::from(crate::browsing_data::at_start(&String::from(base)).as_str())
}

/// [`requests::RequestPolicy`] as the C++ side sees it.
#[derive(Debug)]
pub struct RequestPolicy(requests::RequestPolicy);

impl RequestPolicy {
    /// Wraps the core policy for the interceptor.
    pub fn new(policy: requests::RequestPolicy) -> Box<Self> {
        Box::new(Self(policy))
    }

    fn should_block(&self, url: &[u8], first_party: &[u8], kind: ffi::ResourceKind) -> bool {
        // Qt hands over the encoded form, which is ASCII. Anything else is let through for the engine to refuse.
        let Ok(url) = std::str::from_utf8(url) else { return false };
        let first_party = std::str::from_utf8(first_party).unwrap_or_default();
        self.0.should_block(&requests::Request { url, first_party, kind: kind.into() })
    }
}

fn stand_in_address(kind: ffi::ResourceKind) -> &'static str {
    StandIn::for_blocked(kind.into()).map_or("", StandIn::address)
}

fn stand_in_at(address: &[u8]) -> Option<StandIn> {
    std::str::from_utf8(address).ok().and_then(StandIn::from_address)
}

fn stand_in_type(address: &[u8]) -> &'static str {
    stand_in_at(address).map_or("", StandIn::media_type)
}

fn stand_in_body(address: &[u8]) -> &'static [u8] {
    stand_in_at(address).map_or(&[], StandIn::body)
}

impl From<ffi::ResourceKind> for requests::ResourceKind {
    fn from(kind: ffi::ResourceKind) -> Self {
        use ffi::ResourceKind as K;
        match kind {
            K::Page => Self::Page,
            K::Frame => Self::Frame,
            K::Stylesheet => Self::Stylesheet,
            K::Script => Self::Script,
            K::Image => Self::Image,
            K::Font => Self::Font,
            K::Media => Self::Media,
            K::Object => Self::Object,
            K::Xhr => Self::Xhr,
            K::Ping => Self::Ping,
            K::WebSocket => Self::WebSocket,
            K::CspReport => Self::CspReport,
            // A cxx enum can hold any number: one the C++ side doesn't name counts as "anything else".
            _ => Self::Other,
        }
    }
}
