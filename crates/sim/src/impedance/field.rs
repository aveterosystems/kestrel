//! The electrostatic field of a cross-section, by the method of moments.
//!
//! Every face carries an unknown charge: on copper the charge that brings it to its voltage, and on
//! insulation the charge its polarisation leaves there (Wei, Harrington, Mautz and Sarkar, IEEE
//! Trans. MTT 32, 1984). All of it then acts as if in empty space, where the field of a straight
//! panel is known exactly, so faces may lie at any angle and only faces need panels, not space.

use std::f64::consts::PI;

use super::ELECTRIC;
use super::dense::{Factors, Square};
use super::floating;
use super::panels::{Panel, panels};
use super::place::Spot;
use super::shape::{Face, Shape};
use super::stackup::Medium;

/// What one grid says about a shape.
pub(super) struct Field {
    /// Farads per metre.
    pub capacitance: Square,
    /// The same with air in place of all insulation.
    pub in_air: Square,
    /// What insulation loses, in siemens per metre for each radian per second.
    pub leakage: Square,
    /// How capacitance grows with the spread of laminates that change with frequency, in farads per metre for each
    /// neper of [`spread`](super::laminate::spread).
    pub dispersion: Square,
    pub crowding: Vec<Crowding>,
}

/// How currents share copper of one kind once they keep to its skin. Times the resistance of a
/// square of skin, it is the resistance matrix.
pub(super) struct Crowding {
    pub track: Option<usize>,
    pub roughness: f64,
    pub shape: Square,
}

/// Charges on every panel, over the electric constant, for each track in turn at one volt.
struct Charges(Vec<Vec<f64>>);

/// `None` when the equations have no answer.
pub(super) fn solve(shape: &Shape, fineness: f64) -> Option<Field> {
    // Copper first, because its equations by themselves are those of the same copper in air.
    let mut all = panels(shape, fineness);
    all.sort_by_key(|p| !is_copper(shape, p));
    let copper = &all[..all.partition_point(|p| is_copper(shape, p))];
    let [charges, lost, swayed, air_charges] = charges(shape, &all, copper.len())?;
    let track = |p: &Panel| match shape.edges[p.edge].face {
        Face::Copper { track, outside, .. } => Some((track?, outside)),
        Face::Insulation { .. } => None,
    };
    let count = shape.conductors();
    let sum = |panels: &[Panel], weigh: &dyn Fn(usize, usize, Medium) -> f64| {
        let mut out = Square::zero(count);
        for (k, p) in panels.iter().enumerate() {
            if let Some((track, outside)) = track(p) {
                for drive in 0..count {
                    out.row_mut(track)[drive] += ELECTRIC * p.length * weigh(drive, k, outside);
                }
            }
        }
        out.symmetric()
    };
    // Only the free charge counts, which is the whole charge times the dielectric constant.
    let capacitance = sum(&all, &|drive, k, m| m.permittivity * charges.0[drive][k]);
    // Each is how capacitance changes when every dielectric constant moves by its own share.
    let leakage = sum(&all, &|drive, k, m| {
        m.permittivity * (m.loss_tangent * charges.0[drive][k] + lost.0[drive][k])
    });
    let dispersion = sum(&all, &|drive, k, m| {
        m.slope * charges.0[drive][k] + m.permittivity * swayed.0[drive][k]
    });
    let in_air = sum(copper, &|drive, k, _| air_charges.0[drive][k]);
    let crowding = crowding(shape, copper, &air_charges, &in_air)?;
    let field = Field {
        capacitance,
        in_air,
        leakage,
        dispersion,
        crowding,
    };
    floating::without_charge(field, shape.direct.len())
}

fn is_copper(shape: &Shape, panel: &Panel) -> bool {
    matches!(shape.edges[panel.edge].face, Face::Copper { .. })
}

/// The charges, how they change along with each dielectric constant times its loss tangent, the same
/// along with the slope of each laminate, and those on copper alone in air.
fn charges(shape: &Shape, panels: &[Panel], copper: usize) -> Option<[Charges; 4]> {
    let factors = Factors::new(equations(shape, panels, copper), copper + 1)?;
    // The far voltage stands between the charges on copper and those on insulation.
    let solve = |mut right: Vec<f64>| {
        right.insert(copper, 0.0);
        let mut found = factors.solve(&right);
        found.remove(copper);
        found
    };
    let mut out = [const { Charges(vec![]) }; 4];
    for drive in 0..shape.conductors() {
        let at_one_volt = |p: &Panel| match shape.edges[p.edge].face {
            Face::Copper { track, .. } if track == Some(drive) => 1.0,
            _ => 0.0,
        };
        let found = solve(panels.iter().map(at_one_volt).collect());
        let change = |along: fn(f64, Medium) -> f64| {
            let one = |(p, charge): (&Panel, &f64)| -charge * moved(shape, p, along);
            solve(panels.iter().zip(&found).map(one).collect())
        };
        out[1].0.push(change(|e, m| e * m.loss_tangent));
        out[2].0.push(change(|_, m| m.slope));
        out[3].0.push(solve(panels[..copper].iter().map(at_one_volt).collect()));
        out[0].0.push(found);
    }
    Some(out)
}

