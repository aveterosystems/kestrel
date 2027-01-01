//! One corner of a model as currents against voltage, and how far the pullup and the pulldown are on while it switches.
//!
//! The current into the die is `ku·Ipu + kd·Ipd + Ipc + Igc`, each part read from its table against the voltage across
//! it. While a driver switches, `ku` and `kd` move between nought and one. With two waveforms into different loads
//! they follow from two equations at each moment, one for each load: P. Tehrani and others, *Extraction of transient
//! behavioral model of digital I/O buffers from IBIS*, IEEE ECTC 1996, as KiCad's kibis.cpp does it. With one
//! waveform the two are taken to add up to one, and with only a [Ramp] `ku` rises in a straight line over the time the
//! ramp takes from 0 to 100 %, as in kibis.cpp.

use super::{Corner, Kind, Model, Table, Waveform};

/// So many moments are worked out over the longest waveform.
const MOMENTS: usize = 2000;

/// A determinant smaller than this share of its parts means the two loads tell nothing apart.
const ALIKE: f64 = 1e-9;

/// One corner of a model.
#[derive(Clone, Debug, PartialEq)]
pub struct Buffer {
    /// Pullup, pulldown, power clamp and ground clamp: volts across each and amps into the pin.
    tables: [Vec<(f64, f64)>; 4],
    /// The voltage each part is measured from.
    references: [f64; 4],
    pub c_comp: f64,
    /// The supply of this corner.
    pub supply: f64,
}

/// How far the pullup and the pulldown are on, against seconds since a driver began to switch.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Switching {
    pub times: Vec<f64>,
    pub ku: Vec<f64>,
    pub kd: Vec<f64>,
}

impl Buffer {
    /// The figures of one corner. Where a reference is not given, it is the supply or ground.
    pub fn new(model: &Model, corner: Corner) -> Self {
        let supply = corner.of(model.voltage);
        let usual = [supply, 0.0, supply, 0.0];
        let references = std::array::from_fn(|at| match corner.of(model.references[at]) {
            given if given.is_finite() => given,
            _ => usual[at],
        });
        let tables = [&model.pullup, &model.pulldown, &model.power_clamp, &model.gnd_clamp];
        Self {
            tables: tables.map(|table| of_corner(table, corner)),
            references,
            c_comp: corner.of(model.c_comp).max(0.0),
            supply,
        }
    }

    /// Amps into the die at so many volts, with the pullup and the pulldown on by `ku` and `kd`, and how that changes
    /// with the voltage.
    pub fn current(&self, volts: f64, ku: f64, kd: f64) -> (f64, f64) {
        let mut out = (0.0, 0.0);
        for (at, share) in [ku, kd, 1.0, 1.0].into_iter().enumerate() {
            let (amps, slope) = self.part(at, volts);
            out.0 += share * amps;
            out.1 += share * slope;
        }
        out
    }

    /// Of one part: amps into the die and their slope against the die's voltage.
    fn part(&self, at: usize, volts: f64) -> (f64, f64) {
        // The tables of the pullup and the power clamp are against the voltage below their reference.
        let is_below = at.is_multiple_of(2);
        let across = if is_below {
            self.references[at] - volts
        } else {
            volts - self.references[at]
        };
        let (amps, slope) = interpolate(&self.tables[at], across);
        (amps, if is_below { -slope } else { slope })
    }
}

impl Switching {
    /// The switching of a driver for a rising or a falling edge, at one corner. `None` if it can't switch.
    pub fn new(model: &Model, buffer: &Buffer, corner: Corner, is_rising: bool) -> Option<Self> {
        if !model.kind.drives() {
            return None;
        }
        let waveforms = if is_rising { &model.rising } else { &model.falling };
        let usable: Vec<&Waveform> = waveforms.iter().filter(|w| w.rows.len() >= 2).collect();
        let both = model.kind == Kind::Output || matches!(model.kind, Kind::InputOutput | Kind::ThreeState);
        match usable[..] {
            [first, second, ..] if both => Some(two_waveforms(buffer, corner, [first, second], is_rising)),
            [first, ..] => Some(one_waveform(model.kind, buffer, corner, first, is_rising)),
            [] => ramp(model, corner, is_rising),
        }
    }

