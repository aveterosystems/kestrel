//! Wires soldered straight into the board, with the holes they are led through to take the strain off the joint.

use super::{
    Generic,
    cases::pin_radius,
    solid::{Solid, colour},
    through_hole::PIN_BELOW,
};

/// How much of a wire is shown over the board where it goes off.
const SHOWN: f64 = 10.0;

/// How high wires of a diameter reach: straight up, or in an arch to the next hole.
pub(super) fn height(diameter: f64, arched: bool) -> f64 {
    if arched { 3.0 + 1.5 * diameter } else { SHOWN }
}

/// The diameter over the insulation, from `OD3.9mm` in the name, or else the least side of the outline.
pub(super) fn diameter(generic: &Generic) -> f64 {
    let [length, width, _] = generic.mm();
    let said = generic
        .name
        .split('_')
        .find_map(|w| w.strip_prefix("OD")?.strip_suffix("MM")?.parse().ok());
    said.unwrap_or(length.min(width))
}

/// A wire up from each joint: straight, or over to the hole beside it and down through the board, and up again through
/// the one after that.
pub(super) fn wires(generic: &Generic, solid: &mut Solid) {
    let height = generic.mm()[2];
    let radius = diameter(generic) / 2.0;
    for (i, t) in generic.terminals.iter().enumerate() {
        let colour = COLOURS[i % COLOURS.len()];
        let core = pin_radius(t).min(radius * 0.8);
        let [x, y] = t.at;
        solid.cylinder(colour::COPPER, t.at, [core, core], [-PIN_BELOW, 1.0]);
        // Metal at the board says where the joint is.
        solid.cylinder(colour::TIN, t.at, [core * 1.15, core * 1.15], [0.0, 0.3]);
        let mut led: Vec<[f64; 2]> = generic
            .holes
            .iter()
            .copied()
            .filter(|h| (h[0] - x).abs() < radius)
            .collect();
        led.sort_by(|a, b| (a[1] - y).abs().total_cmp(&(b[1] - y).abs()));
        let Some(first) = led.first() else {
            solid.cylinder(colour, t.at, [radius, radius], [1.0, height]);
            continue;
        };
        let top = height - radius;
        solid.cylinder(colour, t.at, [radius, radius], [1.0, top]);
        solid.cylinder(colour, *first, [radius, radius], [-PIN_BELOW - radius, top]);
        run(solid, colour, radius, [t.at, *first], top);
        if let Some(second) = led.get(1) {
            run(solid, colour, radius, [*first, *second], -PIN_BELOW - radius);
            solid.cylinder(colour, *second, [radius, radius], [-PIN_BELOW - radius, height]);
        }
    }
}

/// A stretch of wire over or under the board between two holes, round at both ends.
fn run(solid: &mut Solid, colour: ecad_step::Colour, radius: f64, [from, to]: [[f64; 2]; 2], z: f64) {
    let mut wire = Solid::default();
    let (a, b) = (from[1].min(to[1]), from[1].max(to[1]));
    wire.cylinder(colour, [0.0, 0.0], [radius, radius], [a, b]);
    let x = from[0];
    solid.add(wire, |[u, v, w]| [v + x as f32, w, u + z as f32], |[u, v, w]| [v, w, u]);
    for at in [from, to] {
        solid.ball(colour, [at[0], at[1], z], radius, false);
    }
}

/// Red, black, then others, as wires come.
const COLOURS: [ecad_step::Colour; 4] = [
    [0.7, 0.12, 0.1, 1.0],
    [0.12, 0.12, 0.13, 1.0],
    [0.15, 0.3, 0.62, 1.0],
    [0.85, 0.7, 0.15, 1.0],
];
