//! Parts that give, take or carry light: LEDs in a white case, power LEDs under a dome, sensors behind a window, and light
//! pipes.

use super::{
    Generic,
    cases::legs,
    solid::{Solid, colour},
};

/// Clear plastic with the phosphor of a white LED under it.
const PHOSPHOR: ecad_step::Colour = [0.93, 0.78, 0.3, 1.0];
/// Dark plastic that lets infrared through.
const TINTED: ecad_step::Colour = [0.2, 0.07, 0.09, 1.0];

/// A white case with its leads at two sides, and a round well filled with clear plastic. The smallest are a clear block
/// on a white base.
pub(super) fn top_led(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let (lens, half) = (generic.light.unwrap_or(PHOSPHOR), [length / 2.0, width / 2.0]);
    let small = length.min(width);
    if small < 1.9 {
        let base = height * 0.45;
        solid.cuboid(colour::WHITE, [-half[0], -half[1], 0.05], [half[0], half[1], base]);
        let top = half.map(|h| h * 0.92);
        solid.cuboid(colour::GLASS, [-top[0], -top[1], base], [top[0], top[1], height]);
        solid.cuboid(
            lens,
            [-small * 0.15, -small * 0.15, base],
            [small * 0.15, small * 0.15, base + 0.1],
        );
    } else {
        let radius = small * 0.4;
        let floor = height * 0.8;
        solid.moulded(colour::WHITE, [0.0, 0.0], [length, width], [0.05, floor], 0.05);
        solid.bored(colour::WHITE, [length, width], [0.0, 0.0], radius, [floor, height]);
        solid.cylinder(lens, [0.0, 0.0], [radius, radius], [floor, height - 0.04]);
        generic.mark(solid, [length * 0.98, width * 0.98], height, small * 0.05);
    }
    legs(generic, solid, [length, width], 0.05);
}

/// A dome on a ceramic plate.
pub(super) fn power_led(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let radius = (length.min(width) * 0.45).min(height * 0.8);
    let base = height - radius;
    solid.cuboid(
        colour::WHITE,
        [-length / 2.0, -width / 2.0, 0.05],
        [length / 2.0, width / 2.0, base * 0.8],
    );
    solid.cylinder(PHOSPHOR, [0.0, 0.0], [radius * 0.6; 2], [base * 0.8, base]);
    solid.cylinder(colour::GLASS, [0.0, 0.0], [radius, radius], [base * 0.8, base]);
    solid.ball(colour::GLASS, [0.0, 0.0, base], radius, true);
    legs(generic, solid, [length, width], 0.05);
}

/// A sensor: a dark case with a window over its chip.
pub(super) fn optical(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let through = generic.terminals.iter().any(|t| t.hole);
    let stand = if through { 0.5 } else { 0.05 };
    solid.moulded(colour::BODY, [0.0, 0.0], [length, width], [stand, height], 0.05);
    let window = [length * 0.3, width * 0.3];
    solid.cuboid(
        TINTED,
        [-window[0], -window[1], height],
        [window[0], window[1], height + 0.02],
    );
    generic.mark(solid, [length, width], height, (length.min(width) * 0.06).max(0.05));
    legs(generic, solid, [length, width], stand);
}

/// A light pipe: a foot pressed into its holes, over the LED, and a rod from there to the lens at the front panel.
pub(super) fn light_pipe(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let pegs = generic
        .terminals
        .iter()
        .map(|t| t.at)
        .chain(generic.holes.iter().copied());
    let pegs: Vec<[f64; 2]> = pegs.collect();
    let foot = pegs.iter().map(|p| p[0]).sum::<f64>() / pegs.len().max(1) as f64;
    let out = if foot > 0.0 { -1.0 } else { 1.0 };
    let radius = (width.min(height) * 0.35).max(0.8);
    let reach = pegs.iter().map(|p| (p[0] - foot).abs()).fold(1.2, f64::max);
    let (from, to) = (foot - reach, foot + reach);
    solid.cuboid(
        colour::GLASS,
        [from.max(-length / 2.0), -width / 2.0, 0.1],
        [to.min(length / 2.0), width / 2.0, height],
    );
    let mut rod = Solid::default();
    let ends = [foot, out * length / 2.0];
    rod.cylinder(
        colour::GLASS,
        [0.0, 0.0],
        [radius, radius],
        [ends[0].min(ends[1]), ends[0].max(ends[1])],
    );
    let mut laid = Solid::default();
    laid.lay(rod, false);
    solid.join(laid.moved([0.0, 0.0, height - radius]));
    for [x, y] in pegs {
        solid.cylinder(colour::GLASS, [x, y], [0.5, 0.5], [-1.5, 0.1]);
    }
}
