//! Fuses, gas discharge tubes, and the clips and holders that take a fuse. The package's x runs along the fuse.

use super::{
    Family, Form, Generic,
    cases::{legs, pin_radius},
    solid::{Solid, colour},
    through_hole::PIN_BELOW,
};

/// A fuse or a gas discharge tube: a ceramic body with a metal band at each pad, a tube on two wires, or a small
/// black case on two pins.
pub(super) fn fuse(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let through = generic.terminals.iter().any(|t| t.hole);
    let reach = generic.terminals.iter().map(|t| t.at[0].abs()).fold(0.0, f64::max);
    if !through {
        return banded(generic, solid);
    }
    if generic.family == Family::GasTube {
        let mut tube = Solid::default();
        rod(&mut tube, colour::WHITE, [-length / 2.0, length / 2.0], width / 2.0);
        for t in &generic.terminals {
            let x = t.at[0].clamp(-length / 2.0 + 0.5, length / 2.0 - 0.5);
            rod(&mut tube, colour::TIN, [x - 0.5, x + 0.5], width / 2.0 + 0.05);
        }
        solid.lay(raised(tube, height / 2.0), false);
        return legs(generic, solid, [length, width], height / 4.0);
    }
    if reach > length / 2.0 - 1.0 {
        return on_wires(generic, solid, reach);
    }
    let stand = 0.3;
    legs(generic, solid, [length, width], stand);
    if generic.form == Form::Round {
        let radius = length / 2.0;
        solid.cylinder(colour::BODY, [0.0, 0.0], [radius, radius], [stand, height - 0.4]);
        solid.cylinder(colour::BODY, [0.0, 0.0], [radius, radius - 0.4], [height - 0.4, height]);
    } else {
        solid.moulded(colour::BODY, [0.0, 0.0], [length, width], [stand, height], 0.3);
    }
}

/// A square ceramic body with a metal band around it at each pad.
fn banded(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let end = length / 2.0;
    let bare = 0.03;
    solid.cuboid(
        colour::WHITE,
        [-end + bare, -width / 2.0 + bare, bare],
        [end - bare, width / 2.0 - bare, height - bare],
    );
    let wide = length * 0.09;
    for terminal in &generic.terminals {
        let x = terminal.at[0].clamp(-end + wide, end - wide);
        solid.cuboid(
            colour::TIN,
            [x - wide, -width / 2.0, 0.0],
            [x + wide, width / 2.0, height],
        );
    }
}

/// A ceramic tube with metal caps, between two wires that bend down to pads `reach` from the middle.
fn on_wires(generic: &Generic, solid: &mut Solid, reach: f64) {
    let [_, width, height] = generic.mm();
    let end = reach - 2.5;
    let mut tube = Solid::default();
    rod(&mut tube, colour::WHITE, [-end, end], width / 2.0 - 0.1);
    for side in [-1.0, 1.0] {
        let cap = [side * end, side * (end - end.min(5.0))];
        rod(
            &mut tube,
            colour::TIN,
            [cap[0].min(cap[1]), cap[0].max(cap[1])],
            width / 2.0,
        );
        let wire = [side * end, side * (reach + 0.4)];
        rod(
            &mut tube,
            colour::TIN,
            [wire[0].min(wire[1]), wire[0].max(wire[1])],
            0.4,
        );
    }
    solid.lay(raised(tube, height / 2.0), false);
    for t in &generic.terminals {
        solid.cylinder(colour::TIN, t.at, [0.4, 0.4], [-PIN_BELOW, height / 2.0]);
    }
}

/// A blade fuse soldered in: two flat blades under a coloured body that is wider at its top.
pub(super) fn blade(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let stand = 1.0;
    for t in &generic.terminals {
        let [x, y] = t.at;
        let wide = (t.half[0] * 0.8).min(2.5);
        solid.cuboid(
            colour::TIN,
            [x - wide, y - 0.4, -PIN_BELOW],
            [x + wide, y + 0.4, stand + 0.5],
        );
    }
    let neck = [length * 0.88, width * 0.6];
    let shoulder = height * 0.6;
    solid.moulded(colour::ORANGE, [0.0, 0.0], neck, [stand, shoulder], 0.2);
    solid.moulded(colour::ORANGE, [0.0, 0.0], [length, width], [shoulder, height], 0.4);
}

/// A resettable fuse: a coated slab standing on two wires, or a flat block for surface mounting.
pub(super) fn resettable(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    if !generic.terminals.iter().any(|t| t.hole) {
        legs(generic, solid, [length, width], 0.2);
        return solid.moulded(colour::SLEEVE, [0.0, 0.0], [length, width], [0.2, height], 0.2);
    }
    let foot = (height - length).clamp(1.5, 4.0);
    legs(generic, solid, [length, width], foot + 1.0);
    // Built lying down: x is what will be its height, and y its length.
    let slab = |shrink: f64| {
        let (low, high, half) = (foot + shrink, height - shrink, length / 2.0 - shrink);
        let cut = length * 0.2;
        vec![
            [low, -half + cut],
            [low + cut, -half],
            [high - cut, -half],
            [high, -half + cut],
            [high, half - cut],
            [high - cut, half],
            [low + cut, half],
            [low, half - cut],
        ]
    };
    let half = width / 2.0;
    let bevel = width * 0.2;
    let rings = [
        (-half, slab(bevel)),
        (bevel - half, slab(0.0)),
        (half - bevel, slab(0.0)),
        (half, slab(bevel)),
    ];
    let mut lying = Solid::default();
    lying.loft(colour::TAPE, &rings, false);
    solid.lay(lying, true);
}

