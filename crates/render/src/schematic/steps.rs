//! What is drawn, as lists for the graphics card in the order it goes there.

use std::ops::Range;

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
}

/// The most lines that go together in one step.
const MOST: u32 = 256;

impl Drawing {
    /// The same with its steps in the order they are drawn, and neighbours joined. Each step has a level.
    pub fn ordered(self, levels: &[Level]) -> Self {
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
        let mut last = None;
        for (level, _, i) in order {
            let step = &self.steps[i];
            let first = inks.len() as u32;
            inks.extend_from_slice(&self.inks[step.inks.start as usize..step.inks.end as usize]);
            let run = first..inks.len() as u32;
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
        }
        Self { inks, steps, ..self }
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