    /// `ku` and `kd` so many seconds after switching began: as they began before it, and as they ended after.
    pub fn at(&self, seconds: f64) -> (f64, f64) {
        let at = self.times.partition_point(|t| *t <= seconds);
        match at {
            0 => (self.ku[0], self.kd[0]),
            n if n == self.times.len() => (self.ku[n - 1], self.kd[n - 1]),
            n => {
                let share = (seconds - self.times[n - 1]) / (self.times[n] - self.times[n - 1]);
                let between = |of: &[f64]| of[n - 1] + (of[n] - of[n - 1]) * share;
                (between(&self.ku), between(&self.kd))
            }
        }
    }

    /// When it has stopped changing.
    pub fn end(&self) -> f64 {
        self.times.last().copied().unwrap_or(0.0)
    }
}

/// The rows of a table at one corner, with the typical figure where that corner has none, from the lowest voltage up.
fn of_corner(table: &Table, corner: Corner) -> Vec<(f64, f64)> {
    let rows = table.iter().map(|(volts, amps)| (*volts, corner.of(*amps)));
    let mut rows: Vec<(f64, f64)> = rows
        .filter(|(volts, amps)| volts.is_finite() && amps.is_finite())
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows
}

/// A table read between its rows, and beyond its ends along its first and last pieces, with the slope there.
fn interpolate(rows: &[(f64, f64)], x: f64) -> (f64, f64) {
    match rows {
        [] => (0.0, 0.0),
        [(_, y)] => (*y, 0.0),
        _ => {
            let at = rows.partition_point(|(x0, _)| *x0 <= x).clamp(1, rows.len() - 1);
            let ((x0, y0), (x1, y1)) = (rows[at - 1], rows[at]);
            let slope = (y1 - y0) / (x1 - x0);
            (y0 + slope * (x - x0), slope)
        }
    }
}

/// The voltage of a waveform at one corner, so many seconds in, and how fast it moves then. At its first moment it is
/// at rest.
pub(super) fn volts_at(waveform: &Waveform, corner: Corner, seconds: f64) -> (f64, f64) {
    let rows: Vec<(f64, f64)> = waveform.rows.iter().map(|(t, v)| (*t, corner.of(*v))).collect();
    match rows.partition_point(|(t, _)| *t < seconds) {
        0 => (rows[0].1, 0.0),
        n if n == rows.len() => (rows[n - 1].1, 0.0),
        _ => interpolate(&rows, seconds),
    }
}

/// The moments the coefficients are worked out at: even steps over the longest of the waveforms.
fn moments(waveforms: &[&Waveform]) -> Vec<f64> {
    let first = waveforms.iter().map(|w| w.rows[0].0).fold(f64::INFINITY, f64::min);
    let last = waveforms
        .iter()
        .map(|w| w.rows[w.rows.len() - 1].0)
        .fold(f64::NEG_INFINITY, f64::max);
    let step = (last - first) / (MOMENTS - 1) as f64;
    (0..MOMENTS).map(|n| first + step * n as f64).collect()
}

/// What the pullup and the pulldown together must give at a moment for one waveform: the current into the die less
/// that of the clamps, and the pullup's and the pulldown's currents when fully on.
fn wanted(buffer: &Buffer, corner: Corner, waveform: &Waveform, current: &[f64], at: usize, seconds: f64) -> [f64; 3] {
    let (volts, slope) = volts_at(waveform, corner, seconds);
    let into_die = -(current[at] + buffer.c_comp * slope);
    let clamps = buffer.part(2, volts).0 + buffer.part(3, volts).0;
    [into_die - clamps, buffer.part(0, volts).0, buffer.part(1, volts).0]
}

