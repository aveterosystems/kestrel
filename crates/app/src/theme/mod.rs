//! The colours of the window, worked out from a scheme.
//!
//! - `looks`: what the user chose: dark or light, a scheme, and the colours of layers
//! - `board_colours`: what else on a board has a colour, and the ready-made ones to start from
//! - `oklch`: colours by lightness, strength and hue, as people see them; `hsv`: colours as a picker lays them out
//! - `restyle`: giving the window new colours

mod board_colours;
mod hsv;
mod looks;
mod oklch;
mod restyle;
#[cfg(test)]
mod tests;

use gpui::{BoxShadow, Hsla, hsla, px};

pub(crate) use board_colours::{BoardColour, ready_made};
pub(crate) use hsv::{Hsv, read_hex};
pub(crate) use looks::{Looks, Mode, SCHEMES, Scheme};
pub(crate) use oklch::{hex, oklch, to_hex, to_oklch};

/// Every colour of the window.
#[derive(Clone, Debug)]
pub(crate) struct Theme {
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
    pub warn: Hsla,
    pub ok: Hsla,
}

impl Theme {
    pub(crate) fn new(looks: &Looks) -> Self {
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
                warn: hex(0xf0a552),
                ok: hex(0x74d19b),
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
                warn: hex(0x9a4b00),
                ok: hex(0x1d6b45),
            }
        }
    }

    /// The hairline edge round panels and controls.
    pub(crate) fn edge(&self) -> Vec<BoxShadow> {
        vec![BoxShadow::new(px(0.), px(0.), self.line).spread_radius(px(1.)).inset()]
    }

    /// The shadow under anything that floats.
    pub(crate) fn lift(&self) -> Vec<BoxShadow> {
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
