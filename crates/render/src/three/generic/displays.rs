//! Displays: glass with its frame, and digits of seven segments.

use super::{
    Generic,
    cases::legs,
    solid::{Solid, colour},
};

/// The glass of a LCD, and of an OLED or a fluorescent display, that is switched off.
const LCD: ecad_step::Colour = [0.6, 0.67, 0.55, 1.0];
const DARK: ecad_step::Colour = [0.1, 0.13, 0.15, 1.0];
const LIT: ecad_step::Colour = [0.86, 0.12, 0.1, 1.0];

/// A display: its board or lower glass, and the frame with the window that the drawing shows.
pub(super) fn display(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let (x, y) = (length / 2.0, width / 2.0);
    let through = generic.terminals.iter().any(|t| t.hole);
    let stand = if through { (height * 0.15).min(1.5) } else { 0.1 };
    legs(generic, solid, [length, width], stand);
    let base = stand + ((height - stand) * 0.3).min(1.6);
    solid.cuboid(generic.housing, [-x, -y, stand], [x, y, base]);
    let mut windows = generic.drawing.boxes().filter(|[min, max]| {
        let size = [max[0] - min[0], max[1] - min[1]];
        size[0] < length * 0.98 && size[1] < width * 0.98 && size[0] * size[1] > length * width * 0.15
    });
    let usual = |part: f64| [[-x * part, -y * part], [x * part, y * part]];
    let first = windows.next();
    let second = windows.next();
    // The larger rectangle is the frame, and the one in it what lights up.
    let (frame, window) = match (first, second) {
        (Some(frame), Some(window)) => (frame, window),
        (Some(window), None) => (usual(0.97), window),
        _ => (usual(0.97), usual(0.82)),
    };
    solid.cuboid(
        colour::BODY,
        [frame[0][0], frame[0][1], base],
        [frame[1][0], frame[1][1], height],
    );
    let dark = ["OLED", "NORITAKE"].iter().any(|word| generic.name.contains(word));
    solid.cuboid(
        if dark { DARK } else { LCD },
        [window[0][0], window[0][1], height],
        [window[1][0], window[1][1], height + 0.03],
    );
}

/// Digits of seven segments in a row. The rows of pins are above and below the digits, or beside a single one.
pub(super) fn digits(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    // As with a chip, y runs along the rows of pins and x from one to the other.
    let (across, along) = (width, length);
    legs(generic, solid, [across, along], 0.2);
    solid.cuboid(
        colour::WHITE,
        [-across / 2.0, -along / 2.0, 0.2],
        [across / 2.0, along / 2.0, height - 0.05],
    );
    solid.cuboid(
        colour::BODY,
        [-across / 2.0, -along / 2.0, height - 0.05],
        [across / 2.0, along / 2.0, height],
    );
    let shape = along / across;
    let drawn = generic.drawing.circles.len();
    // A digit needs ten pins, so two share one of nearly the same shape with more.
    let single = (1.1..1.75).contains(&shape) && generic.sizes.leads < 13;
    let count = if drawn > 1 {
        drawn
    } else if single {
        1
    } else {
        (shape / 0.75).round().max(1.0) as usize
    };
    // The way up of a digit runs along x, but for a tall single one, and pin 1 is at its foot.
    let (tall, row) = if single { (along, across) } else { (across, along) };
    let pitch = row / count as f64;
    let high = (tall * 0.62).min(pitch * 1.6);
    let wide = high * 0.52;
    let thick = high * 0.11;
    let foot = generic.first().map_or(-1.0, |t| if t.at[0] < 0.0 { -1.0 } else { 1.0 });
    let mut bar = |min: [f64; 2], max: [f64; 2]| {
        let place = |[right, up]: [f64; 2]| {
            if single {
                [right, up]
            } else {
                [-foot * up, foot * right]
            }
        };
        let (a, b) = (place(min), place(max));
        solid.cuboid(
            LIT,
            [a[0].min(b[0]), a[1].min(b[1]), height],
            [a[0].max(b[0]), a[1].max(b[1]), height + 0.02],
        );
    };
    for digit in 0..count {
        let middle = (digit as f64 + 0.5) * pitch - row / 2.0;
        for up in [-high / 2.0, 0.0, high / 2.0] {
            bar(
                [middle - wide / 2.0 + thick, up - thick / 2.0],
                [middle + wide / 2.0 - thick, up + thick / 2.0],
            );
        }
        for (side, half) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
            let at = middle + side * (wide / 2.0 - thick / 2.0);
            let (low, top) = (
                half * high / 4.0 - high / 4.0 + thick * 0.6,
                half * high / 4.0 + high / 4.0 - thick * 0.6,
            );
            bar([at - thick / 2.0, low], [at + thick / 2.0, top]);
        }
        let dot = middle + wide / 2.0 + thick;
        bar(
            [dot - thick / 2.0, -high / 2.0 - thick / 2.0],
            [dot + thick / 2.0, -high / 2.0 + thick / 2.0],
        );
    }
}