/// A glass fuse in two clips.
pub(super) fn clips(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    // Fuses by IEC 60127 are 5 mm thick, or 6.3 mm for the 32 mm long ones, whose clips are wider too.
    let (radius, long): (f64, f64) = if width > 7.0 {
        (3.15, 31.8)
    } else {
        let fits = [30.0, 25.0, 20.0].into_iter().find(|l| *l <= length + 1.4);
        (2.6, fits.unwrap_or(length))
    };
    let (radius, long) = (radius.min(width / 2.0 - 0.05), long.min(length - 0.1));
    let axis = height - radius;
    glass_fuse(solid, radius, long, axis);
    for side in [-1.0, 1.0] {
        let own: Vec<_> = generic.terminals.iter().filter(|t| t.at[0] * side > 0.0).collect();
        if own.is_empty() {
            continue;
        }
        let middle = own.iter().map(|t| t.at[0]).sum::<f64>() / own.len() as f64;
        let limit = (long / 2.0 - 2.4).max(0.0);
        let middle = side * (middle * side).min(limit);
        let [mut low, mut high] = [middle - 2.3, middle + 2.3];
        let wall = width / 2.0;
        for y in [-wall, wall - 0.25] {
            solid.cuboid(colour::TIN, [low, y, 0.3], [high, y + 0.25, axis + radius * 0.5]);
        }
        for t in &own {
            let pin = pin_radius(t);
            solid.cylinder(colour::TIN, t.at, [pin, pin], [-PIN_BELOW, 0.6]);
            (low, high) = (low.min(t.at[0] - 0.4), high.max(t.at[0] + 0.4));
        }
        solid.cuboid(colour::TIN, [low, -wall, 0.3], [high, wall, 0.7]);
    }
}

/// A holder with its fuse inside: an upright one with a slotted cap, one for a blade fuse, or an open tray for
/// surface mounting.
pub(super) fn holder(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let stand = 0.3;
    let size = [length, width];
    legs(generic, solid, size, stand);
    if !generic.terminals.iter().any(|t| t.hole) {
        let radius = (width * 0.3).min(2.6);
        solid.moulded(colour::BODY, [0.0, 0.0], size, [stand, height * 0.4], 0.2);
        for side in [-1.0, 1.0] {
            let centre = [side * length * 0.47, 0.0];
            solid.moulded(colour::BODY, centre, [length * 0.06, width], [stand, height * 0.8], 0.1);
        }
        return glass_fuse(solid, radius, length * 0.88, height - radius);
    }
    if length < width * 1.2 {
        let radius = width / 2.0;
        let cap = height - 5.0;
        solid.moulded(colour::BODY, [0.0, 0.0], size, [stand, 3.0], 0.3);
        solid.cylinder(colour::BODY, [0.0, 0.0], [radius * 0.94, radius * 0.94], [3.0, cap]);
        solid.cylinder(colour::GREY, [0.0, 0.0], [radius * 0.8, radius * 0.75], [cap, height]);
        let slot = [radius * 0.6, 0.5];
        return solid.cuboid(
            colour::HOLE,
            [-slot[0], -slot[1], height],
            [slot[0], slot[1], height + 0.02],
        );
    }
    solid.moulded(colour::BODY, [0.0, 0.0], size, [stand, height], 0.3);
    let slot = [length * 0.42, width * 0.18];
    solid.cuboid(
        colour::HOLE,
        [-slot[0], -slot[1], height],
        [slot[0], slot[1], height + 0.02],
    );
}

/// A glass fuse `long` from end to end with its middle `axis` over the board: two caps, the glass, and the wire in it.
fn glass_fuse(solid: &mut Solid, radius: f64, long: f64, axis: f64) {
    let end = long / 2.0;
    let cap = (long * 0.25).min(5.5);
    let mut fuse = Solid::default();
    rod(&mut fuse, colour::TIN, [-end, -end + cap], radius);
    rod(&mut fuse, colour::TIN, [end - cap, end], radius);
    rod(&mut fuse, colour::TIN, [-end + cap, end - cap], 0.12);
    rod(&mut fuse, colour::GLASS, [-end + cap, end - cap], radius - 0.15);
    solid.lay(raised(fuse, axis), false);
}

/// A round bar, built upright to be laid along x.
fn rod(solid: &mut Solid, colour: ecad_step::Colour, x: [f64; 2], radius: f64) {
    solid.cylinder(colour, [0.0, 0.0], [radius, radius], x);
}

/// What was built upright moved so that it lies `height` over the board once it is laid along x.
fn raised(upright: Solid, height: f64) -> Solid {
    upright.moved([0.0, height, 0.0])
}
