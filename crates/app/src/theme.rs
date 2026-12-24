//! Every colour in the window, worked out from a hue, a strength and an accent.

use std::collections::BTreeMap;

use gpui::{BoxShadow, Hsla, Rgba, hsla, px};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::settings::take;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Dark,
    Light,
}

/// The three values a scheme is made of. `chroma` is in thousandths.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scheme {
    pub hue: f32,
    pub chroma: f32,
    pub accent: u32,
}

const fn scheme(hue: f32, chroma: f32, accent: u32) -> Scheme {
    Scheme { hue, chroma, accent }
}

pub const SCHEMES: [(&str, Scheme); 6] = [
    ("Graphite", scheme(262., 8., 0xf0b93a)),
    ("Midnight", scheme(262., 30., 0x7db0ff)),
    ("Forest", scheme(168., 18., 0x79d3a2)),
    ("Plum", scheme(325., 22., 0xe0a3ea)),
    ("Clay", scheme(45., 14., 0xf08a5d)),
    ("Plain", scheme(0., 0., 0xc9ced4)),
];

const DARK_LAYERS: [u32; 8] = [
    0xe2533f, 0x5dbb63, 0xb18af0, 0x35b7cb, 0xe477b5, 0xb2bd40, 0x8a97f7, 0x3f86f2,
];
const LIGHT_LAYERS: [u32; 8] = [
    0xc4472a, 0x2a8a4a, 0x7a4cc2, 0x17809a, 0xb03f7f, 0x667a16, 0x5061c8, 0x1b62c2,
];

/// What the user chose, as it is saved.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Looks {
    pub mode: Mode,
    /// The user's own values, or `None` while a built-in scheme is on.
    pub own: Option<Scheme>,
    pub scheme: String,
    /// Layer colours the user changed, by position in the stack.
    pub dark_layers: BTreeMap<usize, u32>,
    pub light_layers: BTreeMap<usize, u32>,
}

impl Looks {
    pub fn read(v: &Value) -> Self {
        let mut l = Self::default();
        take(v, "mode", &mut l.mode);
        take(v, "own", &mut l.own);
        take(v, "scheme", &mut l.scheme);
        take(v, "dark_layers", &mut l.dark_layers);
        take(v, "light_layers", &mut l.light_layers);
        if let Some(s) = &mut l.own {
            s.hue = s.hue.clamp(0., 360.);
            s.chroma = s.chroma.clamp(0., 50.);
            s.accent &= 0xffffff;
        }
        l
    }

    pub fn scheme(&self) -> Scheme {
        self.own
            .unwrap_or_else(|| SCHEMES.iter().find(|(n, _)| *n == self.scheme).unwrap_or(&SCHEMES[0]).1)
    }

    pub fn my_layers(&mut self) -> &mut BTreeMap<usize, u32> {
        match self.mode {
            Mode::Dark => &mut self.dark_layers,
            Mode::Light => &mut self.light_layers,
        }
    }

    /// The colour of a copper layer. The last layer keeps the bottom's blue on boards of any size.
    pub fn layer(&self, i: usize, count: usize) -> u32 {
        let (mine, stock) = match self.mode {
            Mode::Dark => (&self.dark_layers, DARK_LAYERS),
            Mode::Light => (&self.light_layers, LIGHT_LAYERS),
        };
        mine.get(&i).copied().unwrap_or_else(|| {
            if i > 0 && i + 1 == count {
                stock[7]
            } else if i == 0 {
                stock[0]
            } else {
                stock[1 + (i - 1) % 6]
            }
        })
    }
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub dark: bool,
    pub base: Hsla,
    pub ground: Hsla,
    pub frame: Hsla,
    pub panel: Hsla,
    pub float: Hsla,
    pub field: Hsla,
    pub raised: Hsla,
    pub thumb: Hsla,
    pub line: Hsla,
    pub ink: Hsla,
    pub ink2: Hsla,
    pub ink3: Hsla,
    pub pick: Hsla,
    pub pick_ink: Hsla,
    pub act: Hsla,
    pub act_ink: Hsla,
    pub link: Hsla,
    pub gold: Hsla,
    pub gold_text: Hsla,
    pub err: Hsla,
    pub ok: Hsla,
    pub silk: Hsla,
}

pub fn hex(v: u32) -> Hsla {
    gpui::rgb(v).into()
}