/// The two dielectric constants at a face, kept apart so that a face where only the loss changes
/// still has a charge to follow.
fn sides(left: Medium, right: Medium) -> (f64, f64) {
    let (l, r) = (left.permittivity, right.permittivity);
    if (l - r).abs() < 1e-6 { (l + 1e-6, r) } else { (l, r) }
}

/// How the equation of a panel changes, for a charge of one on it, when each dielectric constant
/// moves by `along` of it.
fn moved(shape: &Shape, panel: &Panel, along: fn(f64, Medium) -> f64) -> f64 {
    let Face::Insulation { left, right } = shape.edges[panel.edge].face else {
        return 0.0;
    };
    let (l, r) = sides(left, right);
    let (dl, dr) = (along(l, left), along(r, right));
    // The field across the face follows from the charge, by the equation of the face itself.
    (dl + dr) / 2.0 - (dl - dr) * (l + r) / (2.0 * (l - r))
}

/// One row for each panel, and one after those on copper that keeps the whole charge at zero. The
/// unknown in that place is the voltage far away.
fn equations(shape: &Shape, panels: &[Panel], copper: usize) -> Square {
    let mut out = Square::zero(panels.len() + 1);
    let place = |i: usize| i + usize::from(i >= copper);
    for (i, target) in panels.iter().enumerate() {
        let row = out.row_mut(place(i));
        match shape.edges[target.edge].face {
            Face::Copper { .. } => {
                for (j, source) in panels.iter().enumerate() {
                    row[place(j)] = voltage(source, target.middle);
                }
                row[copper] = 1.0;
            }
            Face::Insulation { left, right } => {
                let (l, r) = sides(left, right);
                let across = [-target.along[1], target.along[0]];
                // A flat panel makes no field across itself at its middle.
                for (j, source) in panels.iter().enumerate().filter(|(j, _)| *j != i) {
                    let e = push(source, target.middle);
                    row[place(j)] = (l - r) * (e[0] * across[0] + e[1] * across[1]);
                }
                row[place(i)] = (l + r) / 2.0;
            }
        }
    }
    let lengths = out.row_mut(copper);
    for (j, p) in panels.iter().enumerate() {
        lengths[place(j)] = p.length;
    }
    out
}

/// Where a point is as a panel sees it: along from its start and from its end, and off its line.
fn seen(panel: &Panel, at: Spot) -> [f64; 3] {
    let (x, y) = (at[0] - panel.from[0], at[1] - panel.from[1]);
    let along = x * panel.along[0] + y * panel.along[1];
    let off = y * panel.along[0] - x * panel.along[1];
    [along, along - panel.length, off]
}

/// Voltage at a point from an even charge of one on a panel, over the electric constant.
fn voltage(panel: &Panel, at: Spot) -> f64 {
    let [start, end, off] = seen(panel, at);
    let part = |u: f64| {
        let far = u * u + off * off;
        let log = if far > 0.0 { u * far.ln() / 2.0 } else { 0.0 };
        let angle = if off == 0.0 { 0.0 } else { off * (u / off).atan() };
        log - u + angle
    };
    (part(end) - part(start)) / (2.0 * PI)
}

/// The electric field at a point from the same charge.
fn push(panel: &Panel, at: Spot) -> Spot {
    let [start, end, off] = seen(panel, at);
    let along = ((start * start + off * off) / (end * end + off * off)).ln() / 2.0;
    let across = if off == 0.0 {
        0.0
    } else {
        (start / off).atan() - (end / off).atan()
    };
    let [dx, dy] = panel.along;
    [
        (along * dx - across * dy) / (2.0 * PI),
        (along * dy + across * dx) / (2.0 * PI),
    ]
}

/// Skin currents lie as the charge does in air. This squares and sums them, for one ampere on each
/// track in turn.
fn crowding(shape: &Shape, copper: &[Panel], charges: &Charges, in_air: &Square) -> Option<Vec<Crowding>> {
    let count = shape.conductors();
    let share = in_air.scaled(1.0 / ELECTRIC).inverse()?;
    let mut out: Vec<Crowding> = Vec::new();
    for (k, panel) in copper.iter().enumerate() {
        let Face::Copper {
            track,
            roughness,
            corners,
            ..
        } = shape.edges[panel.edge].face
        else {
            continue;
        };
        let drives: Vec<f64> = (0..count)
            .map(|i| (0..count).map(|j| share.at(j, i) * charges.0[j][k]).sum())
            .collect();
        let known = out.iter().position(|c| c.track == track && c.roughness == roughness);
        let place = known.unwrap_or_else(|| {
            out.push(Crowding {
                track,
                roughness,
                shape: Square::zero(count),
            });
            out.len() - 1
        });
        let weight = panel.length * at_corner(panel, corners);
        for i in 0..count {
            for (cell, other) in out[place].shape.row_mut(i).iter_mut().zip(&drives) {
                *cell += weight * drives[i] * other;
            }
        }
    }
    Some(out)
}

/// The mean square over the square of the mean, for a panel that ends in a corner. Charge there
/// grows as a known power of the distance.
fn at_corner(panel: &Panel, corners: [Option<f64>; 2]) -> f64 {
    let factor = |angle: Option<f64>| {
        let power = PI / (2.0 * PI - angle?) - 1.0;
        Some((power + 1.0).powi(2) / (2.0 * power + 1.0))
    };
    let at = |i: usize| panel.ends[i].then(|| factor(corners[i])).flatten().unwrap_or(1.0);
    at(0).max(at(1))
}
