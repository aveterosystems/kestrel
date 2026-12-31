//! The area a loop radiates with: the magnetic moment of the current the solver found, for one ampere.
//!
//! A loop much smaller than a wavelength radiates as a magnetic dipole, whose strength is its moment
//! m = ½ ∮ r × I dl (C. R. Paul, *Introduction to Electromagnetic Compatibility*, 2nd ed., 2006, §7.1.2). For a flat
//! loop of one turn that is the area it encloses. Here it is summed over every piece of copper, so the currents that a
//! plane beneath carries the other way take away from it, and the loop through a via counts with its height.

use super::induction::Grid;
use super::network::{End, Network, Seat, Sheet};
use super::sheets::Frame;

/// The moment of the currents, in square metres for each ampere that the loop is driven with.
pub(super) fn area(
    network: &Network,
    (sheets, seats): (&[Sheet], &[Seat]),
    grid: &Grid,
    frame: &Frame,
    currents: &[f64],
) -> f64 {
    let depth = |sheet: usize| grid.depths[sheets[sheet].level];
    let metres = |at: [f64; 2]| [0, 1].map(|k| (at[k] - frame.corner[k]) * 1e-9);
    let mut moment = [0.0; 3];
    let mut add = |from: [f64; 3], to: [f64; 3], current: f64| {
        let middle: [f64; 3] = std::array::from_fn(|k| (from[k] + to[k]) / 2.0);
        let along: [f64; 3] = std::array::from_fn(|k| to[k] - from[k]);
        let turned = cross(middle, along);
        moment.iter_mut().zip(turned).for_each(|(m, t)| *m += current * t / 2.0);
    };
    let (flats, rest) = currents.split_at(network.flats.len());
    let (links, bars) = rest.split_at(network.links.len());
    for (flat, &current) in network.flats.iter().zip(flats) {
        let [x, y] = metres(frame.middle(flat.square));
        let step = frame.side * 1e-9;
        let z = depth(flat.sheet as usize);
        let to = if flat.down { [x, y + step, z] } else { [x + step, y, z] };
        add([x, y, z], to, current);
    }
    // A link runs from the part to the board, which the seat it belongs to says.
    for (link, &current) in network.links.iter().zip(links) {
        let [x, y] = metres(frame.middle(link.square));
        let [part, board] = seats[link.seat as usize].sheets.map(depth);
        add([x, y, part], [x, y, board], current);
    }
    for (bar, &current) in network.bars.iter().zip(bars) {
        let [x, y] = metres(bar.at);
        let [upper, lower] = bar.sheets.map(depth);
        add([x, y, upper], [x, y, lower], current);
    }
    let whole: f64 = links
        .iter()
        .zip(&network.links)
        .filter(|(_, link)| seats[link.seat as usize].end == End::Driven)
        .map(|(current, _)| current)
        .sum();
    moment.iter().map(|m| m * m).sum::<f64>().sqrt() / whole.abs()
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