/// OKLCH to sRGB, by Björn Ottosson's matrices, clipped to what a screen can show.
pub fn oklch(l: f32, c: f32, h: f32) -> Hsla {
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
pub fn to_oklch(v: u32) -> (f32, f32, f32) {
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

pub fn to_hex(c: Hsla) -> u32 {
    let c = Rgba::from(c);
    let b = |v: f32| (v.clamp(0., 1.) * 255.).round() as u32;
    b(c.r) << 16 | b(c.g) << 8 | b(c.b)
}

impl Theme {
    pub fn new(looks: &Looks) -> Self {
        let Scheme { hue: h, chroma, accent } = looks.scheme();
        let c = chroma / 1000.;
        let n = |l: f32| oklch(l, c, h);
        if looks.mode == Mode::Dark {
            Self {
                dark: true,
                base: n(0.15),
                ground: n(0.192),
                frame: n(0.3),
                panel: n(0.192),
                float: n(0.222),
                field: n(0.225),
                raised: n(0.245),
                thumb: n(0.29),
                line: n(0.283),
                ink: oklch(0.95, 0.003, h),
                ink2: oklch(0.785, 0.008, h),
                ink3: oklch(0.665, 0.01, h),
                pick: n(0.272),
                pick_ink: hex(0xffffff),
                act: hex(accent),
                act_ink: hex(0x17130a),
                link: hex(0x93c3e8),
                gold: hex(0xf0b93a),
                gold_text: hex(0xf0c766),
                err: hex(0xff7f6b),
                ok: hex(0x74d19b),
                silk: hex(0xd5d9db),
            }
        } else {
            let (al, ac, ah) = to_oklch(accent);
            let paper = oklch(0.992, c * 0.3, h);
            Self {
                dark: false,
                base: n(0.945),
                ground: paper,
                frame: n(0.88),
                panel: paper,
                float: hex(0xffffff),
                field: n(0.968),
                raised: n(0.955),
                thumb: hex(0xffffff),
                line: n(0.905),
                ink: oklch(0.21, 0.01, h),
                ink2: oklch(0.405, 0.012, h),
                ink3: oklch(0.49, 0.012, h),
                pick: n(0.93),
                pick_ink: hex(0x0b0d0f),
                // The accent mixed with black, so it can be read on white.
                act: oklch(al * 0.72, ac * 0.72, ah),
                act_ink: hex(0xffffff),
                link: hex(0x155a91),
                gold: hex(0xe0a21a),
                gold_text: hex(0x7a5200),
                err: hex(0xb3261e),
                ok: hex(0x1d6b45),
                silk: hex(0x5b646c),
            }
        }
    }

    /// The hairline edge round panels and controls.
    pub fn edge(&self) -> Vec<BoxShadow> {
        vec![BoxShadow::new(px(0.), px(0.), self.line).spread_radius(px(1.)).inset()]
    }

    /// The shadow under anything that floats.
    pub fn lift(&self) -> Vec<BoxShadow> {
        let ink = |a| {
            if self.dark {
                hsla(0., 0., 0., a)
            } else {
                Hsla { a, ..hex(0x141e28) }
            }
        };
        let (ring, near, far, blur) = if self.dark {
            (self.frame, ink(0.26), ink(0.5), 48.)
        } else {
            (ink(0.1), ink(0.07), ink(0.18), 44.)
        };
        vec![
            BoxShadow::new(px(0.), px(16.), far).blur_radius(px(blur)),
            BoxShadow::new(px(0.), px(2.), near).blur_radius(px(6.)),
            BoxShadow::new(px(0.), px(0.), ring).spread_radius(px(1.)),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oklch_matches_the_css_figures() {
        // CSS Color 4 gives oklch(0.627955 0.257683 29.2339) for red.
        assert_eq!(to_hex(oklch(0.627955, 0.257683, 29.2339)), 0xff0000);
        // Chrome paints oklch(.192 .008 262), the panel colour, as this.
        let p = to_hex(oklch(0.192, 0.008, 262.));
        for (shift, want) in [(16, 0x12), (8, 0x14), (0, 0x17)] {
            assert!((p >> shift & 0xff).abs_diff(want) <= 1, "{p:06x}");
        }
        for c in [0xf0b93a, 0x3f86f2, 0x155a91] {
            let (l, k, h) = to_oklch(c);
            assert_eq!(to_hex(oklch(l, k, h)), c);
        }
    }

    #[test]
    fn body_text_can_be_read_in_every_scheme() {
        let lum = |c: Hsla| {
            let v = to_hex(c);
            let lin = |v: u32| (v as f32 / 255.).powf(2.2);
            0.2126 * lin(v >> 16 & 255) + 0.7152 * lin(v >> 8 & 255) + 0.0722 * lin(v & 255)
        };
        for (name, scheme) in SCHEMES {
            for mode in [Mode::Dark, Mode::Light] {
                let t = Theme::new(&Looks {
                    mode,
                    own: Some(scheme),
                    ..Default::default()
                });
                for ink in [t.ink, t.ink2, t.ink3, t.link] {
                    let (a, b) = (lum(ink) + 0.05, lum(t.panel) + 0.05);
                    assert!(a.max(b) / a.min(b) > 4.5, "{name} {mode:?} {:06x}", to_hex(ink));
                }
            }
        }
    }

    #[test]
    fn odd_saved_looks_are_put_right() {
        let l = Looks::read(&serde_json::json!({
            "mode": "sepia", "own": {"hue": 9000, "chroma": -4, "accent": 0xffffffffu32}, "light_layers": {"1": 255}
        }));
        assert_eq!(l.mode, Mode::Dark);
        assert_eq!(l.own, Some(scheme(360., 0., 0xffffff)));
        assert_eq!(l.light_layers[&1], 255);
    }
}
