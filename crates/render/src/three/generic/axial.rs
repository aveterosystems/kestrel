//! Parts with a lead at each end, such as diodes in DO-41 and axial inductors: lying between their pads, or standing on
//! one of them with the other lead bent down beside.

use super::{
    Family, Generic, Terminal,
    cases::pin_radius,
    solid::{Solid, colour},
    through_hole::PIN_BELOW,
};

/// How far a standing body is off the board.
const STAND: f64 = 0.6;

/// How high a part is whose body is `long` and `thick`.
pub(super) fn height([long, thick]: [f64; 2], stands: bool) -> f64 {
    if stands { STAND + long + 2.0 } else { thick + 0.1 }
}

/// Whether the body stands on one of its leads: its pads are closer than it is long.
fn stands(generic: &Generic) -> bool {
    generic.form == super::Form::Upright
}

/// The pad that a standing body is over, which is a radius from the end of the outline, and the other one.
fn ends(generic: &Generic) -> Option<(&Terminal, Option<&Terminal>)> {
    let [length, width, _] = generic.mm();
    let off = |t: &Terminal| ((length - width) / 2.0 - t.at[0].abs()).abs();
    let under = generic.terminals.iter().min_by(|a, b| off(a).total_cmp(&off(b)))?;
    let other = generic.terminals.iter().find(|t| t.number != under.number);
    Some((under, other))
}

/// A body with a lead at each end, and the band of a diode at its cathode, pad 1.
pub(super) fn axial(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let radius = width / 2.0;
    let stands = stands(generic);
    let lead = generic
        .terminals
        .iter()
        .map(pin_radius)
        .fold(0.45, f64::min)
        .min(radius * 0.4);
    for t in &generic.terminals {
        solid.cylinder(colour::TIN, t.at, [lead, lead], [-PIN_BELOW, STAND]);
    }
    if stands {
        let Some((under, other)) = ends(generic) else { return };
        let (long, [x, y]) = (height - STAND - 2.0, under.at);
        let banded = &*under.number == "1";
        let end = STAND + long;
        solid.join(body(generic, radius, long, !banded).moved([x, y, STAND]));
        if let Some(other) = other {
            solid.cylinder(colour::TIN, [x, y], [lead, lead], [end, height]);
            solid.cylinder(colour::TIN, other.at, [lead, lead], [STAND, height]);
            let (a, b) = (x.min(other.at[0]), x.max(other.at[0]));
            let (c, d) = (y.min(other.at[1]), y.max(other.at[1]));
            solid.cuboid(
                colour::TIN,
                [a - lead, c - lead, height - 2.0 * lead],
                [b + lead, d + lead, height],
            );
        }
        return;
    }
    let middle = radius + 0.1;
    let half = length / 2.0;
    let cathode = generic.first().is_some_and(|t| t.at[0] > 0.0);
    let body = body(generic, radius, length, cathode);
    solid.lay(body.moved([0.0, middle, -half]), false);
    for t in &generic.terminals {
        let [x, y] = t.at;
        let from = half * x.signum() * 0.98;
        solid.cuboid(
            colour::TIN,
            [x.min(from) - lead, y - lead, middle - lead],
            [x.max(from) + lead, y + lead, middle + lead],
        );
        solid.cylinder(colour::TIN, t.at, [lead, lead], [STAND, middle]);
    }
}

/// A body `long` high: a diode's with the band at its top or its bottom, or a core with a winding between its ends.
fn body(generic: &Generic, radius: f64, long: f64, top: bool) -> Solid {
    let mut solid = Solid::default();
    if generic.family == Family::AxialDiode {
        solid.cylinder(colour::BODY, [0.0, 0.0], [radius; 2], [0.0, long]);
        let band = if top { [0.75, 0.9] } else { [0.1, 0.25] };
        let band = band.map(|part| part * long);
        solid.cylinder(colour::BAND, [0.0, 0.0], [radius + 0.01; 2], band);
        return solid;
    }
    let end = long * 0.08;
    let core = radius * 0.85;
    for z in [[0.0, end], [long - end, long]] {
        solid.cylinder(generic.housing, [0.0, 0.0], [radius; 2], z);
    }
    solid.cylinder(generic.housing, [0.0, 0.0], [core; 2], [end, long - end]);
    let turns = ((long - 2.0 * end) / (radius * 0.3)).round().max(1.0) as usize;
    let step = (long - 2.0 * end) / turns as f64;
    for i in 0..turns {
        let from = end + (i as f64 + 0.15) * step;
        solid.tube(colour::COPPER, [core * 0.98, radius * 0.97], [from, from + step * 0.7]);
    }
    solid
}
