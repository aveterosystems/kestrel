//! The copper of a load's supply, from the load to each capacitor, and the impedance all of it gives together.

use std::f64::consts::PI;

use complex_bessel::Complex;
use ecad_model::{Board, Point, to_mm};

use super::planes::planes;
use super::sweep::{Series, frequencies, sweep};
use super::{Curve, Network, NetworkResult, Planes};
use crate::control::Control;
use crate::copper::pad_centre;
use crate::loops::{Loop, NOT_JOINED, inductance};
use crate::setup::Setup;
use crate::stack::{Stack, with_holes};
use crate::{Failure, Problem};

/// The radius of a via where the supply has none, in metres: one of 0.3 mm.
const USUAL_VIA: f64 = 0.15e-3;

/// Works out what the load of a network sees into its supply. The board has to have its copper areas filled.
pub fn impedance(board: &Board, setup: &Setup, asked: &Network, control: &Control) -> Result<NetworkResult, Failure> {
    let stack = Stack::new(&with_holes(board, setup), setup).map_err(Failure::Problems)?;
    let mut through: Vec<_> = asked.capacitors.iter().map(|c| c.passed.clone()).collect();
    through.extend(asked.regulator.passed.clone());
    if through.is_empty() {
        return Err(Failure::Problems(vec![Problem::new(
            "Nothing feeds this load. Add a capacitor between its supply and ground.",
        )]));
    }
    let found = inductance(
        board,
        setup,
        &Loop {
            switches: vec![asked.load.clone()],
            capacitors: through,
        },
        control,
    )
    .map_err(in_own_words)?;
    control.now("Sweeping the frequencies")?;
    let mut copper: Vec<Option<f64>> = found.capacitors.iter().map(|c| c.alone).collect();
    let regulator_copper = asked.regulator.passed.as_ref().and_then(|_| copper.pop().flatten());
    let side = port_side(board, asked);
    let planes = planes(board, &stack, [asked.supply, asked.ground], middle(board, asked), side);
    let joined: Vec<f64> = copper.iter().chain(&[regulator_copper]).flatten().copied().collect();
    let mut result = NetworkResult {
        curve: Curve::default(),
        apart: 1.0 / joined.iter().map(|h| 1.0 / h).sum::<f64>(),
        shared: shared(found.henries, &joined),
        together: found.henries,
        error: found.error,
        trusted_below: planes.as_ref().filter(|p| p.cavity.is_none()).map(|p| p.box_resonance),
        planes,
        copper,
        regulator_copper,
    };
    result.curve = curve(asked, &result);
    Ok(result)
}

impl NetworkResult {
    /// The same copper with other figures for the parts, such as another regulator. It is quick.
    pub fn again(&self, asked: &Network) -> Self {
        Self {
            curve: curve(asked, self),
            ..self.clone()
        }
    }
}

/// The impedance over frequency, with what the copper gave.
fn curve(asked: &Network, copper: &NetworkResult) -> Curve {
    let own = |h: f64| (h - copper.shared).max(0.0);
    let mut branches = vec![];
    for (capacitor, henries) in asked.capacitors.iter().zip(&copper.copper) {
        // One that isn't joined carries nothing, and an endless resistance says so to the sweep.
        branches.push(match henries {
            Some(h) => Series {
                ohms: capacitor.ohms,
                henries: capacitor.henries + own(*h),
                farads: Some(capacitor.farads),
            },
            None => Series {
                ohms: f64::INFINITY,
                henries: 0.0,
                farads: None,
            },
        });
    }
    branches.push(Series {
        ohms: asked.regulator.ohms,
        henries: asked.regulator.henries + copper.regulator_copper.map_or(0.0, own),
        farads: None,
    });
    let hertz = frequencies();
    let planes = copper.planes.as_ref().map(|p| of_planes(p, &hertz));
    sweep(copper.shared, &branches, planes.as_deref(), &hertz)
}

/// The inductance that all paths share, such as the load's own pins and vias: what, put in front of the paths of
/// `alone` less it, side by side, gives what the solver found for all of them at once.
pub(crate) fn shared(together: f64, alone: &[f64]) -> f64 {
    let lowest = alone.iter().copied().fold(f64::INFINITY, f64::min);
    let gives = |common: f64| common + 1.0 / alone.iter().map(|h| 1.0 / (h - common)).sum::<f64>();
    if alone.is_empty() || gives(0.0) >= together {
        return 0.0;
    }
    let (mut low, mut high) = (0.0, lowest);
    for _ in 0..100 {
        let mid = (low + high) / 2.0;
        if gives(mid) < together { low = mid } else { high = mid }
    }
    low
}

/// The impedance of the planes at the load: their cavity, or for planes of another shape their capacitance alone.
fn of_planes(planes: &Planes, hertz: &[f64]) -> Vec<Complex<f64>> {
    match &planes.cavity {
        Some((cavity, port)) => cavity.impedance(port, port, hertz, 1.0),
        None => {
            let held = Complex::new(planes.farads(), -planes.farads() * planes.loss_tangent);
            hertz
                .iter()
                .map(|f| 1.0 / (Complex::new(0.0, 2.0 * PI * f) * held))
                .collect()
        }
    }
}

/// Where the load's supply pins are, on average.
fn middle(board: &Board, asked: &Network) -> Point {
    let Some(part) = board.footprints.get(asked.load.part) else {
        return Point::new(0, 0);
    };
    let pads = asked.load.enters.iter().filter_map(|&n| part.pads.get(n));
    let at: Vec<Point> = pads.map(|pad| pad_centre(part, pad)).collect();
    let count = at.len().max(1) as i64;
    let sum = at.iter().fold((0, 0), |(x, y), p| (x + p.x, y + p.y));
    Point::new(sum.0 / count, sum.1 / count)
}

/// The side of the square that stands for the load's way into the planes: √π times the radius of the supply's vias.
fn port_side(board: &Board, asked: &Network) -> f64 {
    let mut radii: Vec<f64> = board
        .vias
        .iter()
        .filter(|v| v.net == asked.supply && v.drill > 0)
        .map(|v| to_mm(v.drill) * 0.5e-3)
        .collect();
    radii.sort_by(f64::total_cmp);
    let radius = radii.get(radii.len() / 2).copied().unwrap_or(USUAL_VIA);
    PI.sqrt() * radius
}

/// The loop solver's words for copper that joins nothing, as they read for decoupling.
pub(super) fn in_own_words(failure: Failure) -> Failure {
    match failure {
        Failure::Problems(mut all) => {
            for problem in all.iter_mut().filter(|p| p.text == NOT_JOINED) {
                problem.text = "No capacitor is joined to this load by copper. Finish the tracks of its supply and \
                                ground, then run again."
                    .into();
            }
            Failure::Problems(all)
        }
        other => other,
    }
}
