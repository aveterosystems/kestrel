//! Batteries, the holders they go in, and capacitors that look like a coin cell.

use super::{
    Family, Generic,
    cases::{block, legs},
    solid::{Solid, colour},
    through_hole::PIN_BELOW,
};

/// A coin cell with tabs welded to it, or a capacitor of the same form. It stands on its edge where it is drawn thin.
pub(super) fn cell(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    if generic.name.contains("CAP-XX") {
        // A flat pouch.
        return block(generic, solid);
    }
    let capacitor = generic.family == Family::Supercapacitor;
    let sleeve = if capacitor { colour::SLEEVE } else { colour::TIN };
    let radius = length / 2.0;
    let mut coin = Solid::default();
    if width < length * 0.7 {
        // The can is the positive side, and the lid a little smaller.
        let (at, y) = ([height - radius, 0.0], width / 2.0);
        coin.cylinder(sleeve, at, [radius; 2], [-y, y * 0.5]);
        coin.cylinder(colour::BAND, at, [radius * 0.86; 2], [y * 0.5, y]);
        solid.lay(coin, true);
        for t in &generic.terminals {
            let (x, side) = (t.at[0], t.at[1].signum());
            // Each tab comes down one face and ends in a pin.
            let (near, far) = (side * y, t.at[1] + side * 0.1);
            let y = [near.min(far), near.max(far).max(near.min(far) + 0.2)];
            solid.cuboid(colour::TIN, [x - 0.8, y[0], 0.3], [x + 0.8, y[1], 0.5]);
            solid.cuboid(colour::TIN, [x - 0.8, near - 0.1, 0.3], [x + 0.8, near + 0.1, radius]);
        }
    } else {
        let radius = radius.min(width / 2.0);
        let at = generic.drawing.circles.first().map_or([0.0, 0.0], |c| c.0);
        let edge = height - (height * 0.2).min(0.6);
        solid.cylinder(sleeve, at, [radius; 2], [0.8, edge]);
        solid.cylinder(colour::BAND, at, [radius * 0.86; 2], [edge, height]);
    }
    for t in &generic.terminals {
        solid.cuboid(
            colour::TIN,
            [t.at[0] - 0.4, t.at[1] - 0.15, -PIN_BELOW],
            [t.at[0] + 0.4, t.at[1] + 0.15, 1.0],
        );
    }
}

/// A holder: a tray for round cells, or a clip over a coin cell.
pub(super) fn holder(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let says = |words: &[&str]| words.iter().any(|w| generic.name.contains(w));
    legs(generic, solid, [length, width], 0.2);
    if says(&["KEYSTONE_590"]) {
        leaf(generic, solid);
    } else if let Some((at, radius)) = generic.drawing.circles.first().filter(|(_, r)| *r > width * 0.4) {
        // A round cup, open above, with the spring of the negative side in the middle.
        let mut cup = Solid::default();
        cup.cylinder(generic.housing, [0.0, 0.0], [*radius; 2], [0.2, 1.2]);
        cup.tube(generic.housing, [radius - 1.0, *radius], [1.2, height]);
        cup.cuboid(colour::TIN, [-radius * 0.5, -1.5, 1.2], [radius * 0.5, 1.5, 1.5]);
        solid.join(cup.moved([at[0], at[1], 0.0]));
        let end = -length / 2.0;
        solid.cuboid(
            generic.housing,
            [end, at[1] - 3.0, 0.2],
            [at[0] - radius + 0.5, at[1] + 3.0, height],
        );
    } else if says(&["3002", "2998", "BC2003"]) {
        clip(generic, solid);
    } else {
        tray(generic, solid);
    }
}

/// A clip of sheet metal that holds a coin cell down on its pad.
fn clip(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let (x, y, sheet) = (length / 2.0, width / 2.0, 0.3);
    match generic.drawing.loops.first() {
        Some(outline) => solid.prism(colour::TIN, outline, [height - sheet, height]),
        None => solid.cuboid(colour::TIN, [-x, -y, height - sheet], [x, y, height]),
    }
    // Its feet stand under its ends, where the drawing narrows down to them.
    let foot = generic.terminals.iter().filter(|t| t.at[0].abs() > x * 0.5);
    for t in foot {
        let edge = t.at[0].signum() * (x - sheet / 2.0);
        let wide = t.half[1].min(y) * 0.9;
        solid.cuboid(
            colour::TIN,
            [edge - sheet / 2.0, t.at[1] - wide, 0.0],
            [edge + sheet / 2.0, t.at[1] + wide, height],
        );
    }
}

/// A clip for one end of a round cell: two sides that hold it, and a leaf spring behind it.
fn leaf(generic: &Generic, solid: &mut Solid) {
    let height = generic.mm()[2];
    for (i, outline) in generic.drawing.loops.iter().enumerate() {
        let top = if i == 0 { 0.6 } else { height };
        solid.prism(colour::TIN, outline, [0.2, top]);
    }
    let [length, width, _] = generic.mm();
    let (x, y) = (length / 2.0, width / 2.0);
    for end in [-x, x - 0.4] {
        solid.cuboid(colour::TIN, [end, -y * 0.2, 0.2], [end + 0.4, y, height]);
    }
}

/// An open tray: a floor, high ends with the contacts, and low sides that leave the cells free to take out.
fn tray(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let (x, y) = (length / 2.0, width / 2.0);
    let (wall, floor) = (1.5, 1.5);
    let rows = [("3X", 3), ("2X", 2), ("4X", 4)];
    let rows = rows
        .iter()
        .find(|(word, _)| generic.name.contains(word))
        .map_or(1, |r| r.1);
    let plastic = generic.housing;
    solid.cuboid(plastic, [-x, -y, 0.2], [x, y, floor]);
    for side in [-1.0, 1.0] {
        let (a, b) = (side * x, side * (x - wall));
        solid.cuboid(plastic, [a.min(b), -y, floor], [a.max(b), y, height]);
    }
    let one = (width - wall) / f64::from(rows);
    for row in 0..=rows {
        let at = -y + f64::from(row) * one;
        solid.cuboid(plastic, [-x + wall, at, floor], [x - wall, at + wall, height * 0.55]);
    }
    for row in 0..rows {
        let middle = -y + wall / 2.0 + (f64::from(row) + 0.5) * one;
        let half = (one * 0.3).min(4.0);
        for side in [-1.0, 1.0] {
            let (a, b) = (side * (x - wall), side * (x - wall - 0.5));
            solid.cuboid(
                colour::TIN,
                [a.min(b), middle - half, floor + 1.0],
                [a.max(b), middle + half, height * 0.8],
            );
        }
    }
}
