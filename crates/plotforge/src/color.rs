//! Colours, perceptual interpolation and colour maps.
//!
//! Colour maps are interpolated in `OKLab`, so the gradient is perceptually
//! uniform: equal steps in `t` look like equal steps in colour. This is the
//! difference between a viridis that reads correctly in greyscale and a naive
//! RGB ramp that bands.
//!
//! The published viridis/magma/inferno/plasma anchors are approximated by five
//! to nine control points. They are visually faithful and, unlike the original
//! 256-entry tables, small enough to audit; they are **not** bit-identical to
//! matplotlib's tables.

use crate::Error;

/// An 8-bit RGBA colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct Color {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
    /// Alpha channel; 255 is opaque.
    pub a: u8,
}

impl Color {
    /// Opaque black.
    pub const BLACK: Color = Color::rgb(0, 0, 0);
    /// Opaque white.
    pub const WHITE: Color = Color::rgb(255, 255, 255);
    /// Fully transparent black.
    pub const TRANSPARENT: Color = Color::rgba(0, 0, 0, 0);
    /// A muted grey that reads well on light backgrounds.
    pub const GREY: Color = Color::rgb(128, 128, 128);

    /// Build an opaque colour from channels.
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Build a colour with an explicit alpha channel.
    #[must_use]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Parse `#rgb`, `#rrggbb` or `#rrggbbaa` (the leading `#` is optional).
    ///
    /// Invalid input falls back to opaque black so a typo in a label colour can
    /// never panic a render. Use [`Color::try_hex`] when the input is untrusted.
    ///
    /// ```
    /// use plotforge::Color;
    /// assert_eq!(Color::hex("#0072B2"), Color::rgb(0, 114, 178));
    /// assert_eq!(Color::hex("#fff"), Color::rgb(255, 255, 255));
    /// ```
    #[must_use]
    pub fn hex(text: &str) -> Self {
        Self::try_hex(text).unwrap_or(Color::BLACK)
    }

    /// Parse a hex colour.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidInput`] when the string is not a 3-, 6- or
    /// 8-digit hex colour.
    pub fn try_hex(text: &str) -> Result<Self, Error> {
        let text = text.trim().trim_start_matches('#');
        let digit = |c: char| c.to_digit(16).map(|v| v as u8);
        match text.len() {
            3 => {
                let mut it = text.chars();
                let (Some(r), Some(g), Some(b)) = (it.next(), it.next(), it.next()) else {
                    return Err(Error::InvalidInput(format!("bad hex colour `{text}`")));
                };
                let (Some(r), Some(g), Some(b)) = (digit(r), digit(g), digit(b)) else {
                    return Err(Error::InvalidInput(format!("bad hex colour `{text}`")));
                };
                Ok(Color::rgb(r * 17, g * 17, b * 17))
            }
            6 | 8 => {
                let parse = |slice: &str| u8::from_str_radix(slice, 16).ok();
                let r = parse(&text[0..2]);
                let g = parse(&text[2..4]);
                let b = parse(&text[4..6]);
                let a = if text.len() == 8 {
                    parse(&text[6..8])
                } else {
                    Some(255)
                };
                match (r, g, b, a) {
                    (Some(r), Some(g), Some(b), Some(a)) => Ok(Color::rgba(r, g, b, a)),
                    _ => Err(Error::InvalidInput(format!("bad hex colour `{text}`"))),
                }
            }
            _ => Err(Error::InvalidInput(format!("bad hex colour `{text}`"))),
        }
    }

    /// Replace the alpha channel from a `0.0..=1.0` opacity.
    #[must_use]
    pub fn with_alpha(self, alpha: f64) -> Self {
        let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        Self { a, ..self }
    }

    /// Multiply the existing alpha by `factor`.
    #[must_use]
    pub fn fade(self, factor: f64) -> Self {
        let a = (f64::from(self.a) * factor.clamp(0.0, 1.0)).round() as u8;
        Self { a, ..self }
    }

    /// Whether the colour is fully transparent.
    #[must_use]
    pub fn is_transparent(self) -> bool {
        self.a == 0
    }

