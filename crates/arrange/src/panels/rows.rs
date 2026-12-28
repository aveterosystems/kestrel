//! Panels in bands across the paper, each band of stacks side by side. Every band fills the width and every stack the
//! height of its band, as far as its panels may grow, so that edges are in line and little of the paper is left over.
//!
//! This is a slicing floorplan of two cuts, after R. H. J. M. Otten, "Automatic floorplan design" (Design Automation
//! Conference 1982).

use crate::squares::{Area, Cell};

/// Between two frames, 2.54 mm.
pub(super) const APART: i32 = 2;
/// How much wider and higher than it needs to be a panel may get. A small one in a very large frame looks lost.
const WIDER: f64 = 1.9;
const HIGHER: f64 = 1.6;
/// How much higher one may get to end in line with those beside it. Where that isn't enough, edges out of line look
/// better than a small drawing in a tall frame.
const IN_LINE: f64 = 2.0;

/// How a panel comes after the one before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum After {
    Below,
    Beside,
    /// At the left again, below everything so far.
    InNewBand,
}

/// Where the panels go, without a single place.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Rows(pub Vec<(usize, After)>);

/// What panels may cover.
#[derive(Clone, Copy, Debug)]
pub(super) struct Room {
    pub inside: Area,
    /// The title block at the lower right, with the room that panels keep from it.
    pub title: Area,
}

impl Room {
    pub fn on(paper: (i64, i64)) -> Self {
        let (inside, title) = crate::layout::frame(paper);
        Self {
            inside,
            title: title.grown(APART - 1),
        }
    }
}

type Stack = Vec<usize>;

impl Rows {
    fn bands(&self) -> Vec<Vec<Stack>> {
        let mut bands: Vec<Vec<Stack>> = Vec::new();
        for &(panel, after) in &self.0 {
            match (after, bands.last_mut()) {
                (After::Below, Some(band)) => match band.last_mut() {
                    Some(stack) => stack.push(panel),
                    None => band.push(vec![panel]),
                },
                (After::Beside, Some(band)) => band.push(vec![panel]),
                _ => bands.push(vec![vec![panel]]),
            }
        }
        bands
    }

    /// The frame of each panel, or by how much they don't fit. `least` is the smallest that each may be.
    pub fn frames(&self, least: &[Cell], room: &Room) -> Result<Vec<Area>, i32> {
        let bands: Vec<Band> = self.bands().into_iter().map(|stacks| Band::of(stacks, least)).collect();
        let size = room.inside.size();
        let high: i32 = bands.iter().map(|band| band.high + APART).sum::<i32>() - APART;
        let over = bands.iter().map(|band| (band.wide - size.x).max(0)).sum::<i32>() + (high - size.y).max(0);
        if over > 0 {
            return Err(over);
        }
        let mut why = 1;
        for part in [1.0, 0.7, 0.4, 0.2, 0.0] {
            let mut frames = vec![Area::EMPTY; least.len()];
            let more = part * f64::from(size.y - high) / f64::from(high);
            let mut top = room.inside.min.y;
            let mut fits = Ok(());
            for band in &bands {
                let height = band.high + (f64::from(band.high) * more.min(HIGHER - 1.0)) as i32;
                fits = fits.and_then(|()| band.fill(least, room, (top, height), &mut frames));
                top += height + APART;
            }
            match fits {
                Ok(()) => return Ok(frames),
                Err(over) => why = over,
            }
        }
        Err(why)
    }
}

struct Band {
    stacks: Vec<Stack>,
    /// The least that each stack needs, and all of them.
    sizes: Vec<Cell>,
    wide: i32,
    high: i32,
}

impl Band {
    fn of(stacks: Vec<Stack>, least: &[Cell]) -> Self {
        let size = |stack: &Stack| {
            let wide = stack.iter().map(|&n| least[n].x).max().unwrap_or(0);
            Cell::new(wide, stack.iter().map(|&n| least[n].y + APART).sum::<i32>() - APART)
        };
        let sizes: Vec<Cell> = stacks.iter().map(size).collect();
        Self {
            wide: sizes.iter().map(|size| size.x + APART).sum::<i32>() - APART,
            high: sizes.iter().map(|size| size.y).max().unwrap_or(0),
            sizes,
            stacks,
        }
    }

