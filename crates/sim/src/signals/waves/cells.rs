//! Lines cut into cells that a wave crosses in one step.

use super::{Line, Network, Part};
use crate::sets::Sets;

/// Every line of a network in cells.
pub(super) struct Cells {
    /// The impedance of each cell, line after line.
    pub ohms: Vec<f64>,
    /// The resistance in series along each cell.
    pub resistance: Vec<f64>,
    pub lines: Vec<Row>,
}

/// The cells of one line. A line that is shorter than half a step has none, and its ends are one place.
pub(super) struct Row {
    pub first: usize,
    pub count: usize,
    pub ends: [usize; 2],
    /// The part of a step that a wave needs on top of a whole one for each cell.
    pub late: f64,
}

impl Cells {
    pub fn new(network: &Network, step: f64) -> Self {
        let cut: Vec<(Vec<Cell>, f64)> = network.lines.iter().map(|line| cut(&line.parts, step)).collect();
        let mut same = Sets::new(network.places);
        for (line, _) in network
            .lines
            .iter()
            .zip(&cut)
            .filter(|(_, (cells, _))| cells.is_empty())
        {
            same.join(line.ends[0] as u32, line.ends[1] as u32);
        }
        let (mut ohms, mut resistance) = (vec![], vec![]);
        let mut lines = vec![];
        for (line, (cells, late)) in network.lines.iter().zip(cut) {
            lines.push(Row {
                first: ohms.len(),
                count: cells.len(),
                ends: line.ends.map(|end| same.find(end as u32) as usize),
                late,
            });
            ohms.extend(cells.iter().map(|cell| cell.ohms()));
            resistance.extend(cells.iter().map(|cell| cell.resistance));
        }
        Self {
            ohms,
            resistance,
            lines,
        }
    }

    /// The place that now stands for one of the network's.
    pub fn place(&self, network: &Network, place: usize) -> usize {
        let ends = |(line, row): (&Line, &Row)| {
            let at = line.ends.iter().position(|end| *end == place)?;
            Some(row.ends[at])
        };
        network.lines.iter().zip(&self.lines).find_map(ends).unwrap_or(place)
    }
}

/// What lies within a cell, which an edge cannot tell apart. The inductance is the delay times the impedance, and the
/// capacitance the delay over it.
#[derive(Clone, Copy, Default)]
struct Cell {
    henries: f64,
    farads: f64,
    resistance: f64,
}

impl Cell {
    fn delay(self) -> f64 {
        (self.henries * self.farads).sqrt()
    }

    fn ohms(self) -> f64 {
        (self.henries / self.farads).sqrt()
    }

    fn and(self, part: Part, delay: f64) -> Self {
        let share = if part.delay > 0.0 { delay / part.delay } else { 0.0 };
        Self {
            henries: self.henries + delay * part.ohms,
            farads: self.farads + delay / part.ohms,
            resistance: self.resistance + part.resistance * share,
        }
    }

    /// How much of a part it takes until a wave needs `step` to cross it.
    fn room(self, part: Part, step: f64) -> f64 {
        // (henries + t·ohms) · (farads + t/ohms) = step²
        let half = (self.henries / part.ohms + self.farads * part.ohms) / 2.0;
        let missing = step * step - self.henries * self.farads;
        missing / (half + (half * half + missing).sqrt())
    }
}

/// The cells of a line, and the part of a step that is left over. The last cell takes that as well. A line shorter
/// than half a step has no cells.
fn cut(parts: &[Part], step: f64) -> (Vec<Cell>, f64) {
    let mut full: Vec<Cell> = vec![];
    let mut cell = Cell::default();
    for part in parts {
        let mut left = part.delay;
        loop {
            let room = cell.room(*part, step);
            if left < room {
                cell = cell.and(*part, left);
                break;
            }
            full.push(cell.and(*part, room));
            cell = Cell::default();
            left -= room;
        }
    }
    let late = cell.delay() / step;
    match full.last_mut() {
        Some(last) => {
            last.henries += cell.henries;
            last.farads += cell.farads;
            last.resistance += cell.resistance;
        }
        None if late >= 0.5 => return (vec![cell], 0.0),
        None => return (vec![], 0.0),
    }
    (full, late)
}