    /// CSS/SVG representation: `#rrggbb` when opaque, `rgba(...)` otherwise.
    #[must_use]
    pub fn to_css(self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            format!(
                "rgba({},{},{},{:.3})",
                self.r,
                self.g,
                self.b,
                f64::from(self.a) / 255.0
            )
        }
    }

    /// PDF fill/stroke components in `0.0..=1.0`.
    #[must_use]
    pub fn to_pdf_components(self) -> (f64, f64, f64) {
        (
            f64::from(self.r) / 255.0,
            f64::from(self.g) / 255.0,
            f64::from(self.b) / 255.0,
        )
    }

    /// Alpha-composite `self` over `background`.
    ///
    /// ```
    /// use plotforge::Color;
    /// let over = Color::rgba(255, 0, 0, 128).over(Color::WHITE);
    /// assert_eq!(over.a, 255);
    /// assert!(over.g > 120 && over.b > 120);
    /// ```
    #[must_use]
    pub fn over(self, background: Color) -> Color {
        let sa = f64::from(self.a) / 255.0;
        let ba = f64::from(background.a) / 255.0;
        let out_a = sa + ba * (1.0 - sa);
        if out_a <= f64::EPSILON {
            return Color::TRANSPARENT;
        }
        let mix = |fg: u8, bg: u8| {
            let value = (f64::from(fg) * sa + f64::from(bg) * ba * (1.0 - sa)) / out_a;
            value.round().clamp(0.0, 255.0) as u8
        };
        Color::rgba(
            mix(self.r, background.r),
            mix(self.g, background.g),
            mix(self.b, background.b),
            (out_a * 255.0).round() as u8,
        )
    }

    /// Interpolate towards `other` in `OKLab`, including alpha.
    ///
    /// ```
    /// use plotforge::Color;
    /// let mid = Color::BLACK.mix(Color::WHITE, 0.5);
    /// // OKLab's midpoint is darker than sRGB's: perceptual, not naive, mixing.
    /// assert!(mid.r > 90 && mid.r < 110);
    /// ```
    #[must_use]
    pub fn mix(self, other: Color, t: f64) -> Color {
        let t = t.clamp(0.0, 1.0);
        let a = rgb_to_oklab(self);
        let b = rgb_to_oklab(other);
        let lab = [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ];
        let (r, g, bl) = oklab_to_rgb(lab);
        let alpha = f64::from(self.a) + (f64::from(other.a) - f64::from(self.a)) * t;
        Color::rgba(
            (r * 255.0).round().clamp(0.0, 255.0) as u8,
            (g * 255.0).round().clamp(0.0, 255.0) as u8,
            (bl * 255.0).round().clamp(0.0, 255.0) as u8,
            alpha.round().clamp(0.0, 255.0) as u8,
        )
    }

    /// Perceptual lightness in `OKLab` (`0.0` black … `1.0` white).
    #[must_use]
    pub fn lightness(self) -> f64 {
        rgb_to_oklab(self)[0]
    }

    /// Relative luminance (WCAG) in `0.0..=1.0`.
    #[must_use]
    pub fn luminance(self) -> f64 {
        0.2126 * srgb_to_linear(f64::from(self.r) / 255.0)
            + 0.7152 * srgb_to_linear(f64::from(self.g) / 255.0)
            + 0.0722 * srgb_to_linear(f64::from(self.b) / 255.0)
    }

    /// WCAG contrast ratio against `other` (`1.0` … `21.0`).
    #[must_use]
    pub fn contrast_ratio(self, other: Color) -> f64 {
        let a = self.luminance();
        let b = other.luminance();
        let (hi, lo) = if a >= b { (a, b) } else { (b, a) };
        (hi + 0.05) / (lo + 0.05)
    }
}

impl Default for Color {
    fn default() -> Self {
        Color::BLACK
    }
}

fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f64) -> f64 {
    if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn rgb_to_oklab(color: Color) -> [f64; 3] {
    let r = srgb_to_linear(f64::from(color.r) / 255.0);
    let g = srgb_to_linear(f64::from(color.g) / 255.0);
    let b = srgb_to_linear(f64::from(color.b) / 255.0);

    let l = 0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b;
    let m = 0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b;
    let s = 0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b;

    let l = l.cbrt();
    let m = m.cbrt();
    let s = s.cbrt();

    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}

fn oklab_to_rgb(lab: [f64; 3]) -> (f64, f64, f64) {
    let l = lab[0] + 0.396_337_777_4 * lab[1] + 0.215_803_757_3 * lab[2];
    let m = lab[0] - 0.105_561_345_8 * lab[1] - 0.063_854_172_8 * lab[2];
    let s = lab[0] - 0.089_484_177_5 * lab[1] - 1.291_485_548_0 * lab[2];

    let l = l * l * l;
    let m = m * m * m;
    let s = s * s * s;

    let r = 4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s;
    let g = -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s;
    let b = -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s;

    (
        linear_to_srgb(r).clamp(0.0, 1.0),
        linear_to_srgb(g).clamp(0.0, 1.0),
        linear_to_srgb(b).clamp(0.0, 1.0),
    )
}

/// The Okabe–Ito palette: eight colours distinguishable under all common forms
/// of colour-vision deficiency.
pub const OKABE_ITO: [Color; 8] = [
    Color::rgb(0, 0, 0),
    Color::rgb(230, 159, 0),
    Color::rgb(86, 180, 233),
    Color::rgb(0, 158, 115),
    Color::rgb(240, 228, 66),
    Color::rgb(0, 114, 178),
    Color::rgb(213, 94, 0),
    Color::rgb(204, 121, 167),
];

/// A continuous colour map.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ColorMap {
    /// Perceptually uniform, colour-blind safe (approximation).
    #[default]
    Viridis,
    /// Perceptually uniform, colour-blind safe (approximation).
    Cividis,
    /// Black through purple and red to pale yellow.
    Magma,
    /// Black through purple, red and orange to yellow.
    Inferno,
    /// Dark blue through magenta and orange to yellow.
    Plasma,
    /// Diverging blue–white–red.
    RdBu,
    /// Greyscale.
    Greys,
}

static VIRIDIS: [(f64, Color); 5] = [
    (0.0, Color::rgb(68, 1, 84)),
    (0.25, Color::rgb(59, 82, 139)),
    (0.5, Color::rgb(33, 145, 140)),
    (0.75, Color::rgb(94, 201, 98)),
    (1.0, Color::rgb(253, 231, 37)),
];
static CIVIDIS: [(f64, Color); 5] = [
    (0.0, Color::rgb(0, 32, 76)),
    (0.25, Color::rgb(42, 78, 121)),
    (0.5, Color::rgb(86, 124, 143)),
    (0.75, Color::rgb(164, 166, 129)),
    (1.0, Color::rgb(255, 235, 86)),
];
static MAGMA: [(f64, Color); 5] = [
    (0.0, Color::rgb(0, 0, 4)),
    (0.25, Color::rgb(81, 18, 124)),
    (0.5, Color::rgb(183, 55, 121)),
    (0.75, Color::rgb(252, 137, 97)),
    (1.0, Color::rgb(252, 253, 191)),
];
static INFERNO: [(f64, Color); 5] = [
    (0.0, Color::rgb(0, 0, 4)),
    (0.25, Color::rgb(87, 16, 110)),
    (0.5, Color::rgb(188, 55, 84)),
    (0.75, Color::rgb(249, 142, 9)),
    (1.0, Color::rgb(252, 255, 164)),
];
static PLASMA: [(f64, Color); 5] = [
    (0.0, Color::rgb(13, 8, 135)),
    (0.25, Color::rgb(126, 3, 168)),
    (0.5, Color::rgb(204, 71, 120)),
    (0.75, Color::rgb(248, 149, 64)),
    (1.0, Color::rgb(240, 249, 33)),
];
static RDBU: [(f64, Color); 5] = [
    (0.0, Color::rgb(103, 0, 31)),
    (0.25, Color::rgb(214, 96, 77)),
    (0.5, Color::rgb(247, 247, 247)),
    (0.75, Color::rgb(103, 168, 209)),
    (1.0, Color::rgb(5, 48, 97)),
];
static GREYS: [(f64, Color); 2] = [
    (0.0, Color::rgb(250, 250, 250)),
    (1.0, Color::rgb(20, 20, 20)),
];

