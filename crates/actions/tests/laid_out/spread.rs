//! How the parts of a board lie to each other: the gaps between them, and how evenly they are spread.

use std::fmt;

use ecad_model::{Nm, Point, Rect, Side, to_mm};
use ecad_rules::{BoardEdge, Rules, shape::Outline};

/// The board is looked at in so many windows across and down, of a few parts each.
const WINDOWS: Nm = 8;
/// Places looked at in each window, across and down.
const PLACES: Nm = 12;

pub struct Spread {
    /// From each courtyard to the nearest one on its side: that which a tenth of them are closer than, and half.
    gaps: [Nm; 2],
    /// How much the share under courtyards differs from window to window: its standard deviation over its mean. 0 is
    /// perfectly even.
    uneven: f64,
}

impl Spread {
    pub fn of(rules: &Rules) -> Self {
        let sides = [Side::Top, Side::Bottom].map(|side| {
            let parts = rules.board().footprints.iter();
            parts
                .filter_map(|f| rules.courtyards(f).on(side).cloned())
                .collect::<Vec<Outline>>()
        });
        let mut gaps: Vec<Nm> = Vec::new();
        for own in &sides {
            for (n, one) in own.iter().enumerate() {
                let others = own.iter().enumerate().filter(|(m, _)| *m != n);
                let far = 50_000_000.0;
                let gap = |(_, other): (usize, &Outline)| one.nearest(other, far).map(|near| near.distance);
                gaps.push(others.filter_map(gap).fold(far, f64::min).max(0.0) as Nm);
            }
        }
        gaps.sort_unstable();
        let at = |share: usize| gaps.get(gaps.len() * share / 100).copied().unwrap_or(0);
        Self {
            gaps: [at(10), at(50)],
            uneven: uneven(
                rules,
                &sides.concat().iter().map(|outline| outline.bounds).collect::<Vec<_>>(),
            ),
        }
    }
}

fn uneven(rules: &Rules, courtyards: &[Rect]) -> f64 {
    let edge = BoardEdge::new(rules.board());
    let whole = Rect::around(edge.sides().map(|side| side.0));
    let size = whole.max - whole.min;
    let all = WINDOWS * PLACES;
    let mut shares = Vec::new();
    for window in 0..WINDOWS * WINDOWS {
        let (column, row) = (window % WINDOWS, window / WINDOWS);
        let places = (0..PLACES * PLACES).map(|n| {
            let (x, y) = (column * PLACES + n % PLACES, row * PLACES + n / PLACES);
            whole.min + Point::new(size.x * (2 * x + 1) / (2 * all), size.y * (2 * y + 1) / (2 * all))
        });
        let places: Vec<Point> = places.filter(|&at| edge.contains(at) == Some(true)).collect();
        // Little of the board is in a window at a corner or a cutout.
        if places.len() as Nm * 2 < PLACES * PLACES {
            continue;
        }
        let covered = places
            .iter()
            .map(|&at| courtyards.iter().filter(|r| r.contains(at)).count());
        shares.push(covered.sum::<usize>() as f64 / places.len() as f64);
    }
    let mean = shares.iter().sum::<f64>() / shares.len().max(1) as f64;
    let square = shares.iter().map(|share| (share - mean).powi(2)).sum::<f64>() / shares.len().max(1) as f64;
    square.sqrt() / mean.max(1e-9)
}

impl fmt::Display for Spread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:.2}\t{:.2}\t{:.2}",
            to_mm(self.gaps[0]),
            to_mm(self.gaps[1]),
            self.uneven
        )
    }
}
