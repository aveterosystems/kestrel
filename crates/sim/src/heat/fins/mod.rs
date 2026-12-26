//! What a heatsink with straight fins gives to the air.
//!
//! Between the fins the air of a sink held upright follows Bar-Cohen and Rohsenow, and of one that lies flat Tari and
//! Mehrtash. Moving air follows Teertstra, as far as it does not go round the sink. Radiation between fins is Shabany's.
//! docs/SIMULATION.md says where each of them was read and what it was held against.

#[cfg(test)]
mod tests;

use super::air::{PRANDTL, black, blend, mean, plate};
use crate::setup::{Air, FinRun, PlateFins, Standing, WindFrom};

/// W/mK of the aluminium that sinks are pressed from: 6061-T6 as Zhang gives it. Handbooks have up to 210 for others,
/// which cools a little better.
const METAL: f64 = 150.0;

/// How a sink is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Held {
    /// The board stands, and the fins run upwards.
    Upright,
    /// The board stands, and the fins run level. No formula covers the air between them, which hardly rises, so in still air
    /// only their outside and what they radiate count. That is too warm: a sink of Zhang's ran 26 % hotter like this than
    /// upright.
    Sideways,
    FinsUp,
    FinsDown,
}

impl Held {
    pub(super) fn of(fins: &PlateFins, air: &Air, down: bool) -> Self {
        match (air.board, fins.run) {
            (Standing::Upright, FinRun::UpDown) => Self::Upright,
            (Standing::Upright, FinRun::Across) => Self::Sideways,
            (Standing::Flat, _) if down => Self::FinsDown,
            (Standing::Flat, _) => Self::FinsUp,
        }
    }
}

/// Metres per second of the wind along the fins. Wind from no known side is taken to blow along them, and wind across
/// them does not count.
fn wind_along(fins: &PlateFins, air: &Air) -> f64 {
    let along = match (air.wind_from, fins.run) {
        (None, _) => true,
        (Some(WindFrom::Top | WindFrom::Bottom), run) => run == FinRun::UpDown,
        (Some(WindFrom::Left | WindFrom::Right), run) => run == FinRun::Across,
    };
    if along { air.speed } else { 0.0 }
}

/// A sink in metres.
struct Fins {
    length: f64,
    high: f64,
    thick: f64,
    gap: f64,
    count: f64,
    base: f64,
    width: f64,
}

impl Fins {
    fn new(p: &PlateFins) -> Self {
        Self {
            length: p.length * 1e-3,
            high: (p.height - p.base) * 1e-3,
            thick: p.fin_thickness * 1e-3,
            gap: p.gap() * 1e-3,
            count: f64::from(p.fins),
            base: p.base * 1e-3,
            width: p.width * 1e-3,
        }
    }
}

/// W/K from the base of a sink to the air, when the base is `rise` kelvin above it. `film` replaces the air's cooling.
pub(super) fn given_off(plates: &PlateFins, air: &Air, held: Held, rise: f64, film: Option<f64>) -> f64 {
    let f = Fins::new(plates);
    let (inside, outside) = match film {
        Some(film) => (film, film),
        None => films(&f, air, held, wind_along(plates, air), rise),
    };
    let channels = f.count - 1.0;
    let radiated = black(air, air.ambient_c + rise);
    let eps = plates.emissivity;
    let between = if eps > 0.0 {
        radiated / ((1.0 - eps) / eps + 1.0 / seen(&f))
    } else {
        0.0
    };
    let efficiency = |film: f64| {
        let m = (2.0 * film / (METAL * f.thick)).sqrt() * f.high;
        if m > 0.0 { m.tanh() / m } else { 1.0 }
    };
    let gap = inside + between;
    let floor = channels * f.gap * f.length * gap;
    let fins = 2.0 * channels * f.high * f.length * gap * efficiency(gap);
    let open = outside + radiated * eps;
    let faces = 2.0 * f.high * f.length * open * efficiency(open);
    let ends = (f.count * f.thick * (f.length + 2.0 * f.high) + 2.0 * f.base * (f.length + f.width)) * radiated * eps;
    let tips = f.count * f.thick * f.length * outside;
    floor + fins + faces + ends + tips
}