impl ColorMap {
    /// Human-readable name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            ColorMap::Viridis => "viridis",
            ColorMap::Cividis => "cividis",
            ColorMap::Magma => "magma",
            ColorMap::Inferno => "inferno",
            ColorMap::Plasma => "plasma",
            ColorMap::RdBu => "RdBu",
            ColorMap::Greys => "Greys",
        }
    }

    /// Control points as `(position, colour)`, ascending.
    #[must_use]
    pub fn stops(self) -> &'static [(f64, Color)] {
        match self {
            ColorMap::Viridis => &VIRIDIS,
            ColorMap::Cividis => &CIVIDIS,
            ColorMap::Magma => &MAGMA,
            ColorMap::Inferno => &INFERNO,
            ColorMap::Plasma => &PLASMA,
            ColorMap::RdBu => &RDBU,
            ColorMap::Greys => &GREYS,
        }
    }

    /// Sample the map at `t`, clamped to `0.0..=1.0`.
    ///
    /// ```
    /// use plotforge::{Color, ColorMap};
    /// let start = ColorMap::Viridis.sample(0.0);
    /// assert_eq!(start, Color::rgb(68, 1, 84));
    /// assert_eq!(ColorMap::Viridis.sample(2.0), ColorMap::Viridis.sample(1.0));
    /// ```
    #[must_use]
    pub fn sample(self, t: f64) -> Color {
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let stops = self.stops();
        if t <= stops[0].0 {
            return stops[0].1;
        }
        for pair in stops.windows(2) {
            let (x0, c0) = pair[0];
            let (x1, c1) = pair[1];
            if t <= x1 {
                let span = x1 - x0;
                let local = if span.abs() < 1e-12 {
                    0.0
                } else {
                    (t - x0) / span
                };
                return c0.mix(c1, local);
            }
        }
        stops[stops.len() - 1].1
    }

    /// Sample with alpha, for `alpha` blending in a heatmap.
    #[must_use]
    pub fn sample_alpha(self, t: f64, alpha: f64) -> Color {
        self.sample(t).with_alpha(alpha)
    }
}

/// How a value maps onto a colour map.
///
/// The norm turns a value inside a range into the `0.0..=1.0` coordinate that
/// [`ColorMap::sample`] expects. The default is linear.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ColorNorm {
    /// Straight linear mapping.
    #[default]
    Linear,
    /// Base-10 logarithmic mapping.
    ///
    /// Equal ratios in value give equal steps in colour. The range limits must
    /// be positive, and a non-positive value has no colour (matching
    /// matplotlib's `LogNorm`, which masks it).
    Log,
}

