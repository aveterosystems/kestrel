//! Emissions: what the loops of current on the board radiate, against the limits a product is tested to.
//!
//! - `sources`: what can radiate: the loops of converters, the fastest signals and the cables at connectors
//! - `guesses`: the current in each source, from what the design says or else guessed
//! - `asking`: finding the sources and the area each radiates with, away from the interface thread, and choosing one
//! - `air`: the field over the board and the way a source radiates, worked out and shown
//! - `air_picture`: the pictures of both, flat and in 3D
//! - `marks`: the sources ringed on the board by their margin, and what is written over the board
//! - `typing`: what the user types of a source and of the cables
//!
//! Its sections in the panel are in `simulate::panel::emissions`. What it works out is in `ecad_sim::emissions`.

mod air;
mod air_picture;
mod asking;
mod guesses;
mod marks;
mod sources;
mod typing;

use air::{Air, NearField};
pub(crate) use air::{air_words, near_text};
pub(in crate::simulate) use air::{axis_text, within, without_floor};
pub(crate) use guesses::guess;
pub(crate) use sources::{fast_nets, size_of, sources};
pub(crate) use typing::{Spoken, spoken};

use std::sync::Arc;

use ecad_model::{NetId, Schematic};
use ecad_sim::{
    Copper, Problem,
    emissions::{Spectrum, Waveform, loop_spectrum},
    loops::{Loop, LoopResult},
};

use crate::{simulate::signals::Work, workspace::Workspace};

/// The state of emissions in the Simulate view.
#[derive(Default)]
pub(crate) struct Emitters {
    /// `None` until they were looked for.
    pub(super) found: Option<Vec<Emitter>>,
    pub(super) chosen: usize,
    /// Where the cursor is on the chart, from 0 at the left to 1.
    pub(super) cursor: Option<f64>,
    pub(super) step: Option<&'static str>,
    pub(super) air: Air,
    /// The field over the board that is on show, and the one on its way.
    pub(super) field: Option<NearField>,
    making: Option<air::Making>,
    of: Option<Of>,
    /// Goes on until this is let go.
    _work: Option<Work>,
}

/// What radiates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// The loop a converter switches its current in.
    Converter,
    /// A fast signal and its return.
    Signal(NetId),
    /// A cable at a connector, whose common-mode current isn't known.
    Cable,
}

/// One source.
pub(super) struct Emitter {
    /// As the user sees it, such as "U1 loop" or "CLK".
    pub name: String,
    /// What the setup keeps its figures under.
    pub of: String,
    pub kind: Kind,
    pub asked: Option<Loop>,
    /// The parts it goes through, the first the one it is ringed at.
    pub parts: Vec<usize>,
    /// Metres across.
    pub size: f64,
    /// Its current where the user says nothing, and where each figure of that is from.
    pub guess: Waveform,
    pub from: [String; 4],
    /// `None` until it is worked out.
    pub answer: Option<Result<Answer, Vec<Problem>>>,
    pub spectrum: Option<Spectrum>,
}

pub(super) struct Answer {
    pub result: Arc<LoopResult>,
    pub seconds: f64,
}

/// What the sources were found for.
struct Of {
    revision: u64,
    schematic: Arc<Schematic>,
    copper: Copper,
}

impl Emitters {
    /// Drops everything that was worked out, as the board was edited.
    pub(super) fn are_old(&mut self) {
        *self = Self {
            chosen: self.chosen,
            cursor: self.cursor,
            air: self.air,
            ..Self::default()
        };
    }

    pub(super) fn chosen(&self) -> Option<&Emitter> {
        self.found.as_ref()?.get(self.chosen)
    }

    /// What is in the way of the source on show.
    pub(super) fn problems(&self) -> &[Problem] {
        match self.chosen().and_then(|found| found.answer.as_ref()) {
            Some(Err(problems)) => problems,
            _ => &[],
        }
    }

    /// The sources from the worst margin to the best, then those not worked out, then the cables.
    pub(super) fn ranked(&self) -> Vec<usize> {
        let all = self.found.as_deref().unwrap_or_default();
        let mut order: Vec<usize> = (0..all.len()).collect();
        let key = |i: &usize| {
            let margin = all[*i].worst().map(|w| w.margin);
            (all[*i].kind == Kind::Cable, margin.is_none(), margin.unwrap_or(0.))
        };
        order.sort_by(|a, b| key(a).partial_cmp(&key(b)).unwrap_or(std::cmp::Ordering::Equal));
        order
    }
}

impl Emitter {
    pub(super) fn result(&self) -> Option<&Arc<LoopResult>> {
        Some(&self.answer.as_ref()?.as_ref().ok()?.result)
    }

    pub(super) fn worst(&self) -> Option<ecad_sim::emissions::Worst> {
        self.spectrum.as_ref()?.worst
    }
}

impl Workspace {
    /// The current in a source: what the user said, and the guess for the rest.
    pub(super) fn waveform_of(&self, emitter: &Emitter) -> Waveform {
        let said = self.simulation.setup.emissions.said(&emitter.of);
        said.over(&emitter.guess)
    }

    /// Works out every spectrum again, for the figures and the limit as they are now.
    pub(super) fn emissions_follow_figures(&mut self) {
        let limit = self.simulation.setup.emissions.limit();
        let waves: Vec<Waveform> = self
            .simulation
            .emitters
            .found
            .iter()
            .flatten()
            .map(|e| self.waveform_of(e))
            .collect();
        for (emitter, wave) in self.simulation.emitters.found.iter_mut().flatten().zip(waves) {
            let area = emitter.result().map(|r| r.area);
            emitter.spectrum = area
                .filter(|_| wave.problem().is_none())
                .map(|area| loop_spectrum(area, emitter.size, &wave, &limit));
        }
    }
}

/// Such as "−4.2 dB" or "+12 dB": above 0 is under the limit.
pub(crate) fn margin_text(margin: f64) -> String {
    let rounded = if margin.abs() < 10. {
        format!("{:.1}", margin.abs())
    } else {
        format!("{:.0}", margin.abs())
    };
    let sign = if margin < 0. { "\u{2212}" } else { "+" };
    format!("{sign}{rounded}\u{a0}dB")
}

/// A field, such as "−22.7 dBµV/m".
pub(crate) fn field_text(field: f64) -> String {
    format!("{field:.1} dBµV/m").replace('-', "\u{2212}")
}

#[cfg(test)]
mod tests;
