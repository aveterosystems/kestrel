//! Parts that are small circuit boards: radio modules under a metal can, development boards, and shields.

use super::{
    Generic,
    cases::legs,
    drawing::around,
    solid::{Solid, circle, colour},
    through_hole::PIN_BELOW,
};

/// How thick the board of a module is, and of a board on headers.
const THIN: f64 = 0.8;
const BOARD: f64 = 1.6;
/// The plastic of a pin header.
const HEADER: f64 = 2.54;

/// The outline of a board as drawn, or its rectangle.
fn outline(generic: &Generic) -> Vec<[f64; 2]> {
    let [length, width, _] = generic.mm();
    let (x, y) = (length / 2.0, width / 2.0);
    let whole = |ring: &&Vec<[f64; 2]>| {
        let [min, max] = around(ring);
        (max[0] - min[0]) * (max[1] - min[1]) > length * width * 0.7
    };
    let drawn = generic.drawing.loops.first().filter(whole).cloned();
    drawn.unwrap_or_else(|| vec![[-x, -y], [x, -y], [x, y], [-x, y]])
}

/// A radio module: a board with its pads along its edges, and a metal can over all but the end with the antenna.
pub(super) fn module(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let ends = [length / 2.0, width / 2.0];
    let through = generic.terminals.iter().any(|t| t.hole);
    let base = if through { HEADER } else { 0.05 };
    let top = base + THIN;
    solid.prism(generic.housing, &outline(generic), [base, top]);
    if through {
        headers(generic, solid, base, top);
    } else {
        for t in &generic.terminals {
            let axis = usize::from(ends[0] - t.at[0].abs() > ends[1] - t.at[1].abs());
            let edge = ends[axis] - t.at[axis].abs() < t.half[axis] + 0.4;
            let size = [0, 1].map(|i| t.half[i] * 0.8);
            // Pads on the edge are half holes with copper up to the top, and others lie under the board.
            let (mut min, mut max) = ([0, 1].map(|i| t.at[i] - size[i]), [0, 1].map(|i| t.at[i] + size[i]));
            for i in 0..2 {
                min[i] = min[i].max(-ends[i] - 0.02);
                max[i] = max[i].min(ends[i] + 0.02);
            }
            let up = if edge { top + 0.02 } else { base };
            solid.cuboid(colour::GOLD, [min[0], min[1], 0.0], [max[0], max[1], up]);
        }
    }
    // The can keeps clear of the pads, and leaves an end without pads that is long enough for an antenna.
    let reach = |axis: usize, way: f64| {
        let far = generic
            .terminals
            .iter()
            .map(|t| t.at[axis] * way + t.half[axis])
            .fold(0.0, f64::max);
        if ends[axis] - far > 3.5 {
            far.max(ends[axis] * 0.2)
        } else {
            ends[axis] - 0.9
        }
    };
    let (min, max) = ([-reach(0, -1.0), -reach(1, -1.0)], [reach(0, 1.0), reach(1, 1.0)]);
    if height > top + 0.3 {
        let centre = [0, 1].map(|i| (min[i] + max[i]) / 2.0);
        solid.moulded(
            colour::TIN,
            centre,
            [0, 1].map(|i| max[i] - min[i]),
            [top, height],
            0.15,
        );
    }
    antenna(solid, [min, max], ends, top);
    sockets(generic, solid, top);
}

/// The trace of an antenna on the free end of a module.
fn antenna(solid: &mut Solid, [min, max]: [[f64; 2]; 2], ends: [f64; 2], top: f64) {
    let free = [
        (0, -ends[0], min[0]),
        (0, max[0], ends[0]),
        (1, -ends[1], min[1]),
        (1, max[1], ends[1]),
    ];
    let Some((axis, from, to)) = free.into_iter().find(|(_, from, to)| to - from > 3.5) else {
        return;
    };
    let (from, to) = (from + 0.8, to - 0.8);
    let along = ends[1 - axis] - 1.2;
    let count = (along * 2.0 / 1.6).floor().max(2.0) as usize;
    let step = along * 2.0 / count as f64;
    let mut trace = |a: [f64; 2], b: [f64; 2]| {
        let at = |p: [f64; 2]| if axis == 0 { [p[1], p[0]] } else { p };
        let (a, b) = (at(a), at(b));
        let low = [a[0].min(b[0]) - 0.2, a[1].min(b[1]) - 0.2, top];
        solid.cuboid(
            colour::GOLD,
            low,
            [a[0].max(b[0]) + 0.2, a[1].max(b[1]) + 0.2, top + 0.03],
        );
    };
    for i in 0..count {
        let x = -along + i as f64 * step;
        trace([x, from], [x, to]);
        let end = if i % 2 == 0 { to } else { from };
        trace([x, end], [x + step, end]);
    }
}