/// W/m²K between the fins, and on the outer faces of the first and the last.
fn films(f: &Fins, air: &Air, held: Held, speed: f64, rise: f64) -> (f64, f64) {
    let m = mean(air, rise);
    let on_gap = m.lift * f.gap.powi(3);
    let still = match held {
        Held::Upright => {
            let x = on_gap * f.gap / f.length;
            (576.0 / x.powi(2) + 2.873 / x.sqrt()).powf(-0.5)
        }
        Held::Sideways => 0.0,
        Held::FinsUp => 0.0915 * (on_gap * (f.high / f.length).sqrt() * (f.gap / f.high).powf(0.38)).powf(0.436),
        Held::FinsDown => 0.0149 * on_gap.sqrt(),
    };
    let still = still * m.conduct / f.gap;
    let rising = match held {
        Held::Upright => f.length,
        Held::Sideways => f.width,
        Held::FinsUp | Held::FinsDown => f.high,
    };
    let outer = plate(&m, rising);
    if speed <= 0.0 {
        return (still, outer);
    }
    let inside = speed_between(f, m.viscosity, speed);
    let reynolds = inside * f.gap / m.viscosity * f.gap / f.length;
    let entry = 0.664 * reynolds.sqrt() * PRANDTL.powf(0.33) * (1.0 + 3.65 / reynolds.sqrt()).sqrt();
    let nusselt = ((reynolds * PRANDTL / 2.0).powi(-3) + entry.powi(-3)).powf(-0.33);
    let along = 0.664 * (speed * f.length / m.viscosity).sqrt() * PRANDTL.cbrt() * m.conduct / f.length;
    (blend(still, nusselt * m.conduct / f.gap), blend(outer, along))
}

/// Metres per second between the fins of a sink in open air that comes at `speed`. The air slows down until what it
/// loses in speed pushes the rest through: Simons and Schmidt's balance in a duct without end, with Culham and
/// Muzychka's pressure drop. Everything is over the density of the air.
fn speed_between(f: &Fins, viscosity: f64, speed: f64) -> f64 {
    let open = 1.0 - f.count * f.thick / f.width;
    let ends = 0.42 * (1.0 - open * open) + (1.0 - open * open).powi(2);
    let l = f.gap / f.high;
    let steady = [24.0, -32.527, 46.721, -40.829, 22.954, -6.089];
    let steady = steady.iter().rev().fold(0.0, |sum, c| sum * l + c);
    let across = 2.0 * f.gap;
    let needed = |v: f64| {
        let reynolds = v * across / viscosity;
        let entry = f.length / across / reynolds;
        let rubbing = ((3.44 / entry.sqrt()).powi(2) + steady * steady).sqrt() / reynolds;
        v * v * (1.0 + ends + 4.0 * rubbing * f.length / across)
    };
    let (mut slow, mut fast) = (0.0, speed);
    for _ in 0..40 {
        let v = (slow + fast) / 2.0;
        if needed(v) < speed * speed { slow = v } else { fast = v }
    }
    (slow + fast) / 2.0
}

/// The share of what leaves the gap between two fins that gets out of it.
fn seen(f: &Fins) -> f64 {
    let (high, long) = (f.high / f.gap, f.length / f.gap);
    let slant = (1.0 + long * long).sqrt() - 1.0;
    1.0 - 2.0 * high * slant / (2.0 * high * long + slant)
}

/// K/W that the heat of a part of `under` m² meets in a base while it spreads to fins that give off `given` W/K, up to
/// the hottest point: Lee, Song, Au and Moran.
pub(super) fn spreading(plates: &PlateFins, under: f64, given: f64) -> f64 {
    let whole = plates.length * plates.width * 1e-6;
    let thick = plates.base * 1e-3;
    let [near, far] = [under.min(whole), whole].map(|m2| (m2 / std::f64::consts::PI).sqrt());
    let share = near / far;
    let deep = thick / far;
    let root = std::f64::consts::PI.sqrt();
    let steep = std::f64::consts::PI + 1.0 / (share * root);
    let loss = steep * METAL / (given / whole * far).max(f64::MIN_POSITIVE);
    let bend = (steep * deep).tanh();
    let shape = (bend + loss) / (1.0 + loss * bend);
    // This holds the way straight through the base as well.
    (share * deep + (1.0 - share) * shape) / (std::f64::consts::PI * METAL * near)
}
