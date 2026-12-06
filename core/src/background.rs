//! What the start page is drawn on, as chosen in Settings → Start page background: the theme's own background, one
//! of the built-in colours and gradients, or the user's own picture, with a veil over a picture so titles stay
//! readable. Private browsing keeps its own look whatever is chosen.
//!
//! Stored as `home_background`: "" (the theme's), `color:<id>`, `gradient:<id>` or `image`; and `home_dim`. The ids
//! never change and match Sofa on Android, so a settings backup reads the same on both.
//!
//! The picture itself is kept as the part a TV shows and no more ([`kept`], [`stored`]): its centre at a TV's shape,
//! 16:9, scaled down (never up) to at most 3840 × 2160.

/// A built-in look: one colour, or a gradient of two or three from top left to bottom right, for a dark and a light
/// theme (`0xRRGGBB`).
#[derive(Debug, PartialEq, Eq)]
pub struct Swatch {
    /// The name it is stored under.
    pub id: &'static str,
    /// Its colours on a dark theme.
    pub dark: &'static [u32],
    /// Its colours on a light theme.
    pub light: &'static [u32],
}

impl Swatch {
    /// Whether it has more than one colour.
    #[must_use]
    pub const fn is_gradient(&self) -> bool {
        self.dark.len() > 1
    }

    /// Its colours for a dark or a light theme.
    #[must_use]
    pub const fn colors(&self, dark: bool) -> &'static [u32] {
        if dark { self.dark } else { self.light }
    }
}

const fn swatch(id: &'static str, dark: &'static [u32], light: &'static [u32]) -> Swatch {
    Swatch { id, dark, light }
}

/// The looks, colours first, in the order Settings shows them.
pub const SWATCHES: &[Swatch] = &[
    swatch("graphite", &[0x1E_1F24], &[0xEC_EDF0]),
    swatch("midnight", &[0x0F_1830], &[0xE2_E8F5]),
    swatch("ocean", &[0x0A_2A40], &[0xDA_EAF5]),
    swatch("forest", &[0x11_281C], &[0xE0_EEE4]),
    swatch("teal", &[0x0B_2E2E], &[0xDC_EFED]),
    swatch("plum", &[0x2A_1736], &[0xED_E3F3]),
    swatch("wine", &[0x35_131C], &[0xF4_E2E6]),
    swatch("cocoa", &[0x2D_2118], &[0xF2_EADF]),
    swatch("aurora", &[0x0E_3A3A, 0x1B_2350, 0x3A_1C4E], &[0xD3_F0EA, 0xDC_E2F6, 0xEA_DCF4]),
    swatch("sunset", &[0x2A_1440, 0x56_1D3B, 0x5E_3218], &[0xEC_DFF6, 0xF6_DCE5, 0xFA_E5D2]),
    swatch("lagoon", &[0x06_2A3E, 0x0A_4548], &[0xD2_EBF6, 0xD1_F0EC]),
    swatch("dusk", &[0x19_1E48, 0x46_224E], &[0xDE_E1F6, 0xEF_DCF1]),
    swatch("ember", &[0x2A_0E0E, 0x55_280F], &[0xF6_DCD7, 0xFA_E7D1]),
    swatch("nebula", &[0x11_0B2D, 0x2D_1452, 0x0D_344E], &[0xE1_DDF4, 0xE9_DAF6, 0xD7_E8F4]),
    swatch("meadow", &[0x0D_2317, 0x1E_3C2B, 0x0E_2E32], &[0xDE_EFE2, 0xE4_F1D9, 0xD8_EEEE]),
    swatch("steel", &[0x1B_212A, 0x33_3F4E], &[0xE5_E9EF, 0xD5_DCE6]),
];

/// What the start page is drawn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// The theme's own background, as before there was a choice.
    Theme,
    /// A built-in colour or gradient.
    Look(&'static Swatch),
    /// The user's own picture.
    Picture,
}

const COLOR: &str = "color";
const GRADIENT: &str = "gradient";
/// The stored value for the user's own picture.
pub const PICTURE: &str = "image";

impl Choice {
    /// `stored` as Settings keep it; anything unknown, or a picture that is gone, is the theme's background.
    #[must_use]
    pub fn decode(stored: &str, picture_exists: bool) -> Self {
        let s = stored.trim();
        if s == PICTURE {
            return if picture_exists { Self::Picture } else { Self::Theme };
        }
        let Some((kind, id)) = s.split_once(':') else { return Self::Theme };
        match SWATCHES.iter().find(|w| w.id == id) {
            Some(w) if kind == (if w.is_gradient() { GRADIENT } else { COLOR }) => Self::Look(w),
            _ => Self::Theme,
        }
    }

