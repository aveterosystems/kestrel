//! Heatsinks and valves: what stands high over a board for the heat it gives off.

use super::{
    Generic,
    cases::legs,
    drawing::around,
    solid::{Solid, colour},
};

/// The glass of a valve, and the metal inside it.
const BULB: ecad_step::Colour = [0.8, 0.86, 0.88, 0.35];
const PLATE: ecad_step::Colour = [0.3, 0.31, 0.33, 1.0];

/// A heatsink: the profile that the drawing shows, or fins on a plate where it only shows a rectangle.
pub(super) fn heatsink(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    legs(generic, solid, [length, width], 1.0);
    let small = |ring: &Vec<[f64; 2]>| {
        let [min, max] = around(ring);
        (max[0] - min[0]) * (max[1] - min[1]) < length * width * 0.2
    };
    if generic.drawing.loops.len() > 3 && generic.drawing.loops.iter().all(small) {
        // Only the fins are drawn whole, so the plate they are bent from fills the outline.
        solid.cuboid(
            generic.housing,
            [-length / 2.0, -width / 2.0, 0.5],
            [length / 2.0, width / 2.0, 1.8],
        );
    }
    let whole = generic.drawing.loops.first();
    let plain = whole.is_none_or(|l| l.len() < 5);
    if !plain || generic.drawing.loops.len() > 3 {
        // Smaller outlines beside a plate that lies are its bent fins.
        for (i, outline) in generic.drawing.loops.iter().enumerate() {
            let plate = plain && i == 0;
            solid.prism(generic.housing, outline, [0.5, if plate { 1.8 } else { height }]);
        }
        return;
    }
    let [min, max] = generic
        .drawing
        .boxes()
        .next()
        .unwrap_or([[-length / 2.0, -width / 2.0], [length / 2.0, width / 2.0]]);
    let base = (height * 0.2).min(4.0);
    solid.cuboid(generic.housing, [min[0], min[1], 0.5], [max[0], max[1], base]);
    let fins = ((max[1] - min[1]) / 4.0).round().max(2.0) as usize;
    let thick = 1.2;
    let step = (max[1] - min[1] - thick) / (fins - 1) as f64;
    for i in 0..fins {
        let y = min[1] + i as f64 * step;
        solid.cuboid(generic.housing, [min[0], y, base], [max[0], y + thick, height]);
    }
}

/// A valve in its socket: a ceramic ring with a flange where one is drawn, the glass with its tip, and the anode
/// inside.
pub(super) fn valve(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let small = length.min(width) / 2.0;
    legs(generic, solid, [length, width], 1.0);
    let circle = generic.drawing.circles.first().copied();
    let (at, _) = circle.unwrap_or(([0.0, 0.0], small));
    let base = (height * 0.18).min(9.0);
    let flange = generic.drawing.loops.first().filter(|l| {
        let [min, max] = around(l);
        max[0] - min[0] > length * 0.9
    });
    let mut foot = 1.0;
    if let Some(outline) = flange {
        solid.prism(colour::TIN, outline, [1.0, 2.0]);
        foot = 2.0;
    }
    // Pins of a socket stand around the valve, so the glass is not much wider than their circle.
    let glass = if generic.name.contains("GLIMM") {
        small
    } else {
        small.min(16.0)
    };
    solid.cylinder(generic.housing, at, [glass * 0.95; 2], [foot, base]);
    let dome = height - glass * 0.7;
    solid.cylinder(PLATE, at, [glass * 0.45; 2], [base, dome - height * 0.1]);
    for (radius, z) in [
        ([glass * 0.9; 2], [base, dome]),
        ([glass * 0.9, glass * 0.35], [dome, height - glass * 0.15]),
    ] {
        solid.cylinder(BULB, at, radius, z);
    }
    solid.cylinder(BULB, at, [glass * 0.35, 0.2], [height - glass * 0.15, height]);
}
