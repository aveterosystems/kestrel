//! How well a reader follows panels on a sheet: signals and supplies lead from left to right and from top to bottom
//! (IEC 61082-1, clause 7.1.1), what works together stands together, blocks that are alike stand side by side, and the
//! paper is filled evenly. Which of these gives way to which is our own choice.

use crate::layout::Link;
use crate::squares::{Area, Cell};

use super::rows::Room;

/// What a link costs that leads back over the whole paper, and one that is as long as the paper.
const BACK: f64 = 4.0;
/// What is left of the first where a link leads to a row below, as from one line of a text to the next.
const NEXT_ROW: f64 = 0.2;
/// How far down the next row is at least, as a part of the paper.
const ROW: f64 = 0.2;
/// What the links of one panel say, all together.
const FLOW: f64 = 2.0;
const FAR: f64 = 1.2;
/// What it costs if a link leads up.
const UP: f64 = 1.0;
/// What it costs if what comes into the board stands at the end of the paper.
const LATE: f64 = 5.0;
/// What it costs if something without any links stands at the beginning of it.
const EARLY: f64 = 4.0;
/// What it costs if two blocks that are alike don't stand side by side.
const APART: f64 = 8.0;
/// What each pair costs that isn't in the order it was asked for.
const ORDER: f64 = 0.25;
/// What gaps between the frames cost, what a strip costs that is left over below all of them, and frames that are much
/// too large.
const GAPS: f64 = 20.0;
const EMPTY: f64 = 3.0;
const LOOSE: f64 = 1.0;
/// What it costs to move a panel that was there across the whole paper.
const MOVED: f64 = 1.0;

/// What is known of the panels.
pub(super) struct Wanted {
    pub least: Vec<Cell>,
    pub links: Vec<Link>,
    /// Those by which supplies come in.
    pub is_input: Vec<bool>,
    /// A number that panels have in common that are alike.
    pub alike: Vec<usize>,
    /// Where those are that were on the sheet before.
    pub was: Vec<Option<Area>>,
}

impl Wanted {
    pub fn cost(&self, frames: &[Area], room: &Room) -> f64 {
        let size = room.inside.size();
        // From 0 at the upper left to 1 at the lower right.
        let middle = |n: usize| {
            let frame = frames[n];
            let x = f64::from(frame.min.x.midpoint(frame.max.x) - room.inside.min.x) / f64::from(size.x);
            let y = f64::from(frame.min.y.midpoint(frame.max.y) - room.inside.min.y) / f64::from(size.y);
            (x, y)
        };
        let places: Vec<(f64, f64)> = (0..frames.len()).map(middle).collect();
        self.flow(&places)
            + self.order(&places)
            + self.twins(frames)
            + self.fill(frames, room)
            + self.moved(frames, size)
    }

    fn flow(&self, places: &[(f64, f64)]) -> f64 {
        let link = |link: &Link| {
            let ((from_x, from_y), (to_x, to_y)) = (places[link.from], places[link.to]);
            let (right, down) = (to_x - from_x, to_y - from_y);
            // One right below another is as good as beside it.
            let back = if right < -0.05 { BACK * (0.2 - right) } else { 0.0 };
            let back = if down > ROW { back * NEXT_ROW } else { back };
            let up = if down < -0.05 { UP } else { 0.0 };
            link.weight * (back + up + FAR * (right.abs() + down.abs()))
        };
        // Nine signals to one chip say no more than one, and more panels can be more out of order.
        let all: f64 = self.links.iter().map(|link| link.weight).sum();
        self.links.iter().map(link).sum::<f64>() / all.max(1.0) * FLOW * places.len() as f64
    }

    fn order(&self, places: &[(f64, f64)]) -> f64 {
        let count = places.len();
        let is_linked = |n: usize| self.links.iter().any(|link| link.from == n || link.to == n);
        let place = |n: usize| match (self.is_input[n], is_linked(n)) {
            (true, _) => LATE * (places[n].0 + places[n].1) / 2.0,
            (_, false) => EARLY * (1.0 - (places[n].0 + places[n].1) / 2.0),
            _ => 0.0,
        };
        let is_before = |a: usize, b: usize| places[a].0 + places[a].1 <= places[b].0 + places[b].1;
        let pairs = (0..count).flat_map(|a| (a + 1..count).map(move |b| (a, b)));
        let wrong = pairs.filter(|&(a, b)| !is_before(a, b)).count();
        (0..count).map(place).sum::<f64>() + ORDER * wrong as f64
    }

    /// Each with the next one that is like it. Where one feeds the other they are no channels but a chain.
    fn twins(&self, frames: &[Area]) -> f64 {
        let is_chain = |a: usize, b: usize| {
            self.links
                .iter()
                .any(|link| [(a, b), (b, a)].contains(&(link.from, link.to)))
        };
        let is_twin = |a: usize, b: usize| self.alike[a] == self.alike[b] && !is_chain(a, b);
        let next = |n: usize| (n + 1..frames.len()).find(|&other| is_twin(n, other));
        let pairs = (0..frames.len()).filter_map(|n| Some((frames[n], frames[next(n)?])));
        let cost = |(a, b): (Area, Area)| {
            let is_same = a.size() == b.size();
            let in_row = a.min.y == b.min.y && b.min.x > a.max.x && b.min.x - a.max.x <= super::rows::APART + 1;
            let in_stack = a.min.x == b.min.x && b.min.y > a.max.y && b.min.y - a.max.y <= super::rows::APART + 1;
            if is_same && (in_row || in_stack) { 0.0 } else { APART }
        };
        pairs.map(cost).sum()
    }

    fn fill(&self, frames: &[Area], room: &Room) -> f64 {
        let area = |size: Cell| f64::from(size.x) * f64::from(size.y);
        let bottom = frames
            .iter()
            .map(|frame| frame.max.y)
            .max()
            .unwrap_or(room.inside.min.y);
        let beside_title = Cell::new(room.title.size().x, (bottom - room.title.min.y + 1).max(0));
        let high = bottom - room.inside.min.y + 1;
        let over = area(Cell::new(room.inside.size().x, high)) - area(beside_title);
        let left = 1.0 - f64::from(high) / f64::from(room.inside.size().y);
        let used: f64 = frames.iter().map(|frame| area(frame.size())).sum();
        let loose = std::iter::zip(frames, &self.least).map(|(frame, least)| {
            let size = frame.size();
            let more = |now: i32, least: i32| (f64::from(now) / f64::from(least)).ln().powi(2);
            more(size.x, least.x) + more(size.y, least.y)
        });
        GAPS * (1.0 - used / over).max(0.0) + EMPTY * left + LOOSE * loose.sum::<f64>()
    }

    fn moved(&self, frames: &[Area], size: Cell) -> f64 {
        let was = std::iter::zip(frames, &self.was).filter_map(|(now, was)| Some((now, was.as_ref()?)));
        let far = was.map(|(now, was)| {
            let by = now.min - was.min;
            f64::from(by.x.abs()) / f64::from(size.x) + f64::from(by.y.abs()) / f64::from(size.y)
        });
        MOVED * far.sum::<f64>()
    }
}