    /// The text Settings keep.
    #[must_use]
    pub fn encode(self) -> String {
        match self {
            Self::Theme => String::new(),
            Self::Picture => PICTURE.to_owned(),
            Self::Look(w) => format!("{}:{}", if w.is_gradient() { GRADIENT } else { COLOR }, w.id),
        }
    }
}

/// How much a picture is veiled, in the theme's background colour: the ids (`home_dim`) with how opaque the veil is.
pub const DIMS: &[(&str, f64)] = &[("off", 0.0), ("light", 0.25), ("medium", 0.45), ("strong", 0.65)];
/// The veil until the user chooses.
pub const DEFAULT_DIM: &str = "medium";

/// The stored veil as one of [`DIMS`]: its id and how opaque it is. Anything unknown is the default.
#[must_use]
pub fn dim(stored: &str) -> (&'static str, f64) {
    let known = |id: &str| DIMS.iter().find(|(d, _)| *d == id).copied();
    known(stored.trim()).or_else(|| known(DEFAULT_DIM)).unwrap_or(("off", 0.0))
}

/// The widest picture kept.
pub const MAX_WIDTH: u32 = 3840;
/// The tallest picture kept.
pub const MAX_HEIGHT: u32 = 2160;
/// Larger pictures are refused: nothing a TV shows needs them, and reading them takes too long.
pub const MAX_SOURCE_PIXELS: u64 = 200_000_000;
/// Larger files are refused.
pub const MAX_SOURCE_BYTES: u64 = 50 * 1024 * 1024;

/// A part of a picture: its left and top edge, and its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    /// The left edge.
    pub x: u32,
    /// The top edge.
    pub y: u32,
    /// How wide.
    pub width: u32,
    /// How tall.
    pub height: u32,
}

/// Whether a picture is too large to set at all.
#[must_use]
pub fn refused(width: u32, height: u32, bytes: u64) -> bool {
    bytes > MAX_SOURCE_BYTES || u64::from(width) * u64::from(height) > MAX_SOURCE_PIXELS
}

/// The part of a `width` × `height` picture that fills a `screen_width` × `screen_height` screen: its centre, at the
/// screen's shape.
#[must_use]
pub fn crop(width: u32, height: u32, screen_width: u32, screen_height: u32) -> Part {
    if width == 0 || height == 0 || screen_width == 0 || screen_height == 0 {
        return Part { x: 0, y: 0, width, height };
    }
    let (w, h, sw, sh) = (u64::from(width), u64::from(height), u64::from(screen_width), u64::from(screen_height));
    if w * sh > h * sw {
        // No wider than `width`: the picture is wider than the screen's shape.
        let part = u32::try_from(h * sw / sh).unwrap_or(width).max(1);
        Part { x: (width - part) / 2, y: 0, width: part, height }
    } else {
        let part = u32::try_from(w * sh / sw).unwrap_or(height).max(1);
        Part { x: 0, y: (height - part) / 2, width, height: part }
    }
}

/// The part of an upright `width` × `height` picture that is kept: its centre, 16:9.
#[must_use]
pub fn kept(width: u32, height: u32) -> Part {
    crop(width, height, MAX_WIDTH, MAX_HEIGHT)
}

/// The size the kept part (`width` × `height`, from [`kept`]) is stored at: scaled down to 4K's size, never up.
#[must_use]
pub fn stored(width: u32, height: u32) -> (u32, u32) {
    let long = width.max(height);
    if long <= MAX_WIDTH {
        return (width, height);
    }
    let scale = |side: u32| {
        let scaled = (u64::from(side) * u64::from(MAX_WIDTH) + u64::from(long) / 2) / u64::from(long);
        u32::try_from(scaled).unwrap_or(MAX_WIDTH).max(1)
    };
    (scale(width), scale(height))
}

/// How a picture is read to be kept: the whole picture scaled to `scaled`, then the part `part` of that cut out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    /// The size the whole upright picture is scaled to.
    pub scaled: (u32, u32),
    /// The part of the scaled picture that is stored.
    pub part: Part,
}

