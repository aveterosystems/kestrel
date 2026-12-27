//! Parts that stand up from the board: radial electrolytics, LEDs and tactile switches.

use super::{
    Generic, Source,
    solid::{Solid, colour},
};

/// How far pins reach below the board's top, in millimetres, so that they show from below on any usual board.
pub(super) const PIN_BELOW: f64 = 3.0;

/// A radial electrolytic: a sleeved can with a stripe on the side of its negative lead, and a scored top. On pads
/// for surface mounting it stands on a black base.
pub(super) fn electrolytic(generic: &Generic, solid: &mut Solid) {
    let [diameter, _, height] = generic.mm();
    let radius = diameter / 2.0;
    let through = generic.terminals.iter().any(|t| t.hole);
    let foot = if through { 0.3 } else { 0.4 };
    if through {
        pins(generic, solid, 0.3, foot);
    } else {
        solid.cuboid(
            colour::BODY,
            [-radius - 0.15, -radius - 0.15, 0.0],
            [radius + 0.15, radius + 0.15, foot],
        );
        for t in &generic.terminals {
            let reach = (t.at[0].abs() + t.half[0]).min(radius + 0.5);
            let [a, b] = [t.at[0].signum() * (t.at[0].abs() - t.half[0]), t.at[0].signum() * reach];
            solid.cuboid(
                colour::TIN,
                [a.min(b), t.at[1] - 0.3, 0.0],
                [a.max(b), t.at[1] + 0.3, 0.1],
            );
        }
    }
    let top = height - 0.1;
    solid.cylinder(colour::SLEEVE, [0.0, 0.0], [radius, radius], [foot, top]);
    let negative = generic
        .terminals
        .iter()
        .find(|t| &*t.number == "2")
        .map_or(1.0, |t| t.at[0].signum());
    let middle = if negative > 0.0 { 0.0 } else { std::f64::consts::PI };
    solid.strip(
        colour::BAND,
        radius + 0.01,
        [middle - 0.45, middle + 0.45],
        [foot + 0.2, top - 0.2],
    );
    solid.cylinder(colour::TIN, [0.0, 0.0], [radius - 0.15, radius - 0.15], [top, height]);
    let score = radius * 1.2;
    solid.cuboid(
        colour::MARK,
        [-score / 2.0, -0.12, height],
        [score / 2.0, 0.12, height + 0.02],
    );
    solid.cuboid(
        colour::MARK,
        [-0.12, -score / 2.0, height],
        [0.12, score / 2.0, height + 0.02],
    );
}

/// A LED with a domed lens, standing on its leads: round, square with a dome on it, or a rectangular bar.
pub(super) fn led(generic: &Generic, solid: &mut Solid) {
    let [diameter, width, height] = generic.mm();
    let lens = generic.light.unwrap_or([0.302, 0.561, 0.91, 0.78]);
    if let Source::Outline(_) = generic.source {
        // A square one stands on the shoulders of its leads, and its dome is a third of its width high.
        let square = (diameter - width).abs() < 0.1;
        let dome = diameter * 0.33;
        let z = if square { [1.9, height - dome] } else { [0.5, height] };
        pins(generic, solid, 0.25, z[0]);
        solid.moulded(lens, [0.0, 0.0], [diameter, width], z, 0.2);
        if square {
            solid.ball(lens, [0.0, 0.0, z[1]], dome, true);
        }
        return;
    }
    let (flange, radius) = (diameter / 2.0, (diameter / 2.0 - 0.4).max(diameter * 0.3));
    let stand = 1.0;
    pins(generic, solid, 0.22, stand);
    solid.cylinder(lens, [0.0, 0.0], [flange, flange], [stand, stand + 0.9]);
    let dome = (height - radius).max(stand + 1.0);
    solid.cylinder(lens, [0.0, 0.0], [radius, radius], [stand + 0.9, dome]);
    solid.ball(lens, [0.0, 0.0, dome], radius, true);
}

/// Round tinned pins through every pad, up to `top`.
fn pins(generic: &Generic, solid: &mut Solid, radius: f64, top: f64) {
    for t in &generic.terminals {
        solid.cylinder(colour::TIN, t.at, [radius, radius], [-PIN_BELOW, top]);
    }
}