impl ColorNorm {
    /// Normalise `value` to `0.0..=1.0` over the range `low..=high`.
    ///
    /// Values outside the range clamp to `0.0` or `1.0`. A zero-width range
    /// maps to `0.5`, which is what the marks have always drawn for a constant
    /// field. A log norm returns `None` for a non-positive value or limit, and
    /// for non-finite input.
    ///
    /// ```
    /// use plotforge::ColorNorm;
    /// assert_eq!(ColorNorm::Linear.normalize(5.0, 0.0, 10.0), Some(0.5));
    /// assert_eq!(ColorNorm::Log.normalize(10.0, 1.0, 100.0), Some(0.5));
    /// assert_eq!(ColorNorm::Log.normalize(0.0, 1.0, 100.0), None);
    /// ```
    #[must_use]
    pub fn normalize(self, value: f64, low: f64, high: f64) -> Option<f64> {
        if !(value.is_finite() && low.is_finite() && high.is_finite()) {
            return None;
        }
        match self {
            ColorNorm::Linear => {
                let span = high - low;
                let t = if span.abs() < 1e-15 {
                    0.5
                } else {
                    (value - low) / span
                };
                Some(t.clamp(0.0, 1.0))
            }
            ColorNorm::Log => {
                if value <= 0.0 || low <= 0.0 || high <= 0.0 {
                    return None;
                }
                let t0 = low.log10();
                let t1 = high.log10();
                let span = t1 - t0;
                let t = if span.abs() < 1e-15 {
                    0.5
                } else {
                    (value.log10() - t0) / span
                };
                Some(t.clamp(0.0, 1.0))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_norm_maps_linear_and_log() {
        assert_eq!(ColorNorm::Linear.normalize(5.0, 0.0, 10.0), Some(0.5));
        assert_eq!(ColorNorm::Linear.normalize(-5.0, 0.0, 10.0), Some(0.0));
        assert_eq!(ColorNorm::Linear.normalize(15.0, 0.0, 10.0), Some(1.0));
        assert_eq!(ColorNorm::Linear.normalize(3.0, 3.0, 3.0), Some(0.5));
        let t = ColorNorm::Log.normalize(10.0, 1.0, 1000.0).unwrap();
        assert!((t - 1.0 / 3.0).abs() < 1e-12);
        assert_eq!(ColorNorm::Log.normalize(0.0, 1.0, 1000.0), None);
        assert_eq!(ColorNorm::Log.normalize(-2.0, 1.0, 1000.0), None);
        assert_eq!(ColorNorm::Log.normalize(10.0, 0.0, 10.0), None);
        assert_eq!(ColorNorm::Log.normalize(f64::NAN, 1.0, 10.0), None);
        assert_eq!(ColorNorm::Log.normalize(5.0, 5.0, 5.0), Some(0.5));
    }

    #[test]
    fn hex_parsing() {
        assert_eq!(Color::hex("#000000"), Color::BLACK);
        assert_eq!(Color::hex("ffffff"), Color::WHITE);
        assert_eq!(Color::hex("#f00"), Color::rgb(255, 0, 0));
        assert_eq!(Color::hex("#ff000080").a, 128);
        assert_eq!(Color::hex("nope"), Color::BLACK);
        assert!(Color::try_hex("nope").is_err());
    }

    #[test]
    fn css_round_trip() {
        assert_eq!(Color::rgb(1, 2, 3).to_css(), "#010203");
        assert!(
            Color::rgba(1, 2, 3, 128)
                .to_css()
                .starts_with("rgba(1,2,3,0.502")
        );
    }

    #[test]
    fn alpha_compositing() {
        let red_half = Color::rgba(255, 0, 0, 128);
        let over_white = red_half.over(Color::WHITE);
        assert_eq!(over_white.a, 255);
        assert_eq!(over_white.r, 255);
        assert!(over_white.g > 120 && over_white.g < 140);
        assert_eq!(Color::TRANSPARENT.over(Color::WHITE), Color::WHITE);
    }

    #[test]
    fn oklab_known_values() {
        // OKLab of sRGB white is (1, 0, 0) by construction.
        let lab = rgb_to_oklab(Color::WHITE);
        assert!((lab[0] - 1.0).abs() < 1e-6);
        assert!(lab[1].abs() < 1e-6 && lab[2].abs() < 1e-6);
        let black = rgb_to_oklab(Color::BLACK);
        assert!(black[0].abs() < 1e-9);
        // Red is far more chromatic than grey in OKLab.
        let red = rgb_to_oklab(Color::rgb(255, 0, 0));
        assert!(red[1] > 0.2);
    }

    #[test]
    fn mixing_endpoints_is_exact() {
        let a = Color::rgb(12, 34, 56);
        let b = Color::rgb(200, 100, 50);
        assert_eq!(a.mix(b, 0.0), a);
        assert_eq!(a.mix(b, 1.0), b);
    }

    #[test]
    fn contrast_ratio_is_symmetric() {
        let ratio = Color::BLACK.contrast_ratio(Color::WHITE);
        assert!((ratio - 21.0).abs() < 0.01);
        assert!((ratio - Color::WHITE.contrast_ratio(Color::BLACK)).abs() < 1e-12);
    }

    #[test]
    fn colormap_endpoints_and_clamping() {
        for map in [
            ColorMap::Viridis,
            ColorMap::Magma,
            ColorMap::Inferno,
            ColorMap::Plasma,
            ColorMap::RdBu,
            ColorMap::Greys,
            ColorMap::Cividis,
        ] {
            let stops = map.stops();
            assert_eq!(map.sample(0.0), stops[0].1, "{}", map.name());
            assert_eq!(map.sample(1.0), stops[stops.len() - 1].1, "{}", map.name());
            assert_eq!(map.sample(-1.0), map.sample(0.0));
            assert_eq!(map.sample(2.0), map.sample(1.0));
            assert_eq!(map.sample(f64::NAN), map.sample(0.0));
        }
    }

    #[test]
    fn viridis_gets_lighter() {
        // Perceptually uniform maps rise in lightness over their whole range.
        assert!(
            ColorMap::Viridis.sample(1.0).lightness() > ColorMap::Viridis.sample(0.0).lightness()
        );
        for step in 0..10 {
            let a = ColorMap::Viridis.sample(f64::from(step) / 10.0);
            let b = ColorMap::Viridis.sample(f64::from(step + 1) / 10.0);
            assert!(b.lightness() >= a.lightness() - 1e-9, "step {step}");
        }
    }

    #[test]
    fn okabe_ito_has_eight_distinct_colours() {
        for (i, first) in OKABE_ITO.iter().enumerate() {
            for second in OKABE_ITO.iter().skip(i + 1) {
                assert_ne!(first, second);
            }
        }
    }
}