/// The sockets for an antenna's cable that the drawing shows: a circle in a small square.
fn sockets(generic: &Generic, solid: &mut Solid, top: f64) {
    for (at, radius) in generic.drawing.circles.iter().filter(|(_, r)| (0.4..1.6).contains(r)) {
        let boxed = generic
            .drawing
            .boxes()
            .any(|[min, max]| (0..2).all(|i| min[i] < at[i] && max[i] > at[i] && max[i] - min[i] < 5.0));
        if boxed {
            let mut ring = Solid::default();
            ring.tube(colour::GOLD, [radius * 0.75, *radius], [top, top + 1.2]);
            ring.cylinder(colour::GOLD, [0.0, 0.0], [radius * 0.2; 2], [top, top + 1.0]);
            solid.join(ring.moved([at[0], at[1], 0.0]));
        }
    }
}

/// The pins of a board and the black strips that hold them.
fn headers(generic: &Generic, solid: &mut Solid, base: f64, top: f64) {
    for t in generic.terminals.iter().filter(|t| t.hole) {
        let [x, y] = t.at;
        // Holes for screws have pads that are larger than those for pins.
        if t.half[0].max(t.half[1]) > 1.5 {
            continue;
        }
        solid.cuboid(colour::BODY, [x - 1.27, y - 1.27, 0.0], [x + 1.27, y + 1.27, base]);
        solid.cuboid(
            colour::GOLD,
            [x - 0.32, y - 0.32, -PIN_BELOW],
            [x + 0.32, y + 0.32, top + 0.8],
        );
    }
}

/// A development board on pin headers, with the connectors that the drawing shows on it.
pub(super) fn board(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let through = generic.terminals.iter().any(|t| t.hole);
    let base = if through { HEADER } else { 0.05 };
    let top = base + BOARD;
    let edge = outline(generic);
    solid.prism(generic.housing, &edge, [base, top]);
    if through {
        headers(generic, solid, base, top);
        for t in generic
            .terminals
            .iter()
            .filter(|t| t.hole && t.half[0].max(t.half[1]) > 1.5)
        {
            // A screw through the board, as wide as its hole.
            let ring = circle(t.at, t.half[0].min(t.half[1]) * 0.6);
            solid.loft(colour::TIN, &[(-PIN_BELOW, ring.clone()), (top + 0.1, ring)], true);
        }
    } else {
        legs(generic, solid, [length, width], 0.05);
    }
    for [min, max] in generic.drawing.boxes() {
        let size = [0, 1].map(|i| max[i] - min[i]);
        let (long, short) = (size[0].max(size[1]), size[0].min(size[1]));
        if short < 2.5 || long * short > length * width * 0.4 || long > short * 4.0 {
            continue;
        }
        let high = if short > 8.5 { height } else { (top + 3.2).min(height) };
        solid.cuboid(colour::TIN, [min[0], min[1], top], [max[0], max[1], high]);
    }
}

/// A shield: a can over its outline, or only its frame.
pub(super) fn shield(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let (x, y, sheet) = (length / 2.0, width / 2.0, 0.2);
    solid.pierced(
        colour::TIN,
        [length, width],
        [&[0.0], &[0.0]],
        [x - sheet, y - sheet],
        [0.0, height - sheet],
    );
    if generic.name.contains("-F_") {
        let rim = 1.0_f64.min(x * 0.2);
        solid.pierced(
            colour::TIN,
            [length, width],
            [&[0.0], &[0.0]],
            [x - rim, y - rim],
            [height - sheet, height],
        );
        // A bar across, by which a machine picks it up.
        solid.cuboid(colour::TIN, [-x, -rim, height - sheet], [x, rim, height]);
    } else {
        solid.cuboid(colour::TIN, [-x, -y, height - sheet], [x, y, height]);
        // The holes in its lid let the heat out.
        let rows = |half: f64| ((half * 2.0 - 3.0) / 3.0).floor().clamp(0.0, 12.0) as i32;
        let at = |i: i32, count: i32| (f64::from(i) - f64::from(count) / 2.0) * 3.0;
        for (i, j) in (0..=rows(x)).flat_map(|i| (0..=rows(y)).map(move |j| (i, j))) {
            let hole = [at(i, rows(x)), at(j, rows(y))];
            solid.cylinder(colour::HOLE, hole, [0.6; 2], [height, height + 0.02]);
        }
    }
    for t in &generic.terminals {
        let [x, y] = t.at;
        // It stands in holes, or on its lower edge.
        let (half, z) = if t.hole {
            ([0.4; 2], [-PIN_BELOW, 0.5])
        } else {
            (t.half.map(|h| h * 0.6), [0.0, 0.05])
        };
        solid.cuboid(
            colour::TIN,
            [x - half[0], y - half[1], z[0]],
            [x + half[0], y + half[1], z[1]],
        );
    }
}