/// How an upright `width` × `height` picture is read so that its kept part ([`kept`]) comes out at its stored size
/// ([`stored`]); `None` for a picture with no pixels.
#[must_use]
pub fn plan(width: u32, height: u32) -> Option<Plan> {
    if width == 0 || height == 0 {
        return None;
    }
    let keep = kept(width, height);
    let (out_width, out_height) = stored(keep.width, keep.height);
    // Scaled by the same amount as the kept part, rounded to the nearest pixel, never smaller than what is cut out.
    let scale = |side: u32, from: u32, to: u32| {
        let scaled = (u64::from(side) * u64::from(to) + u64::from(from) / 2) / u64::from(from);
        u32::try_from(scaled).unwrap_or(u32::MAX)
    };
    let scaled_width = scale(width, keep.width, out_width).max(out_width);
    let scaled_height = scale(height, keep.height, out_height).max(out_height);
    let part = Part {
        x: (scaled_width - out_width) / 2,
        y: (scaled_height - out_height) / 2,
        width: out_width,
        height: out_height,
    };
    Some(Plan { scaled: (scaled_width, scaled_height), part })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ids_never_change() {
        let ids = |gradient: bool| -> Vec<&str> {
            SWATCHES.iter().filter(|w| w.is_gradient() == gradient).map(|w| w.id).collect()
        };
        assert_eq!(ids(false), ["graphite", "midnight", "ocean", "forest", "teal", "plum", "wine", "cocoa"]);
        assert_eq!(ids(true), ["aurora", "sunset", "lagoon", "dusk", "ember", "nebula", "meadow", "steel"]);
        let dims: Vec<_> = DIMS.iter().map(|(id, _)| *id).collect();
        assert_eq!(dims, ["off", "light", "medium", "strong"]);
        assert!(SWATCHES.iter().all(|w| w.dark.len() == w.light.len()));
    }

    #[test]
    fn nothing_stored_is_the_themes_background() {
        assert_eq!(Choice::decode("", true), Choice::Theme);
        assert_eq!(Choice::Theme.encode(), "");
        assert_eq!(dim(""), ("medium", 0.45));
        assert_eq!(dim("loud"), ("medium", 0.45));
        assert_eq!(dim(" strong "), ("strong", 0.65));
    }

    #[test]
    fn every_choice_comes_back_as_stored() {
        for w in SWATCHES {
            assert_eq!(Choice::decode(&Choice::Look(w).encode(), false), Choice::Look(w));
        }
        assert_eq!(Choice::decode("color:ocean", false).encode(), "color:ocean");
        assert_eq!(Choice::decode("gradient:aurora", false).encode(), "gradient:aurora");
        assert_eq!(Choice::Picture.encode(), "image");
        assert_eq!(Choice::decode("image", true), Choice::Picture);
    }

    #[test]
    fn anything_unknown_or_a_missing_picture_is_the_themes_background() {
        for s in ["color:sky", "gradient:ocean", "color:aurora", "ocean", "picture", "image:x", "color:"] {
            assert_eq!(Choice::decode(s, true), Choice::Theme, "{s}");
        }
        assert_eq!(Choice::decode("image", false), Choice::Theme);
    }

    #[test]
    fn the_veils_grow_stronger() {
        assert!(DIMS.windows(2).all(|pair| pair[0].1 < pair[1].1));
        assert!(DIMS.iter().any(|(id, _)| *id == DEFAULT_DIM));
    }

    fn luminance(rgb: u32) -> f64 {
        let lin = |v: u32| {
            let c = f64::from(v & 0xFF) / 255.0;
            if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(rgb >> 16) + 0.7152 * lin(rgb >> 8) + 0.0722 * lin(rgb)
    }

    fn contrast(a: u32, b: u32) -> f64 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    /// `fg` at 70 % over `bg`: how a row title is drawn.
    fn greyed(fg: u32, bg: u32) -> u32 {
        let ch = |shift: u32| (((fg >> shift) & 0xFF) * 7 + ((bg >> shift) & 0xFF) * 3) / 10;
        (ch(16) << 16) | (ch(8) << 8) | ch(0)
    }

    #[test]
    fn text_stays_readable_on_every_look_in_both_themes() {
        // WCAG AA for normal text, 4.5:1, on every colour of every look (a gradient's colours are its extremes),
        // for a greyed row title: near white on a dark theme, near black on a light one.
        for w in SWATCHES {
            for (text, colors, theme) in [(0xF0_F0F2, w.dark, "dark"), (0x10_1318, w.light, "light")] {
                for &bg in colors {
                    let c = contrast(greyed(text, bg), bg);
                    assert!(c >= 4.5, "{} {theme}: {c}", w.id);
                }
            }
        }
    }

    #[test]
    fn the_kept_part_is_the_centre_at_a_tvs_shape() {
        assert_eq!(kept(3840, 2160), Part { x: 0, y: 0, width: 3840, height: 2160 });
        // A 4:3 photo loses its top and bottom.
        assert_eq!(kept(4000, 3000), Part { x: 0, y: 375, width: 4000, height: 2250 });
        // A panorama loses its sides.
        assert_eq!(kept(6000, 1000), Part { x: 2111, y: 0, width: 1777, height: 1000 });
        // A portrait keeps a band across its middle.
        assert_eq!(kept(1080, 1920), Part { x: 0, y: 656, width: 1080, height: 607 });
        assert_eq!(kept(0, 10), Part { x: 0, y: 0, width: 0, height: 10 });
        assert_eq!(kept(1, 1), Part { x: 0, y: 0, width: 1, height: 1 });
    }

    #[test]
    fn the_stored_copy_is_scaled_down_to_4k_and_never_up() {
        assert_eq!(stored(1920, 1080), (1920, 1080));
        assert_eq!(stored(3840, 2160), (3840, 2160));
        assert_eq!(stored(7680, 4320), (3840, 2160));
        assert_eq!(stored(4000, 2250), (3840, 2160));
        assert_eq!(stored(100, 56), (100, 56));
        let part = kept(8000, 6000);
        assert_eq!(stored(part.width, part.height), (3840, 2160));
    }

    #[test]
    fn a_picture_is_read_scaled_so_its_kept_part_is_what_is_stored() {
        // Small enough already: read as it is, the centre cut out.
        let p = plan(1920, 1080).expect("a plan");
        assert_eq!(p, Plan { scaled: (1920, 1080), part: Part { x: 0, y: 0, width: 1920, height: 1080 } });
        let p = plan(4000, 3000).expect("a plan");
        assert_eq!(p, Plan { scaled: (3840, 2880), part: Part { x: 0, y: 360, width: 3840, height: 2160 } });
        let p = plan(8000, 4000).expect("a plan");
        assert_eq!(p, Plan { scaled: (4320, 2160), part: Part { x: 240, y: 0, width: 3840, height: 2160 } });
        let p = plan(1000, 3000).expect("a plan");
        assert_eq!(p, Plan { scaled: (1000, 3000), part: Part { x: 0, y: 1219, width: 1000, height: 562 } });
        assert_eq!(plan(0, 100), None);
        // The part always lies inside the scaled picture.
        for (w, h) in [(1, 1), (7, 3), (3, 7), (12_345, 6_789), (20_000, 100), (100, 20_000), (3841, 2161)] {
            let p = plan(w, h).expect("a plan");
            assert!(p.part.x + p.part.width <= p.scaled.0 && p.part.y + p.part.height <= p.scaled.1, "{w}x{h}: {p:?}");
            assert!(p.part.width <= MAX_WIDTH && p.part.height <= MAX_HEIGHT, "{w}x{h}: {p:?}");
        }
    }

    #[test]
    fn huge_pictures_are_refused() {
        assert!(!refused(7680, 4320, 20 * 1024 * 1024));
        assert!(refused(30_000, 30_000, 1024));
        assert!(refused(100, 100, MAX_SOURCE_BYTES + 1));
        assert!(!refused(100, 100, MAX_SOURCE_BYTES));
        assert!(refused(u32::MAX, u32::MAX, 0));
    }

    #[test]
    fn a_picture_fills_a_screen_of_any_shape_from_its_centre() {
        assert_eq!(crop(3840, 2160, 1920, 1080), Part { x: 0, y: 0, width: 3840, height: 2160 });
        assert_eq!(crop(3840, 2160, 1000, 1000), Part { x: 840, y: 0, width: 2160, height: 2160 });
        assert_eq!(crop(3840, 2160, 2560, 1080), Part { x: 0, y: 270, width: 3840, height: 1620 });
        assert_eq!(crop(100, 100, 0, 10), Part { x: 0, y: 0, width: 100, height: 100 });
    }
}
