//! What the user types of the source on show, and of the cables. The assistant says the same through `spoken`.

use ecad_sim::{Switched, emissions::SLOWEST};
use gpui::Context;

use super::within;
use crate::{
    simulate::{Figure, fields::figure_of, figures::figure},
    workspace::Workspace,
};

/// One figure of a source's current, in the units it is typed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spoken {
    Megahertz,
    RiseNanoseconds,
    DutyPercent,
    Amps,
}

impl Spoken {
    /// Every figure, with the name the assistant gives it and the unit it may be typed with.
    pub(crate) const ALL: [(Spoken, &'static str, &'static str); 4] = [
        (Spoken::Megahertz, "mhz", "MHz"),
        (Spoken::RiseNanoseconds, "rise_ns", "ns"),
        (Spoken::DutyPercent, "duty_percent", "%"),
        (Spoken::Amps, "amps", "A"),
    ];
}

/// Sets one figure of a source, or the guess where it is `None`. False if it is out of what a board could have. The
/// rise against the pulse is checked once the whole current is known.
pub(crate) fn spoken(said: &mut Switched, what: Spoken, value: Option<f64>) -> bool {
    let (range, scale, slot) = match what {
        Spoken::Megahertz => (SLOWEST * 1e-6..=1000., 1e6, &mut said.hertz),
        Spoken::RiseNanoseconds => (0.001..=1000., 1e-9, &mut said.rise),
        Spoken::DutyPercent => (0.1..=99.9, 1e-2, &mut said.duty),
        Spoken::Amps => (1e-6..=1000., 1., &mut said.amps),
    };
    match value {
        None => *slot = None,
        Some(v) if range.contains(&v) => *slot = Some(v * scale),
        Some(_) => return false,
    }
    true
}

impl Workspace {
    /// Takes in a figure typed for emissions. False if it can't be one.
    pub(in crate::simulate) fn emission_figure_typed(
        &mut self,
        what: Figure,
        typed: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        if what == Figure::FieldHeight {
            let range = self.simulation.emitters.chosen().and_then(|e| e.heights());
            let height = figure(typed.trim_end_matches("mm").trim_end()).map(|mm| mm * 1e-3);
            return match height.zip(range) {
                // The ends of the range are shown rounded.
                Some((height, range)) if (within(&range, height) - height).abs() < 5e-5 => {
                    self.change_air(cx, |air| air.height = within(&range, height));
                    true
                }
                _ => false,
            };
        }
        if what == Figure::CableLength {
            return match figure(typed.trim_end_matches('m').trim_end()) {
                Some(metres) if (0.01..=100.).contains(&metres) => {
                    self.change_setup(cx, |s| s.setup.emissions.cable = metres);
                    true
                }
                _ => false,
            };
        }
        let which = match what {
            Figure::EmitHertz => Spoken::Megahertz,
            Figure::EmitRise => Spoken::RiseNanoseconds,
            Figure::EmitDuty => Spoken::DutyPercent,
            Figure::EmitAmps => Spoken::Amps,
            _ => return false,
        };
        let unit = Spoken::ALL
            .iter()
            .find(|(w, ..)| *w == which)
            .map_or("", |(.., unit)| *unit);
        let bare = typed.trim_end_matches(unit).trim_end();
        let value = match bare.is_empty() {
            true => None,
            false => match figure(bare) {
                Some(v) => Some(v),
                None => return false,
            },
        };
        let Some(emitter) = self.simulation.emitters.chosen() else {
            return false;
        };
        let mut said = self.simulation.setup.emissions.said(&emitter.of);
        if !spoken(&mut said, which, value) || said.over(&emitter.guess).problem().is_some() {
            return false;
        }
        self.change_setup(cx, |s| s.setup.emissions.say(said));
        self.emissions_follow_figures();
        self.paint_results(cx);
        true
    }

    /// The guess a box of the source on show stands for while it is empty, in the unit it is typed in.
    pub(in crate::simulate) fn emission_guess(&self, what: Figure) -> Option<String> {
        let guess = &self.simulation.emitters.chosen()?.guess;
        let value = match what {
            Figure::EmitHertz => guess.hertz * 1e-6,
            Figure::EmitRise => guess.rise * 1e9,
            Figure::EmitDuty => guess.duty * 100.,
            Figure::EmitAmps => guess.amps,
            _ => return None,
        };
        Some(figure_of(value))
    }

    /// The boxes of a source's figures are made again for another source, so that they show its guesses.
    pub(super) fn emitter_fields_are_old(&mut self) {
        for what in [
            Figure::EmitHertz,
            Figure::EmitRise,
            Figure::EmitDuty,
            Figure::EmitAmps,
            Figure::FieldHeight,
        ] {
            self.simulation.fields.remove(&what);
        }
    }
}
