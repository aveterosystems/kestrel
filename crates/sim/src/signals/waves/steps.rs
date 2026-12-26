//! From one moment to the next.
//!
//! Where lines meet, each brings a wave `a` behind its impedance `z`, which is a source of `2a` behind `z`. The voltage
//! there is that of all those sources together, `Σ(2a/z) / Σ(1/z)`, and each line takes away what is left of it, `v − a`.
//! A line rarely takes a whole number of steps. The part that is left over lies at its second end, where a wave is read
//! between the last two steps, both on its way out and on its way back.

use super::Network;
use super::cells::Cells;

/// The cell of a line that is next to a place.
#[derive(Clone, Copy)]
struct End {
    cell: usize,
    /// One over its impedance.
    by: f64,
    late: f64,
    /// The waves that reached it and left it one step ago.
    came: f64,
    went: f64,
}

impl End {
    fn new(cells: &Cells, cell: usize, late: f64) -> Self {
        Self {
            cell,
            by: 1.0 / cells.ohms[cell],
            late,
            came: 0.0,
            went: 0.0,
        }
    }

    /// The wave that comes out of the line now.
    fn comes(&self, waves: &[f64]) -> f64 {
        waves[self.cell] + (self.came - waves[self.cell]) * self.late
    }
}

/// A place where lines end.
#[derive(Clone, Default)]
struct Meeting {
    begin: Vec<End>,
    end: Vec<End>,
    /// One over the driver's resistance, or nought.
    drives: f64,
    farads: f64,
    /// One over all that hangs here together.
    whole: f64,
    /// Of the capacitor: the current that it brings from the step before.
    brought: f64,
    volts: f64,
}

pub(super) struct Steps {
    pub cells: Cells,
    /// What reaches the end and the beginning of each cell now.
    onwards: Vec<f64>,
    back: Vec<f64>,
    /// The same one step later, while it is worked out.
    next: [Vec<f64>; 2],
    /// What the waves on both sides of the end of each cell count for in the voltage there.
    shares: Vec<[f64; 2]>,
    meetings: Vec<Meeting>,
    step: f64,
}

impl Steps {
    pub fn new(network: &Network, step: f64) -> Self {
        let cells = Cells::new(network, step);
        let mut meetings = vec![Meeting::default(); network.places];
        for line in cells.lines.iter().filter(|l| l.count > 0) {
            let last = line.first + line.count - 1;
            meetings[line.ends[0]].begin.push(End::new(&cells, line.first, 0.0));
            meetings[line.ends[1]].end.push(End::new(&cells, last, line.late));
        }
        let driver = &mut meetings[cells.place(network, network.driver.place)];
        driver.drives = 1.0 / network.driver.ohms;
        driver.whole += driver.drives;
        for load in &network.loads {
            let at = &mut meetings[cells.place(network, load.place)];
            at.farads += load.farads;
            at.whole += load.ohms.map_or(0.0, |ohms| 1.0 / ohms);
        }
        for at in &mut meetings {
            // A capacitor by the rule of trapezia is a resistor with a current beside it.
            let lines = at.begin.iter().chain(&at.end).map(|end| end.by);
            at.whole += lines.sum::<f64>() + 2.0 * at.farads / step;
        }
        let shares = cells
            .ohms
            .windows(2)
            .map(|z| [z[1], z[0]].map(|other| 2.0 * other / (z[0] + z[1])));
        let count = cells.ohms.len();
        Self {
            shares: shares.collect(),
            cells,
            onwards: vec![0.0; count],
            back: vec![0.0; count],
            next: [vec![0.0; count], vec![0.0; count]],
            meetings,
            step,
        }
    }

    /// Goes on by one step, with the driver at `volts`.
    pub fn go_on(&mut self, volts: f64) {
        let [onwards, back] = &mut self.next;
        for line in self.cells.lines.iter().filter(|l| l.count > 1) {
            let (first, last) = (line.first, line.first + line.count - 1);
            let (from, to) = (&self.onwards[first..last], &self.back[first + 1..=last]);
            let (away, returned) = (&mut onwards[first + 1..=last], &mut back[first..last]);
            let ways = from.iter().zip(to).zip(&self.shares[first..last]);
            for (((a, b), share), (on, returned)) in ways.zip(away.iter_mut().zip(returned)) {
                let volts = a * share[0] + b * share[1];
                (*on, *returned) = (volts - b, volts - a);
            }
        }
        for at in &mut self.meetings {
            let begin = at.begin.iter().map(|end| 2.0 * end.comes(&self.back) * end.by);
            let end = at.end.iter().map(|end| 2.0 * end.comes(&self.onwards) * end.by);
            let current = begin.chain(end).sum::<f64>() + volts * at.drives + at.brought;
            at.volts = if at.whole > 0.0 { current / at.whole } else { 0.0 };
            // What charges it now is this voltage's share less what it brought. It brings both to the next step.
            at.brought = 4.0 * at.farads / self.step * at.volts - at.brought;
            let sides = [
                (&mut at.begin, &self.back, &mut *onwards),
                (&mut at.end, &self.onwards, &mut *back),
            ];
            for (ends, comes, goes) in sides {
                for end in ends {
                    let leaves = at.volts - end.comes(comes);
                    goes[end.cell] = leaves + (end.went - leaves) * end.late;
                    (end.came, end.went) = (comes[end.cell], leaves);
                }
            }
        }
        std::mem::swap(&mut self.onwards, onwards);
        std::mem::swap(&mut self.back, back);
    }

    /// The voltage at a place now.
    pub fn at_place(&self, place: usize) -> f64 {
        self.meetings[place].volts
    }

    /// The voltage now so many cells down a line.
    pub fn along(&self, line: usize, cells: usize) -> f64 {
        let line = &self.cells.lines[line];
        match cells {
            0 => self.at_place(line.ends[0]),
            n if n >= line.count => self.at_place(line.ends[1]),
            // The waves that met in this step were put aside by it.
            n => {
                let [onwards, back] = &self.next;
                let cell = line.first + n - 1;
                onwards[cell] * self.shares[cell][0] + back[cell + 1] * self.shares[cell][1]
            }
        }
    }
}
