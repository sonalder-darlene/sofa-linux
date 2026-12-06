//! What a blocked request gets back instead of an error.
//!
//! Pages that check for an ad blocker often load a picture or a style sheet from an ad server and read a failure as
//! "a blocker is here", then cover the page. Blocked pictures and style sheets therefore get a harmless success: a
//! transparent 1 × 1 picture, an empty style sheet. Everything else keeps the error: an ad script that "loads" empty
//! breaks video players that would skip their ads when it fails, and a script's own fetch can't be answered with
//! something that fits what it expects.
//!
//! The engine can't send a blocked request to a `data:` address (it refuses such redirects), so the stand-ins live
//! under a scheme of Sofa's own, [`SCHEME`], which Sofa answers itself without touching the network.

use crate::requests::ResourceKind;

/// The scheme Sofa answers stand-ins under.
pub const SCHEME: &str = "sofa-standin";

/// A transparent GIF of 1 × 1 pixel.
const PIXEL: &[u8] = &[
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF,
    0x21, 0xF9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2C, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x02,
    0x02, 0x44, 0x01, 0x00, 0x3B,
];

/// A harmless answer to a blocked request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StandIn {
    /// A transparent picture of one pixel.
    Pixel,
    /// An empty style sheet.
    EmptyStyleSheet,
}

impl StandIn {
    /// What a blocked request of `kind` gets instead of an error, if anything.
    #[must_use]
    pub const fn for_blocked(kind: ResourceKind) -> Option<Self> {
        match kind {
            ResourceKind::Image => Some(Self::Pixel),
            ResourceKind::Stylesheet => Some(Self::EmptyStyleSheet),
            ResourceKind::Page
            | ResourceKind::Frame
            | ResourceKind::Script
            | ResourceKind::Font
            | ResourceKind::Media
            | ResourceKind::Object
            | ResourceKind::Xhr
            | ResourceKind::Ping
            | ResourceKind::WebSocket
            | ResourceKind::CspReport
            | ResourceKind::Other => None,
        }
    }

    /// The address the blocked request is sent on to.
    #[must_use]
    pub const fn address(self) -> &'static str {
        match self {
            Self::Pixel => "sofa-standin:pixel.gif",
            Self::EmptyStyleSheet => "sofa-standin:empty.css",
        }
    }

    /// The stand-in at `address`, one of [`Self::address`]'s. A query or a fragment is ignored; anything else under
    /// the scheme is no stand-in.
    #[must_use]
    pub fn from_address(address: &str) -> Option<Self> {
        let rest = address.strip_prefix(SCHEME)?.strip_prefix(':')?;
        let path = rest.split(['?', '#']).next().unwrap_or_default();
        match path {
            "pixel.gif" => Some(Self::Pixel),
            "empty.css" => Some(Self::EmptyStyleSheet),
            _ => None,
        }
    }

    /// The media type the answer is sent with.
    #[must_use]
    pub const fn media_type(self) -> &'static str {
        match self {
            Self::Pixel => "image/gif",
            Self::EmptyStyleSheet => "text/css",
        }
    }

    /// The answer itself.
    #[must_use]
    pub const fn body(self) -> &'static [u8] {
        match self {
            Self::Pixel => PIXEL,
            Self::EmptyStyleSheet => b"",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_and_style_sheets_get_a_stand_in() {
        assert_eq!(StandIn::for_blocked(ResourceKind::Image), Some(StandIn::Pixel));
        assert_eq!(StandIn::for_blocked(ResourceKind::Stylesheet), Some(StandIn::EmptyStyleSheet));
    }

    #[test]
    fn everything_else_keeps_the_error() {
        for kind in [
            ResourceKind::Page,
            ResourceKind::Frame,
            ResourceKind::Script,
            ResourceKind::Font,
            ResourceKind::Media,
            ResourceKind::Object,
            ResourceKind::Xhr,
            ResourceKind::Ping,
            ResourceKind::WebSocket,
            ResourceKind::CspReport,
            ResourceKind::Other,
        ] {
            assert_eq!(StandIn::for_blocked(kind), None, "{kind:?}");
        }
    }

    #[test]
    fn each_address_leads_back_to_its_stand_in() {
        for stand_in in [StandIn::Pixel, StandIn::EmptyStyleSheet] {
            assert!(stand_in.address().starts_with("sofa-standin:"));
            assert_eq!(StandIn::from_address(stand_in.address()), Some(stand_in));
        }
        assert_eq!(StandIn::from_address("sofa-standin:pixel.gif?x=1#y"), Some(StandIn::Pixel));
    }

    #[test]
    fn other_addresses_are_no_stand_in() {
        for address in [
            "",
            "sofa-standin:",
            "sofa-standin:other.js",
            "sofa-standin:/pixel.gif",
            "sofa-standinx:pixel.gif",
            "https://example.com/pixel.gif",
            "pixel.gif",
        ] {
            assert_eq!(StandIn::from_address(address), None, "{address}");
        }
    }

    #[test]
    fn the_pixel_is_a_one_pixel_gif_and_the_style_sheet_is_empty() {
        let pixel = StandIn::Pixel.body();
        assert!(pixel.starts_with(b"GIF89a"));
        assert_eq!(&pixel[6..10], &[1, 0, 1, 0], "1 × 1");
        assert_eq!(pixel.last(), Some(&0x3B), "ends with the GIF trailer");
        assert_eq!(StandIn::Pixel.media_type(), "image/gif");
        assert!(StandIn::EmptyStyleSheet.body().is_empty());
        assert_eq!(StandIn::EmptyStyleSheet.media_type(), "text/css");
    }
}
