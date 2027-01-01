//! An edge from its first moment until all is quiet, with a picture of every line at even moments.

use std::sync::atomic::{AtomicBool, Ordering};

use super::cells::Row;
use super::reading::{Reader, Reading};
use super::steps::Steps;
use super::{Line, Network};

/// Steps while the edge rises from 10 to 90 %. docs/SIGNALS.md says what twice as many would change.
pub(in crate::signals) const FINE: f64 = 200.0;
/// Of those steps, so many go by from one picture to the next, and a wave crosses so many cells from one spot that is
/// kept to the next.
const EVERY: usize = 20;
const APART: usize = 10;
/// The driver's edge begins so many times its rise from 10 to 90 % before its middle. 0.003 % are over by then.
const BEFORE: f64 = 1.57;
/// All is quiet once no place is further than this from where it comes to rest, as a share of the driver's step.
const QUIET: f64 = 0.01;
/// The most pictures. Beyond that every other one is let go.
const PICTURES: usize = 2000;
/// The pictures end after so many times the rise and the way down all lines. The figures go on until all is quiet.
const CROSSINGS: f64 = 8.0;
/// The most work, in cells times steps. It takes about a second.
const WORK: f64 = 1.5e9;

/// What came of an edge.
#[derive(Clone, Debug)]
pub struct Run {
    /// Seconds after the middle of the driver's edge of the first picture, and from each to the next.
    pub first: f64,
    pub every: f64,
    /// The voltage at every spot, as a share of [`Run::level`].
    pub pictures: Vec<Vec<f32>>,
    lines: Vec<Spots>,
    /// The voltages at each place asked for at the moments of the pictures, and its figures.
    pub traces: Vec<Vec<f32>>,
    pub readings: Vec<Reading>,
    /// Where all comes to rest, as a share of the driver's step. With buffers of IBIS models the higher of where it
    /// rests before and after, in volts.
    pub level: f64,
    /// In volts with buffers of IBIS models: where it rests before and after.
    pub levels: [f64; 2],
    /// With buffers of IBIS models, the volts at each place asked for at every step, from [`Run::first`] on.
    pub fine: Vec<Vec<f32>>,
    pub step: f64,
    /// Whether it was quiet in the end, or still ringing when the work got too much.
    pub quiet: bool,
}

/// Where the spots of a line are in a picture. The first and the last are its ends.
#[derive(Clone, Debug)]
struct Spots {
    first: usize,
    last: usize,
    /// How many steps a wave needs from one end to the other.
    steps: f64,
}

impl Run {
    /// Where the voltage some way down a line is found in a picture: a spot, and how far from there to the next.
    pub fn spot(&self, line: usize, share: f64) -> (u32, f32) {
        let Spots { first, last, steps } = self.lines[line];
        let at = share.clamp(0.0, 1.0) * steps;
        let spot = ((at / APART as f64) as usize).min(last - first - 1);
        let from = (spot * APART) as f64;
        let to = if first + spot + 1 == last {
            steps
        } else {
            from + APART as f64
        };
        let part = if to > from { (at - from) / (to - from) } else { 0.0 };
        ((first + spot) as u32, part as f32)
    }
}

/// Follows the driver's edge down every line, and reads the voltage at some places. `None` once `stop` is set.
pub fn run(network: &Network, places: &[usize], stop: &AtomicBool) -> Option<Run> {
    run_with(network, places, network.driver.edge.long_rise() / FINE, stop)
}

