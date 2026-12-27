//! How a connector's contacts reach the board: through holes under it or behind it, or as feet on pads.

use super::{
    Generic, Terminal,
    cases::{foot, pin_radius},
    solid::{Solid, colour},
    through_hole::PIN_BELOW,
};

/// The contacts as the pads show them: their places along the part, and how many rows they stand in.
pub(super) struct Contacts {
    /// Along x, in order.
    pub along: Vec<f64>,
    /// The rows of pads along y, from front to back.
    pub rows: Vec<f64>,
    /// The least way from one to the next along x.
    pub pitch: f64,
}

/// The pads of contacts, which have a number, or a row and a number. What holds a connector is called `MP` or `SH`.
pub(super) fn signals(generic: &Generic) -> impl Iterator<Item = &Terminal> {
    let holds = |t: &Terminal| {
        let name = t.number.trim_end_matches(|c: char| c.is_ascii_digit());
        matches!(name, "MP" | "SH" | "S" | "G" | "SHIELD") || t.number.is_empty()
    };
    let numbered = generic.terminals.iter().any(|t| !holds(t));
    generic.terminals.iter().filter(move |t| !numbered || !holds(t))
}

impl Contacts {
    /// Pads in two rows that take turns belong to one row of contacts.
    pub fn new(generic: &Generic) -> Self {
        let distinct = |axis: usize| {
            let mut all: Vec<f64> = signals(generic).map(|t| t.at[axis]).collect();
            all.sort_by(f64::total_cmp);
            all.dedup_by(|a, b| (*a - *b).abs() < 0.12);
            all
        };
        let (along, mut rows) = (distinct(0), distinct(1));
        let across = |x: f64| {
            signals(generic)
                .filter(move |t| (t.at[0] - x).abs() < 0.12)
                .map(|t| t.at[1])
        };
        let paired = along.iter().any(|x| {
            let first = across(*x).next().unwrap_or(0.0);
            across(*x).any(|y| (y - first).abs() > 0.3)
        });
        if !paired && !rows.is_empty() {
            rows = vec![rows.iter().sum::<f64>() / rows.len() as f64];
        }
        let pitch = along.windows(2).map(|p| p[1] - p[0]).reduce(f64::min);
        let pitch = pitch.unwrap_or(generic.mm()[0] * 0.6);
        Self { along, rows, pitch }
    }
}

/// The tails of a part whose body is `size` seen from above. One that stands outside the body comes out of it at a
/// height by its row: `exits` are the heights from the row nearest to the body on.
pub(super) fn tails(generic: &Generic, solid: &mut Solid, size: [f64; 2], exits: &[f64]) {
    let beyond = |t: &Terminal, axis: usize| t.at[axis].abs() - size[axis] / 2.0;
    let mut ways: Vec<f64> = signals(generic).map(|t| beyond(t, 1)).filter(|b| *b > 0.0).collect();
    ways.sort_by(f64::total_cmp);
    ways.dedup_by(|a, b| (*a - *b).abs() < 0.3);
    for t in &generic.terminals {
        if !t.hole {
            foot(t, solid, size, (generic.mm()[2] * 0.4).min(1.0), 0.0);
            continue;
        }
        let half = pin_radius(t);
        let axis = usize::from(beyond(t, 1) > beyond(t, 0));
        let [x, y] = t.at;
        if beyond(t, axis) < half {
            solid.cuboid(colour::TIN, [x - half, y - half, -PIN_BELOW], [x + half, y + half, 0.1]);
            continue;
        }
        let row = ways.iter().position(|w| (w - beyond(t, 1)).abs() < 0.3).unwrap_or(0);
        let exit = exits.get(row).or(exits.last()).copied().unwrap_or(half).max(half);
        solid.cuboid(
            colour::TIN,
            [x - half, y - half, -PIN_BELOW],
            [x + half, y + half, exit + half],
        );
        let (mut min, mut max) = ([x - half, y - half, exit - half], [x + half, y + half, exit + half]);
        let edge = t.at[axis].signum() * (size[axis] / 2.0 - 0.1);
        (min[axis], max[axis]) = (min[axis].min(edge), max[axis].max(edge));
        solid.cuboid(colour::TIN, min, max);
    }
}
