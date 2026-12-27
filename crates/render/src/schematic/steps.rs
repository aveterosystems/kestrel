//! What is drawn, as lists for the graphics card in the order it goes there.

use std::{collections::HashSet, ops::Range};

use ecad_nets::Item;

use super::painter::Level;
use crate::{
    flat::prims::Ink,
    mesh::{Local, Vertex},
};

/// Things drawn together, so that a frame can skip what is out of view: triangles, then solids over them.
#[derive(Clone, Debug)]
pub struct Step {
    pub indices: Range<u32>,
    pub inks: Range<u32>,
    pub min: Local,
    pub max: Local,
    /// The largest fading size in it. Zero if anything in it never fades.
    pub size: f32,
    /// When the light gets to its triangles.
    pub far: u32,
}

/// Lists for the graphics card.
#[derive(Debug, Default)]
pub struct Drawing {
    pub inks: Vec<Ink>,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub steps: Vec<Step>,
    /// How many of the steps lie under the pictures on the sheet.
    pub under: usize,
    /// What belongs to which thing on the sheet, in the order it is drawn.
    pieces: Vec<Piece>,
}

/// Something drawn for one thing on the sheet.
#[derive(Debug)]
struct Piece {
    owner: Item,
    indices: Range<u32>,
    inks: Range<u32>,
}

/// What is not drawn any more of a drawing on the graphics card.
#[derive(Debug, Default)]
pub struct Hidden {
    /// Solids, in order and apart from each other.
    inks: Vec<Range<u32>>,
    /// Where the triangles start of each area.
    areas: HashSet<u32>,
}

impl Hidden {
    pub fn has_area(&self, indices: &Range<u32>) -> bool {
        self.areas.contains(&indices.start)
    }

    /// The parts of a run of solids that are still drawn.
    pub fn shown(&self, run: Range<u32>) -> impl Iterator<Item = Range<u32>> {
        let first = self.inks.partition_point(|h| h.end <= run.start);
        let mut from = run.start;
        let mut gaps = self.inks[first..].iter().take_while(move |h| h.start < run.end);
        let mut is_over = false;
        std::iter::from_fn(move || {
            if is_over {
                return None;
            }
            let gap = gaps.next();
            is_over = gap.is_none();
            let part = from..gap.map_or(run.end, |h| h.start);
            from = gap.map_or(run.end, |h| h.end);
            Some(part)
        })
        .filter(|part| !part.is_empty())
    }
}

/// The most lines that go together in one step.
const MOST: u32 = 256;

impl Drawing {
    /// The same with its steps in the order they are drawn, and neighbours joined. Each step has a level, and
    /// what it is part of.
    pub fn ordered(self, levels: &[Level], owners: &[Option<Item>]) -> Self {
        let mut order: Vec<_> = (0..self.steps.len())
            .map(|i| {
                // Areas stay in the order they came, as they can lie over each other.
                let near = if levels[i] == Level::Fill {
                    0
                } else {
                    square(&self.steps[i])
                };
                (levels[i], near, i)
            })
            .collect();
        order.sort_unstable();
        let mut inks = Vec::with_capacity(self.inks.len());
        let mut steps: Vec<Step> = vec![];
        let mut pieces = Vec::with_capacity(self.steps.len());
        let mut last = None;
        let mut under = 0;
        for (level, _, i) in order {
            let step = &self.steps[i];
            let first = inks.len() as u32;
            inks.extend_from_slice(&self.inks[step.inks.start as usize..step.inks.end as usize]);
            let run = first..inks.len() as u32;
            pieces.extend(owners[i].map(|owner| Piece {
                owner,
                indices: step.indices.clone(),
                inks: run.clone(),
            }));
            match steps.last_mut() {
                Some(l) if step.indices.is_empty() && last == Some(level) && run.end - l.inks.start < MOST => {
                    l.join(step, run.end);
                }
                _ => steps.push(Step {
                    inks: run,
                    ..step.clone()
                }),
            }
            last = Some(level);
            if level < Level::Picture {
                under = steps.len();
            }
        }
        Self {
            inks,
            steps,
            under,
            pieces,
            ..self
        }
    }

    /// Leaves out what some things are drawn with.
    pub fn without(&self, is_gone: impl Fn(Item) -> bool) -> Hidden {
        let mut hidden = Hidden::default();
        for piece in self.pieces.iter().filter(|p| is_gone(p.owner)) {
            if !piece.indices.is_empty() {
                hidden.areas.insert(piece.indices.start);
            }
            match hidden.inks.last_mut() {
                Some(last) if last.end == piece.inks.start => last.end = piece.inks.end,
                _ => hidden.inks.push(piece.inks.clone()),
            }
        }
        hidden
    }
}

impl Step {
    /// Takes in another step, whose lines end at `end`.
    fn join(&mut self, other: &Self, end: u32) {
        self.inks.end = end;
        for i in 0..2 {
            self.min[i] = self.min[i].min(other.min[i]);
            self.max[i] = self.max[i].max(other.max[i]);
        }
        self.size = if self.size == 0.0 || other.size == 0.0 {
            0.0
        } else {
            self.size.max(other.size)
        };
    }
}

/// Squares of about 17 mm, numbered so that those close together mostly have close numbers.
fn square(step: &Step) -> i32 {
    let [x, y] = [0, 1].map(|i| (step.min[i] >> 24) + 64);
    (0..8).fold(0, |n, i| n | (x >> i & 1) << (2 * i) | (y >> i & 1) << (2 * i + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_is_drawn_without_what_is_hidden_in_it() {
        let hidden = Hidden {
            inks: vec![2..4, 6..9, 20..30],
            areas: HashSet::new(),
        };
        let shown = |run| hidden.shown(run).map(|r| (r.start, r.end)).collect::<Vec<_>>();
        assert_eq!(shown(0..12), [(0, 2), (4, 6), (9, 12)]);
        assert_eq!(shown(3..7), [(4, 6)]);
        assert_eq!(shown(6..9), []);
        assert_eq!(shown(10..20), [(10, 20)]);
        assert_eq!(shown(25..40), [(30, 40)]);
    }
}
