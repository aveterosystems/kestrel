//! Colours by lightness, strength and hue, as people see them.

use gpui::{Hsla, Rgba};

pub(crate) fn hex(v: u32) -> Hsla {
    gpui::rgb(v).into()
}

/// OKLCH to sRGB, by Björn Ottosson's matrices, clipped to what a screen can show.
pub(crate) fn oklch(l: f32, c: f32, h: f32) -> Hsla {
    let (a, b) = (c * h.to_radians().cos(), c * h.to_radians().sin());
    let cube = |v: f32| v * v * v;
    let (x, y, z) = (
        cube(l + 0.396_337_78 * a + 0.215_803_76 * b),
        cube(l - 0.105_561_346 * a - 0.063_854_17 * b),
        cube(l - 0.089_484_18 * a - 1.291_485_5 * b),
    );
    let gamma = |v: f32| {
        let v = v.clamp(0., 1.);
        if v <= 0.003_130_8 {
            12.92 * v
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        }
    };
    Rgba {
        r: gamma(4.076_741_7 * x - 3.307_711_6 * y + 0.230_969_94 * z),
        g: gamma(-1.268_438 * x + 2.609_757_4 * y - 0.341_319_4 * z),
        b: gamma(-0.004_196_086_3 * x - 0.703_418_6 * y + 1.707_614_7 * z),
        a: 1.,
    }
    .into()
}

/// The other way: lightness, chroma and hue of an sRGB colour.
pub(crate) fn to_oklch(v: u32) -> (f32, f32, f32) {
    let c = gpui::rgb(v);
    let lin = |v: f32| {
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (lin(c.r), lin(c.g), lin(c.b));
    let x = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let y = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let z = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let l = 0.210_454_26 * x + 0.793_617_8 * y - 0.004_072_047 * z;
    let a = 1.977_998_5 * x - 2.428_592_2 * y + 0.450_593_7 * z;
    let b = 0.025_904_037 * x + 0.782_771_77 * y - 0.808_675_77 * z;
    (l, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.))
}

pub(crate) fn to_hex(c: Hsla) -> u32 {
    let c = Rgba::from(c);
    let b = |v: f32| (v.clamp(0., 1.) * 255.).round() as u32;
    b(c.r) << 16 | b(c.g) << 8 | b(c.b)
}