fn two_waveforms(buffer: &Buffer, corner: Corner, waveforms: [&Waveform; 2], is_rising: bool) -> Switching {
    let times = moments(&waveforms);
    let currents = waveforms.map(|w| super::fixture::into_load(w, corner, &times));
    let mut out = Switching::default();
    let mut last = if is_rising { (0.0, 1.0) } else { (1.0, 0.0) };
    for (at, &seconds) in times.iter().enumerate() {
        let [[a, pu_a, pd_a], [b, pu_b, pd_b]] =
            [0, 1].map(|n| wanted(buffer, corner, waveforms[n], &currents[n], at, seconds));
        let determinant = pu_a * pd_b - pu_b * pd_a;
        let size = (pu_a * pd_b).abs() + (pu_b * pd_a).abs();
        // Where the two loads draw alike, they tell no more than one does, so the shares add up to one.
        let found = if determinant.abs() > ALIKE * size {
            Some(((a * pd_b - b * pd_a) / determinant, (pu_a * b - pu_b * a) / determinant))
        } else {
            alone(Kind::Output, a, pu_a, pd_a)
        };
        last = found.unwrap_or(last);
        out.times.push(seconds - times[0]);
        out.ku.push(last.0);
        out.kd.push(last.1);
    }
    out
}

fn one_waveform(kind: Kind, buffer: &Buffer, corner: Corner, waveform: &Waveform, is_rising: bool) -> Switching {
    let times = moments(&[waveform]);
    let current = super::fixture::into_load(waveform, corner, &times);
    let mut out = Switching::default();
    let mut last = if is_rising { (0.0, 1.0) } else { (1.0, 0.0) };
    for (at, &seconds) in times.iter().enumerate() {
        let [wanted, pu, pd] = wanted(buffer, corner, waveform, &current, at, seconds);
        last = alone(kind, wanted, pu, pd).unwrap_or(last);
        out.times.push(seconds - times[0]);
        out.ku.push(last.0);
        out.kd.push(last.1);
    }
    out
}

/// `ku` and `kd` from one waveform at one moment, where the pullup and pulldown fully on give `pu` and `pd`.
fn alone(kind: Kind, wanted: f64, pu: f64, pd: f64) -> Option<(f64, f64)> {
    match kind {
        Kind::OpenDrain | Kind::InputOutputOpenDrain => (pd != 0.0).then(|| (0.0, wanted / pd)),
        Kind::OpenSource | Kind::InputOutputOpenSource => (pu != 0.0).then(|| (wanted / pu, 0.0)),
        // ku·pu + (1 − ku)·pd = wanted
        _ => (pu != pd).then(|| ((wanted - pd) / (pu - pd), 1.0 - (wanted - pd) / (pu - pd))),
    }
}

fn ramp(model: &Model, corner: Corner, is_rising: bool) -> Option<Switching> {
    let ramp = model.ramp?;
    let (_, seconds) = if is_rising { ramp.rising } else { ramp.falling }[corner as usize];
    let seconds = if seconds.is_finite() {
        seconds
    } else {
        (if is_rising { ramp.rising } else { ramp.falling })[0].1
    };
    if seconds.is_nan() || seconds <= 0.0 {
        return None;
    }
    // The ramp is from 20 to 80 %, so the whole swing takes 1/0.6 of it.
    let whole = seconds / 0.6;
    let (on, off) = (vec![0.0, 1.0], vec![1.0, 0.0]);
    let (ku, kd) = match (model.kind, is_rising) {
        (Kind::OpenDrain | Kind::InputOutputOpenDrain, true) => (vec![0.0; 2], off),
        (Kind::OpenDrain | Kind::InputOutputOpenDrain, false) => (vec![0.0; 2], on),
        (Kind::OpenSource | Kind::InputOutputOpenSource, true) => (on, vec![0.0; 2]),
        (Kind::OpenSource | Kind::InputOutputOpenSource, false) => (off, vec![0.0; 2]),
        (_, true) => (on, off),
        (_, false) => (off, on),
    };
    Some(Switching {
        times: vec![0.0, whole],
        ku,
        kd,
    })
}
