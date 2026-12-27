//! Terminal blocks: a housing with an opening for a wire and a screw at each pole.

use std::collections::BTreeMap;

use super::{
    Form, Generic,
    cases::legs,
    solid::{Solid, colour},
};

/// A terminal block. Its wires come from below as the footprint is drawn, or from above when it is upright.
pub(super) fn terminal_block(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let (front, back) = (-width / 2.0, width / 2.0);
    let stand = 0.2;
    legs(generic, solid, [length, width], stand);
    let upright = generic.form == Form::Upright;
    // The shape of its end, with the slope that shows the screws over the openings.
    let (slope, knee) = if upright { (0.06, 0.9) } else { (0.3, 0.6) };
    let top = [front + slope * width, back - 0.1 * width];
    let end = vec![
        [front, stand],
        [back, stand],
        [back, height * 0.85],
        [top[1], height],
        [top[0], height],
        [front, height * knee],
    ];
    let mut housing = Solid::default();
    housing.loft(
        colour::GREEN,
        &[(-length / 2.0, end.clone()), (length / 2.0, end)],
        false,
    );
    solid.lay(housing, false);
    let (poles, pitch) = poles(generic);
    let half = pitch.min(7.0) * 0.32;
    for x in poles {
        if upright {
            let y = front + width * 0.3;
            let deep = half.min(width * 0.2);
            solid.cuboid(
                colour::HOLE,
                [x - half, y - deep, height],
                [x + half, y + deep, height + 0.02],
            );
            screw(solid, [x, back - width * 0.25], half.min(width * 0.15), height);
        } else {
            solid.cuboid(
                colour::HOLE,
                [x - half, front - 0.02, height * 0.12],
                [x + half, front, height * 0.5],
            );
            let radius = half.min((top[1] - top[0]) * 0.42);
            screw(solid, [x, (top[0] + top[1]) / 2.0], radius, height);
        }
    }
}

/// The head of a screw in its hole, with a slot.
fn screw(solid: &mut Solid, at: [f64; 2], radius: f64, top: f64) {
    solid.cylinder(colour::HOLE, at, [radius, radius], [top, top + 0.02]);
    let head = radius * 0.85;
    solid.cylinder(colour::TIN, at, [head, head], [top, top + 0.04]);
    let [x, y] = at;
    solid.cuboid(
        colour::MARK,
        [x - head * 0.9, y - head * 0.14, top],
        [x + head * 0.9, y + head * 0.14, top + 0.06],
    );
}

/// Where the poles are along the block, one over the middle of the pads of each number, and how far apart.
fn poles(generic: &Generic) -> (Vec<f64>, f64) {
    let mut own: BTreeMap<u32, Vec<f64>> = BTreeMap::new();
    for t in &generic.terminals {
        if let Ok(number) = t.number.parse() {
            own.entry(number).or_default().push(t.at[0]);
        }
    }
    let mut poles: Vec<f64> = own.values().map(|x| x.iter().sum::<f64>() / x.len() as f64).collect();
    poles.sort_by(f64::total_cmp);
    poles.dedup_by(|a, b| (*a - *b).abs() < 0.1);
    let pitch = poles.windows(2).map(|p| p[1] - p[0]).reduce(f64::min);
    let pitch = pitch.unwrap_or(generic.mm()[0]);
    (poles, pitch)
}
