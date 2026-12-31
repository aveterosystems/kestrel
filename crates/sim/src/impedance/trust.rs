//! What an answer assumes, and how far it holds.

use std::f64::consts::{PI, TAU};
use std::ops::Range;

use ecad_model::LayerId;

use super::modes::Mode;
use super::section::{Section, Strip};
use super::shape::Shape;
use super::stackup::Stackup;
use super::{ELECTRIC, LIGHT, MAGNETIC};

/// How much the impedance or the delay may move with frequency before the range ends.
const DRIFT: f64 = 0.01;

/// How far an answer can be trusted.
#[derive(Clone, Debug, PartialEq)]
pub struct Trust {
    /// How much the impedance moves when the grid is made twice as fine, as a share of it. The
    /// answer is that of the fine grid, whose own error is smaller.
    pub grid_error: f64,
    /// Frequencies between which the impedance and the delay stay within about 1 % of the answer.
    /// Below, the field inside the copper raises both, as [`Mode::at`] shows. Above, the wave no
    /// longer fits the picture.
    pub hertz: Range<f64>,
    /// What was taken for granted, in words for the user.
    pub assumptions: Vec<String>,
}

impl Default for Trust {
    fn default() -> Self {
        Self {
            grid_error: 0.0,
            hertz: 0.0..f64::INFINITY,
            assumptions: vec![],
        }
    }
}

impl Trust {
    pub(super) fn new(stack: &Stackup, section: &Section, shape: &Shape, line: &Mode, grid_error: f64) -> Self {
        let highest = spreading(shape, line).min(overmoded(shape));
        Self {
            grid_error,
            hertz: slowest(line).min(highest)..highest,
            assumptions: assumptions(stack, section),
        }
    }
}

/// Where the field inside the copper adds the drift allowed. It adds as much reactance as the skin
/// has resistance, and impedance follows the root of the reactance.
fn slowest(line: &Mode) -> f64 {
    let (mut low, mut high) = (1e3f64, 1e13f64);
    for _ in 0..50 {
        let middle = (low * high).sqrt();
        if line.losses.drag(middle) > 2.0 * DRIFT {
            low = middle
        } else {
            high = middle
        }
    }
    high
}

/// Where the field has drawn into the insulation by the drift allowed, by the dispersion formula of
/// Hammerstad and Jensen (1980). It is made for microstrip, and never comes for a uniform filling.
fn spreading(shape: &Shape, line: &Mode) -> f64 {
    let still = line.permittivity;
    let share = 2.0 * DRIFT * still / (shape.permittivity - still).max(1e-9);
    if share >= 1.0 {
        return f64::INFINITY;
    }
    let turn = line.impedance / (2.0 * MAGNETIC * shape.apart);
    let space = (MAGNETIC / ELECTRIC).sqrt();
    let pull = PI * PI / 12.0 * (shape.permittivity - 1.0) / still * (TAU * line.impedance / space).sqrt();
    turn * (share / (1.0 - share) / pull).sqrt()
}

/// A third of the frequency at which a wave can stand across the line.
fn overmoded(shape: &Shape) -> f64 {
    LIGHT / shape.permittivity.sqrt() / (2.0 * shape.width + PI * shape.apart) / 3.0
}

fn assumptions(stack: &Stackup, section: &Section) -> Vec<String> {
    let mut out = vec!["Assumes a straight, uniform line over solid planes.".to_string()];
    let on = |layer: LayerId| section.tracks.iter().any(|t: &Strip| t.layer == layer);
    let outer = [stack.copper.first(), stack.copper.last()];
    let masked = outer
        .iter()
        .zip(&stack.masks)
        .find_map(|(copper, mask)| mask.filter(|_| copper.is_some_and(|c| on(c.id))));
    if let Some(mask) = masked.filter(|_| section.masked) {
        out.push(format!(
            "Solder mask is {:.0} µm everywhere. Real mask is thinner at track edges.",
            mask.thickness * 1e6
        ));
    }
    if stack
        .copper
        .iter()
        .any(|c| on(c.id) && outer.iter().flatten().all(|o| o.id != c.id))
    {
        out.push(
            "Inner track gaps are filled with average prepreg. Pure resin there would raise pair impedance by 1 \
                to 2 %."
                .into(),
        );
    }
    out.extend(about_stackup(stack));
    out
}

/// What holds for any line on this board.
pub(super) fn about_stackup(stack: &Stackup) -> Vec<String> {
    let mut out = vec![
        "Uses stackup thicknesses. Dielectric constants are the same at every frequency unless a sheet uses the \
            wideband model. Glass weave isn't modelled."
            .to_string(),
        "Copper at 20 °C. Loss rises about 0.2 % per kelvin.".into(),
        if stack.taper > 0.0 {
            format!(
                "Widths are at the base of the track. Etching narrows each side by {:.0} % of the copper \
                    thickness at the top.",
                stack.taper * 100.0
            )
        } else {
            "Assumes tracks with vertical sides.".into()
        },
    ];
    out.extend(stack.notes.iter().cloned());
    out
}
