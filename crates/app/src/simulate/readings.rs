//! Temperatures measured on the real board: where, how warm, and what they are held against.

use ecad_sim::{Measured, Reading, ReadingResult};
use gpui::Context;

use crate::{
    drawings::DrawingId,
    simulate::{Answer, Figure, figures::figure},
    workspace::Workspace,
};

impl Workspace {
    /// The place in a row of the list, with what was measured there.
    fn reading(&self, row: usize) -> Option<&Reading> {
        let of = self.simulation.measured.get(row)?;
        self.simulation.setup.readings.iter().find(|r| r.of == *of)
    }

    pub(super) fn reading_text(&self, row: usize) -> String {
        self.reading(row).map_or(String::new(), |r| r.celsius.to_string())
    }

    /// Whether the readings are of the board with the settings as they are now.
    pub(super) fn measured_as_set(&self) -> bool {
        self.simulation.setup.readings.iter().all(|r| r.against.is_none())
    }

    /// Places that can be measured and have no row yet, for the parts with a power.
    pub(super) fn can_be_measured(&self) -> Vec<Measured> {
        let simulation = &self.simulation;
        let heat = simulation.heat.as_ref().and_then(|a| a.results.heat.as_ref());
        let mut out = Vec::new();
        for part in simulation.setup.parts.iter().filter(|p| p.watts > 0.) {
            let name = &part.part;
            let found = heat.and_then(|h| h.parts.iter().find(|r| r.part == *name));
            if found.is_some_and(|r| r.top.is_some()) {
                out.push(Measured::Top(name.clone()));
            }
            if found.is_some_and(|r| r.junction.is_some()) {
                out.push(Measured::Chip(name.clone()));
            }
            out.push(Measured::Board(name.clone()));
        }
        out.retain(|of| !simulation.measured.contains(of));
        out
    }

    /// What became of a reading in an answer.
    pub(super) fn reading_result<'a>(&self, answer: &'a Answer, of: &Measured) -> Option<&'a ReadingResult> {
        let at = answer.setup.readings.iter().position(|r| r.of == *of)?;
        answer.results.heat.as_ref()?.readings.get(at)
    }

    /// Puts a place in the list. It counts once it has a temperature.
    pub(super) fn add_measured(&mut self, of: Measured, cx: &mut Context<Self>) {
        self.simulation.picking = false;
        if !self.simulation.measured.contains(&of) {
            self.simulation.measured.push(of);
        }
        cx.notify();
    }

    /// Takes the place under the pointer, if one is being chosen. False when the click was for something else.
    pub(super) fn picks_measured(&mut self, cx: &mut Context<Self>) -> bool {
        let spot = self.pointer.spot.filter(|p| p.0 != DrawingId::Sheet);
        let layer = self.design.facts.copper.get(self.board_shows.layer).copied();
        let (true, Some((_, at)), Some(layer)) = (self.simulation.picking, spot, layer) else {
            return false;
        };
        let layer = self.design.layer_name(layer).to_owned();
        self.add_measured(Measured::Spot { layer, at }, cx);
        true
    }

    pub(super) fn remove_measured(&mut self, row: usize, cx: &mut Context<Self>) {
        if row >= self.simulation.measured.len() {
            return;
        }
        let of = self.simulation.measured.remove(row);
        // The rows below move up, and their boxes are made anew.
        self.simulation.fields.retain(|f, _| !matches!(f, Figure::Reading(_)));
        self.change_setup(cx, |s| s.setup.readings.retain(|r| r.of != of));
    }

    /// Takes in a measured temperature. False when it cannot be used.
    pub(super) fn reading_typed(&mut self, row: usize, typed: &str, cx: &mut Context<Self>) -> bool {
        let typed = typed.trim_end_matches(['C', 'c']).trim_end().trim_end_matches('°');
        let celsius = figure(typed).filter(|v| (-60. ..=500.).contains(v));
        let Some(of) = self.simulation.measured.get(row).cloned() else {
            return false;
        };
        if celsius.is_none() && !typed.is_empty() {
            return false;
        }
        self.change_setup(cx, |s| {
            let readings = &mut s.setup.readings;
            match (celsius, readings.iter_mut().find(|r| r.of == of)) {
                (Some(v), Some(r)) => r.celsius = v,
                (Some(celsius), None) => readings.push(Reading {
                    of,
                    celsius,
                    against: None,
                }),
                (None, _) => readings.retain(|r| r.of != of),
            }
        });
        true
    }

    /// Holds the readings against the board with the settings as they are, or against what is worked out for it now, so
    /// that the settings can change.
    pub(super) fn set_measured_as_set(&mut self, on: bool, cx: &mut Context<Self>) {
        if on {
            return self.change_setup(cx, |s| s.setup.readings.iter_mut().for_each(|r| r.against = None));
        }
        let answer = self.simulation.heat.as_ref();
        let Some(answer) = answer.filter(|a| !self.simulation.is_old(a, &self.design)) else {
            return self.flash("Wait for the result first.", cx);
        };
        let readings = &self.simulation.setup.readings;
        let found = readings
            .iter()
            .map(|r| self.reading_result(answer, &r.of)?.expected.clone());
        let found: Vec<_> = found.collect();
        self.change_setup(cx, |s| {
            for (r, expected) in s.setup.readings.iter_mut().zip(found) {
                r.against = expected;
            }
        });
    }
}
