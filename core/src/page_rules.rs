//! The page switches in Settings: cookies, third-party cookies, Global Privacy Control, JavaScript and autoplay.
//! What each stored switch means for a page is decided here; the web engine is only told the outcome.

use crate::settings::KeyFile;

/// The page switches as they are set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRules {
    /// Sites may keep cookies at all.
    pub cookies: bool,
    /// Content from another site than the one in the address bar keeps and reads none.
    pub block_third_party_cookies: bool,
    /// Sites are told not to sell or share what they learn (Global Privacy Control).
    pub send_gpc: bool,
    /// Pages run their scripts.
    pub javascript: bool,
    /// Video and sound may start without a press.
    pub autoplay: bool,
}

impl Default for PageRules {
    /// A fresh copy of Sofa: sites work, and what follows people across sites is off.
    fn default() -> Self {
        Self { cookies: true, block_third_party_cookies: true, send_gpc: false, javascript: true, autoplay: true }
    }
}

impl PageRules {
    /// The settings keys of the switches, in the order Settings shows them.
    pub const KEYS: [&'static str; 5] = ["cookies", "block_3p_cookies", "send_gpc", "javascript", "autoplay"];

    /// The switches as `settings` has them.
    #[must_use]
    pub fn read(settings: &KeyFile) -> Self {
        let on = |key| settings.get(key) == "true";
        Self {
            cookies: on("cookies"),
            block_third_party_cookies: on("block_3p_cookies"),
            send_gpc: on("send_gpc"),
            javascript: on("javascript"),
            autoplay: on("autoplay"),
        }
    }

    /// These switches with `key` (one of [`Self::KEYS`]) set to `on`; an unknown key changes nothing.
    #[must_use]
    pub fn with(mut self, key: &str, on: bool) -> Self {
        match key {
            "cookies" => self.cookies = on,
            "block_3p_cookies" => self.block_third_party_cookies = on,
            "send_gpc" => self.send_gpc = on,
            "javascript" => self.javascript = on,
            "autoplay" => self.autoplay = on,
            _ => {}
        }
        self
    }

    /// Whether a cookie may be kept or read. `third_party`: it belongs to another site than the one in the address
    /// bar (an embedded frame, an image or a script from elsewhere).
    #[must_use]
    pub fn cookie_allowed(self, third_party: bool) -> bool {
        self.cookies && !(third_party && self.block_third_party_cookies)
    }
}

/// The request header that carries Global Privacy Control, and its value.
pub const GPC_HEADER: (&str, &str) = ("Sec-GPC", "1");

/// What a page's own scripts read as `navigator.globalPrivacyControl` while the switch is on. Run in the page's
/// world before its scripts; a page that already has the property keeps it.
pub const GPC_SCRIPT: &str = "(() => { try { if (!('globalPrivacyControl' in Navigator.prototype)) { \
Object.defineProperty(Navigator.prototype, 'globalPrivacyControl', \
{ get: () => true, configurable: true, enumerable: true }); } } catch (e) {} })();";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SETTINGS;

    #[test]
    fn a_fresh_copy_keeps_sites_working_and_third_party_cookies_out() {
        let rules = PageRules::read(&KeyFile::load(None, SETTINGS));
        assert_eq!(rules, PageRules::default());
        assert!(rules.cookie_allowed(false));
        assert!(!rules.cookie_allowed(true));
        assert!(!rules.send_gpc);
    }

    #[test]
    fn cookies_off_wins_over_the_third_party_switch() {
        for block in [true, false] {
            let rules = PageRules { cookies: false, block_third_party_cookies: block, ..PageRules::default() };
            assert!(!rules.cookie_allowed(false));
            assert!(!rules.cookie_allowed(true));
        }
    }

    #[test]
    fn third_party_cookies_pass_only_when_their_switch_is_off() {
        let rules = PageRules { block_third_party_cookies: false, ..PageRules::default() };
        assert!(rules.cookie_allowed(true));
        assert!(rules.cookie_allowed(false));
    }

    #[test]
    fn each_key_sets_its_own_switch() {
        let all_off = PageRules::KEYS.iter().fold(PageRules::default(), |rules, key| rules.with(key, false));
        assert_eq!(
            all_off,
            PageRules {
                cookies: false,
                block_third_party_cookies: false,
                send_gpc: false,
                javascript: false,
                autoplay: false
            }
        );
        assert!(PageRules::default().with("send_gpc", true).send_gpc);
        assert_eq!(PageRules::default().with("nothing", false), PageRules::default());
    }

    #[test]
    fn every_switch_is_a_setting_with_the_default_given_here() {
        let defaults = PageRules::default();
        for (key, on) in PageRules::KEYS.iter().zip([
            defaults.cookies,
            defaults.block_third_party_cookies,
            defaults.send_gpc,
            defaults.javascript,
            defaults.autoplay,
        ]) {
            let stored = SETTINGS.iter().find(|(k, _)| k == key).map(|(_, v)| *v);
            assert_eq!(stored, Some(if on { "true" } else { "false" }), "{key}");
        }
    }
}
