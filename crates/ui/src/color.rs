//! Colour helpers: hex conversion, blending and WCAG contrast.
//!
//! All arithmetic happens on gamma-encoded sRGB [`Rgba`] values, the space the
//! design file speaks in, so a token mixed here matches the same mix in the
//! mock-up.

use gpui_kit::{Hsla, Rgba, rgb, rgba};

/// An opaque colour from a `0xRRGGBB` literal.
pub fn hex(value: u32) -> Hsla {
    rgb(value).into()
}

/// A colour with alpha from a `0xRRGGBBAA` literal.
pub fn hexa(value: u32) -> Hsla {
    rgba(value).into()
}

/// `color` with its alpha replaced by `alpha`.
pub fn with_alpha(color: Hsla, alpha: f32) -> Hsla {
    Hsla { a: alpha, ..color }
}

/// Linear interpolation between `from` and `to` in sRGB; `amount` 0 is `from`, 1 is `to`.
pub fn mix(from: Hsla, to: Hsla, amount: f32) -> Hsla {
    let (a, b) = (Rgba::from(from), Rgba::from(to));
    let t = amount.clamp(0.0, 1.0);
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    Rgba {
        r: lerp(a.r, b.r),
        g: lerp(a.g, b.g),
        b: lerp(a.b, b.b),
        a: lerp(a.a, b.a),
    }
    .into()
}

/// Composites a possibly translucent `top` colour over an opaque `bottom` one.
pub fn over(top: Hsla, bottom: Hsla) -> Hsla {
    let alpha = top.a.clamp(0.0, 1.0);
    let opaque_top = with_alpha(top, 1.0);
    with_alpha(mix(bottom, opaque_top, alpha), bottom.a)
}

/// An opaque colour from OKLCH: perceived lightness 0–1, chroma, and hue in
/// degrees. Equal lightness looks equally bright whatever the hue, which HSL
/// doesn't manage. Chroma the screen can't show is brought down to what it can.
pub fn oklch(lightness: f32, chroma: f32, hue: f32) -> Hsla {
    let (sin, cos) = hue.to_radians().sin_cos();
    let linear = |chroma: f32| {
        let (a, b) = (chroma * cos, chroma * sin);
        let l = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
        let m = (lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
        let s = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
        [
            4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
            -1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s,
            -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
        ]
    };
    let mut chroma = chroma;
    while chroma > 0. && linear(chroma).iter().any(|v| !(-0.001..=1.001).contains(v)) {
        chroma -= 0.004;
    }
    let [r, g, b] = linear(chroma.max(0.)).map(|v| {
        let v = v.clamp(0., 1.);
        if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        }
    });
    Rgba { r, g, b, a: 1. }.into()
}

/// The OKLCH lightness, chroma and hue (degrees) of a colour; see [`oklch`].
pub fn to_oklch(color: Rgba) -> (f32, f32, f32) {
    let linear = |v: f32| {
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (linear(color.r), linear(color.g), linear(color.b));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
    let b = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
    (
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        a.hypot(b),
        b.atan2(a).to_degrees().rem_euclid(360.),
    )
}

/// WCAG 2.x relative luminance of an opaque colour.
pub fn relative_luminance(color: Hsla) -> f32 {
    let c = Rgba::from(color);
    let channel = |v: f32| {
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
}

/// WCAG 2.x contrast ratio between two opaque colours, from 1 to 21.
pub fn contrast_ratio(a: Hsla, b: Hsla) -> f32 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (light, dark) = if la > lb { (la, lb) } else { (lb, la) };
    (light + 0.05) / (dark + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn oklch_round_trips_and_stays_on_screen() {
        for value in [0xC0392B, 0x1E8449, 0x2255CC, 0xF4D03F, 0x808080] {
            let (l, c, h) = to_oklch(hex(value).into());
            let (a, b) = (Rgba::from(oklch(l, c, h)), Rgba::from(hex(value)));
            assert!(
                approx(a.r, b.r) && approx(a.g, b.g) && approx(a.b, b.b),
                "{value:06x}"
            );
        }
        // Far more colour than any screen has still comes out as that hue.
        let (_, _, hue) = to_oklch(oklch(0.8, 0.5, 260.).into());
        assert!((hue - 260.).abs() < 3., "{hue}");
    }

    #[test]
    fn contrast_of_black_on_white_is_21() {
        assert!(approx(contrast_ratio(hex(0x000000), hex(0xFFFFFF)), 21.0));
        assert!(approx(contrast_ratio(hex(0xFFFFFF), hex(0xFFFFFF)), 1.0));
    }

    #[test]
    fn ink_on_window_passes_aa() {
        assert!(contrast_ratio(hex(0x241E2B), hex(0xFFFFFF)) > 15.0);
        assert!(contrast_ratio(hex(0x6B6475), hex(0xFFFFFF)) >= 4.5);
    }

    #[test]
    fn mix_endpoints_and_midpoint() {
        let (black, white) = (hex(0x000000), hex(0xFFFFFF));
        assert_eq!(Rgba::from(mix(black, white, 0.0)), Rgba::from(black));
        let mid = Rgba::from(mix(black, white, 0.5));
        assert!(approx(mid.r, 0.5) && approx(mid.g, 0.5) && approx(mid.b, 0.5));
    }

    #[test]
    fn over_composites_alpha() {
        let half_black = hexa(0x00000080);
        let result = Rgba::from(over(half_black, hex(0xFFFFFF)));
        assert!(approx(result.r, 0.5));
        assert!(approx(result.a, 1.0));
    }
}