/// The same with steps of so many seconds.
pub(in crate::signals) fn run_with(network: &Network, places: &[usize], step: f64, stop: &AtomicBool) -> Option<Run> {
    let mut steps = Steps::new(network, step);
    let edge = network.driver.edge;
    let levels = network.levels();
    let level = levels[0].abs().max(levels[1].abs());
    let swing = match levels[1] - levels[0] {
        tiny if tiny.abs() < 1e-9 => 1.0,
        swing => swing,
    };
    let first = -BEFORE * edge.long_rise();
    let kept: Vec<Vec<usize>> = steps.cells.lines.iter().map(|line| spots(line.count)).collect();
    let watched: Vec<usize> = places.iter().map(|&p| steps.cells.place(network, p)).collect();
    let mut readers: Vec<Reader> = places.iter().map(|_| Reader::new()).collect();
    let mut out = Run {
        first,
        every: step * EVERY as f64,
        pictures: vec![],
        lines: lines(&steps, &kept),
        traces: vec![vec![]; places.len()],
        readings: vec![],
        level,
        levels,
        fine: vec![vec![]; if network.dies.is_empty() { 0 } else { places.len() }],
        step,
        quiet: false,
    };
    // An echo may be out of sight of every spot for no longer than this.
    let way = longest(&network.lines);
    let patience = 2.0 * edge.long_rise() + 2.0 * way;
    steps.rest(levels[0]);
    if !network.dies.is_empty() {
        // Buffers and loads first find the currents that flow at rest.
        let before = (patience / step).ceil() as usize;
        for number in (1..=before).rev() {
            steps.go_on(first - step * number as f64, 0.0);
        }
    }
    let last_picture = CROSSINGS * (edge.long_rise() + way);
    let most = (WORK / steps.cells.ohms.len().max(1) as f64) as usize;
    let (mut every, mut loud) = (EVERY, first);
    for number in 0..most.max(EVERY) {
        let seconds = first + step * number as f64;
        steps.go_on(seconds, edge.height(seconds));
        for (reader, &place) in readers.iter_mut().zip(&watched) {
            reader.take(seconds, (steps.at_place(place) - levels[0]) / swing);
        }
        for (fine, &place) in out.fine.iter_mut().zip(&watched) {
            fine.push(steps.at_place(place) as f32);
        }
        if number % every != 0 {
            continue;
        }
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        let volts = |(line, kept): (usize, &Vec<usize>)| -> Vec<f64> {
            kept.iter().map(|&cells| steps.along(line, cells)).collect()
        };
        let picture: Vec<f64> = kept.iter().enumerate().flat_map(volts).collect();
        if picture
            .iter()
            .any(|volts| (volts - levels[1]).abs() > QUIET * swing.abs())
        {
            loud = seconds;
        }
        if seconds <= last_picture {
            let picture = picture.iter().map(|volts| (volts / level) as f32);
            out.pictures.push(picture.collect());
            for (trace, &place) in out.traces.iter_mut().zip(&watched) {
                trace.push((steps.at_place(place) / level) as f32);
            }
        }
        if seconds > loud + patience {
            out.quiet = true;
            break;
        }
        // The pictures go on from an even one, so that they stay the same time apart.
        if out.pictures.len() > PICTURES && out.pictures.len() % 2 == 1 {
            thin(&mut out.pictures);
            out.traces.iter_mut().for_each(thin);
            every *= 2;
        }
    }
    out.every = step * every as f64;
    let shown = ((loud - first) / out.every) as usize + EVERY;
    out.pictures.truncate(shown);
    out.traces.iter_mut().for_each(|trace| trace.truncate(shown));
    out.readings = readers.iter().map(Reader::reading).collect();
    Some(out)
}

/// Lets every other one go, and keeps the first.
fn thin<T>(all: &mut Vec<T>) {
    let mut number = 0;
    all.retain(|_| {
        number += 1;
        number % 2 == 1
    });
}

/// The cells after which the voltage of a line is kept: both of its ends, and even places between them.
fn spots(count: usize) -> Vec<usize> {
    let mut out: Vec<usize> = (0..count.max(1)).step_by(APART).collect();
    out.push(count);
    out
}

fn lines(steps: &Steps, kept: &[Vec<usize>]) -> Vec<Spots> {
    let mut first = 0;
    let one = |(line, kept): (&Row, &Vec<usize>)| {
        let from = first;
        first += kept.len();
        Spots {
            first: from,
            last: first - 1,
            steps: line.count as f64 + line.late,
        }
    };
    steps.cells.lines.iter().zip(kept).map(one).collect()
}

/// Seconds down all lines one after the other, which no way through them is longer than.
fn longest(lines: &[Line]) -> f64 {
    lines.iter().flat_map(|line| &line.parts).map(|part| part.delay).sum()
}