    /// Fills the width of the paper, with the stacks above the title block ending there, or else the width beside it.
    fn fill(&self, least: &[Cell], room: &Room, rows: (i32, i32), frames: &mut [Area]) -> Result<(), i32> {
        let inside = room.inside;
        self.across(least, room, (inside.min.x, inside.max.x), rows, frames)
            .or_else(|_| self.across(least, room, (inside.min.x, room.title.min.x - 1), rows, frames))
    }

    fn across(
        &self,
        least: &[Cell],
        room: &Room,
        (left, right): (i32, i32),
        (top, height): (i32, i32),
        frames: &mut [Area],
    ) -> Result<(), i32> {
        let spare = right - left + 1 - self.wide;
        if spare < 0 {
            return Err(-spare);
        }
        let widths: Vec<i32> = self.sizes.iter().map(|size| size.x).collect();
        let mut x = left;
        for ((stack, size), wide) in std::iter::zip(&self.stacks, &self.sizes).zip(shared(&widths, spare, WIDER)) {
            let is_above_title = x + wide > room.title.min.x;
            let end = top + height - 1;
            let end = if is_above_title {
                end.min(room.title.min.y - 1)
            } else {
                end
            };
            let spare = end - top + 1 - size.y;
            if spare < 0 {
                return Err(-spare);
            }
            let most = if f64::from(size.y + spare) <= IN_LINE * f64::from(size.y) {
                f64::INFINITY
            } else {
                HIGHER
            };
            let heights: Vec<i32> = stack.iter().map(|&n| least[n].y).collect();
            let mut y = top;
            for (&n, high) in std::iter::zip(stack, shared(&heights, spare, most)) {
                let min = Cell::new(x, y);
                frames[n] = Area {
                    min,
                    max: min + Cell::new(wide - 1, high - 1),
                };
                y += high + APART;
            }
            x += wide + APART;
        }
        Ok(())
    }
}

/// Lengths with something more shared out among them by how long they are, none longer than so many times itself.
fn shared(lengths: &[i32], more: i32, most: f64) -> Vec<i32> {
    let all: i32 = lengths.iter().sum();
    let (mut before, mut given) = (0, 0);
    let share = |&length: &i32| {
        before += length;
        let until = (f64::from(more) * (f64::from(before) / f64::from(all)).min(1.0)).round() as i32;
        let own = until - given;
        given = until;
        length + own.min((f64::from(length) * (most - 1.0)).min(1e9) as i32)
    };
    lengths.iter().map(share).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_fill_the_paper_and_keep_apart() {
        let room = Room::on((297_000_000, 210_000_000));
        let least = [
            Cell::new(40, 30),
            Cell::new(50, 40),
            Cell::new(60, 30),
            Cell::new(70, 35),
            Cell::new(50, 20),
        ];
        let order = [
            After::InNewBand,
            After::Beside,
            After::Beside,
            After::InNewBand,
            After::Below,
        ];
        let frames = Rows(order.into_iter().enumerate().collect())
            .frames(&least, &room)
            .unwrap();
        for (n, frame) in frames.iter().enumerate() {
            assert!(room.inside.holds(frame) && !frame.meets(&room.title));
            assert!(frame.size().x >= least[n].x && frame.size().y >= least[n].y);
            assert!(frames[..n].iter().all(|other| !other.grown(APART - 1).meets(frame)));
        }
        // The first band reaches from one side to the other.
        assert_eq!(
            (frames[0].min.x, frames[2].max.x),
            (room.inside.min.x, room.inside.max.x)
        );
        assert_eq!(frames[0].min.y, frames[1].min.y);
    }

    #[test]
    fn a_low_panel_beside_a_high_one_is_not_pulled_to_its_height() {
        let room = Room::on((297_000_000, 210_000_000));
        let rows = Rows(vec![(0, After::InNewBand), (1, After::Beside)]);
        let frames = rows.frames(&[Cell::new(60, 20), Cell::new(60, 120)], &room).unwrap();
        assert_eq!(frames[0].min.y, frames[1].min.y);
        assert!(f64::from(frames[0].size().y) <= 20.0 * HIGHER, "{frames:?}");
    }

    #[test]
    fn what_is_too_wide_says_by_how_much() {
        let room = Room::on((297_000_000, 210_000_000));
        let wide = room.inside.size().x + 7;
        assert_eq!(
            Rows(vec![(0, After::Below)]).frames(&[Cell::new(wide, 10)], &room),
            Err(7)
        );
    }
}
