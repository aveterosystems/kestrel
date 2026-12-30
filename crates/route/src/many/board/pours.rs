//! The filled copper of areas, as places where the nets they are of are joined.
//!
//! An area has too many places to go through them one by one for each net, so each place remembers its piece of
//! copper, and only a few of them are listed.

use ecad_connect::ItemId as Joined;
use ecad_model::{Board, Nm, Point, Rect};

use crate::many::board::grid::{Grid, Place, Window};

/// The number of a piece of filled copper. Zero is none.
pub(in crate::many) type Pour = u16;
/// Every so many places along and down, one is listed.
const LISTED: i32 = 20;

#[derive(Debug, Default)]
pub(in crate::many) struct Pours {
    /// The piece at each place. Empty when there is none anywhere.
    on: Vec<Pour>,
    windows: Vec<Window>,
    layers: Vec<usize>,
}

impl Pours {
    /// Adds a filled piece, and gives its number and some of its places. `None` when no place is in it.
    pub fn add(&mut self, board: &Board, grid: &Grid, item: Joined) -> Option<(Pour, Vec<Place>)> {
        let Joined::Fill { zone, fill } = item else { return None };
        let piece = board.zones.get(zone)?.fills.get(fill)?;
        let layer = grid.layers.iter().position(|&layer| layer == piece.layer)?;
        let number = Pour::try_from(self.windows.len() + 1).ok()?;
        if self.on.is_empty() {
            self.on = vec![0; grid.len()];
        }
        let (mut first, mut listed) = (None, Vec::new());
        rows(grid, &piece.outline, |x, y| {
            let place = grid.place(layer, x, y);
            self.on[place as usize] = number;
            first.get_or_insert(place);
            if x % LISTED == 0 && y % LISTED == 0 {
                listed.push(place);
            }
        });
        listed.push(first?);
        self.windows
            .push(grid.window(Rect::around(piece.outline.iter().copied())));
        self.layers.push(layer);
        Some((number, listed))
    }

    /// The piece at a place, or zero.
    pub fn at(&self, place: Place) -> Pour {
        self.on.get(place as usize).copied().unwrap_or_default()
    }

    /// How many places its box has.
    pub fn size(&self, pour: Pour) -> i64 {
        self.reach(pour).map_or(0, |(_, window)| window.size())
    }

    /// The layer of a piece, and the columns and rows that it is within.
    pub fn reach(&self, pour: Pour) -> Option<(usize, Window)> {
        let n = usize::from(pour).checked_sub(1)?;
        Some((*self.layers.get(n)?, *self.windows.get(n)?))
    }
}

/// Calls `each` with every column and row inside a ring.
pub(in crate::many) fn rows(grid: &Grid, ring: &[Point], mut each: impl FnMut(i32, i32)) {
    let window = grid.window(Rect::around(ring.iter().copied()));
    let sides = || ring.iter().zip(ring.iter().cycle().skip(1));
    let mut meets: Vec<f64> = Vec::new();
    for y in window.top..=window.bottom {
        let level = grid.point(0, y).y;
        let crossing = sides().filter(|(a, b)| (a.y > level) != (b.y > level));
        meets.clear();
        meets
            .extend(crossing.map(|(a, b)| a.x as f64 + (level - a.y) as f64 * (b.x - a.x) as f64 / (b.y - a.y) as f64));
        meets.sort_by(f64::total_cmp);
        for pair in meets.as_chunks::<2>().0 {
            let (from, to) = (pair[0].ceil() as Nm, pair[1].floor() as Nm);
            if from <= to {
                let columns = grid.window(Rect::around([Point::new(from, level), Point::new(to, level)]));
                (columns.left..=columns.right).for_each(|x| each(x, y));
            }
        }
    }
}
