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
    let colours = match generic.family {
        Family::AxialDiode => [colour::BODY, colour::BAND],
        _ => [generic.housing, generic.housing],
    };
    for t in &generic.terminals {
        solid.cylinder(colour::TIN, t.at, [lead, lead], [-PIN_BELOW, STAND]);
    }
    if stands {
        let Some((under, other)) = ends(generic) else { return };
        let (long, [x, y]) = (height - STAND - 2.0, under.at);
        let banded = &*under.number == "1";
        let end = STAND + long;
        solid.cylinder(colours[0], [x, y], [radius, radius], [STAND, end]);
        let band = if banded {
            [STAND + long * 0.1, STAND + long * 0.25]
        } else {
            [end - long * 0.25, end - long * 0.1]
        };
        solid.cylinder(colours[1], [x, y], [radius + 0.01; 2], band);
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
    let (half, mut body) = (length / 2.0, Solid::default());
    body.cylinder(colours[0], [0.0, 0.0], [radius, radius], [-half, half]);
    let side = generic.first().map_or(-1.0, |t| t.at[0].signum());
    let band = [side * half * 0.8, side * half * 0.5];
    body.cylinder(
        colours[1],
        [0.0, 0.0],
        [radius + 0.01; 2],
        [band[0].min(band[1]), band[0].max(band[1])],
    );
    solid.lay(body.moved([0.0, middle, 0.0]), false);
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
