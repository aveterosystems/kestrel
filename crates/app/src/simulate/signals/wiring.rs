//! What drives a line and what hangs on its pins: as the user says, as the schematic says, or as it is assumed.

use std::sync::Arc;

use ecad_model::Board;
use ecad_sim::{
    Drive,
    signals::{
        Edge,
        route::{Pin, Route, Wiring},
    },
};
use gpui::Context;

use crate::{
    simulate::{Figure, figures::figure},
    workspace::Workspace,
};

/// The resistance of a driver that nobody has said anything about.
pub(in crate::simulate) const USUAL_OHMS: f64 = 25.;

/// The one pin whose type in the schematic says that it drives. `None` if there is none, or more than one.
pub(super) fn only_output(board: &Board, pins: &[Pin]) -> Option<usize> {
    let of_type = |wanted: &str| -> Vec<usize> {
        let is_it = |pin: &Pin| {
            let written = &board.footprints[pin.part].pads[pin.pad].pin_type;
            // KiCad adds words such as "+no_connect" to it.
            written.split('+').next() == Some(wanted)
        };
        (0..pins.len()).filter(|&i| is_it(&pins[i])).collect()
    };
    match of_type("output")[..] {
        [one] => Some(one),
        [] => match of_type("tri_state")[..] {
            [one] => Some(one),
            _ => None,
        },
        _ => None,
    }
}

/// Ohms as people type them, such as 33, 4.7k or 50 Ω.
fn ohms(typed: &str) -> Option<f64> {
    let typed = typed.trim_end_matches(['Ω', 'R']).trim_end();
    match typed.strip_suffix(['k', 'K']) {
        Some(thousands) => figure(thousands).map(|v| v * 1e3),
        None => figure(typed),
    }
}

fn picofarads(typed: &str) -> Option<f64> {
    let typed = typed.trim_end_matches(['F', 'f']).trim_end_matches(['p', 'P']);
    figure(typed).map(|v| v * 1e-12)
}

impl Workspace {
    /// The way of an edge down the copper of the chosen line, once that is known.
    pub(in crate::simulate) fn route(&self) -> Option<&Arc<Route>> {
        let found = self.simulation.lines.found.as_ref()?;
        found.route.as_ref()?.as_ref().ok()
    }

    /// What the user said of the ends of the chosen line.
    pub(in crate::simulate) fn drive(&self) -> Option<Drive> {
        let signal = self.simulation.lines.chosen?;
        Some(self.simulation.setup.signals.drive(&self.full_net_name(signal.net)))
    }

    /// A pin as it is saved with the project.
    pub(super) fn saved_pin(&self, pin: &Pin) -> ecad_sim::Pin {
        ecad_sim::Pin {
            part: self.part_reference(pin.part),
            pad: self.design.board.footprints[pin.part].pads[pin.pad].number.to_string(),
        }
    }

    /// The pin of the route that drives, and whether only the schematic says so.
    pub(in crate::simulate) fn driver(&self) -> Option<(usize, bool)> {
        let (route, drive) = (self.route()?, self.drive()?);
        let said = |from: &ecad_sim::Pin| route.pins.iter().position(|pin| self.saved_pin(pin) == *from);
        if let Some(pin) = drive.from.as_ref().and_then(said) {
            return Some((pin, false));
        }
        only_output(&self.design.board, &route.pins).map(|pin| (pin, true))
    }

    /// All that an edge down the chosen line depends on, but for its copper. `None` until it is known what drives.
    pub(in crate::simulate) fn wiring(&self) -> Option<Wiring> {
        let (route, drive) = (self.route()?, self.drive()?);
        let (driver, _) = self.driver()?;
        let end = |(pin, at): (usize, &Pin)| {
            let end = drive.end(&self.saved_pin(at)).filter(|_| pin != driver)?;
            Some((pin, end.ohms, end.farads.unwrap_or(0.)))
        };
        Some(Wiring {
            driver,
            ohms: drive.ohms.unwrap_or(USUAL_OHMS) + drive.series.unwrap_or(0.),
            edge: Edge::from_10_to_90(self.rise_of(self.simulation.lines.chosen?)),
            loads: route.pins.iter().enumerate().filter_map(end).collect(),
            buffers: self.buffers(),
        })
    }

    /// What the user said hangs on a pin of the route: ohms, and farads.
    pub(in crate::simulate) fn end_of(&self, pin: usize) -> [Option<f64>; 2] {
        let end = || {
            let pin = self.saved_pin(self.route()?.pins.get(pin)?);
            Some(self.drive()?.end(&pin)?.clone())
        };
        end().map_or([None; 2], |end| [end.ohms, end.farads])
    }

    /// Chooses the pin that drives the line.
    pub(in crate::simulate) fn set_driver(&mut self, pin: usize, cx: &mut Context<Self>) {
        let Some(pin) = self
            .route()
            .and_then(|route| route.pins.get(pin))
            .map(|pin| self.saved_pin(pin))
        else {
            return;
        };
        self.change_drive(cx, |drive| drive.from = Some(pin));
    }

    pub(super) fn change_drive(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Drive)) {
        let Some(signal) = self.simulation.lines.chosen else {
            return;
        };
        let net = self.full_net_name(signal.net);
        self.change_signals(cx, |signals| signals.change_drive(&net, change));
        self.ask_for_edge(cx);
    }

    /// Takes in a figure typed for the ends of a line. False if it cannot be one.
    pub(in crate::simulate) fn wiring_figure_typed(
        &mut self,
        what: Figure,
        typed: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let (Figure::DriverOhms(net) | Figure::SeriesOhms(net) | Figure::EndOhms(net, ..) | Figure::EndFarads(net, ..)) =
            what
        else {
            return false;
        };
        let (value, range) = match what {
            Figure::EndOhms(..) => (ohms(typed), Drive::END_OHMS),
            Figure::EndFarads(..) => (picofarads(typed), Drive::END_FARADS),
            _ => (ohms(typed), Drive::OHMS),
        };
        // No resistor in series and no capacitance are figures too.
        let is_none =
            typed.is_empty() || value == Some(0.) && matches!(what, Figure::SeriesOhms(_) | Figure::EndFarads(..));
        let value = value.filter(|v| !is_none && range.contains(v));
        if value.is_none() && !is_none {
            return false;
        }
        let name = self.full_net_name(net);
        let pin = |part: usize, pad: usize| {
            let pads = &self.design.board.footprints.get(part)?.pads;
            Some(ecad_sim::Pin {
                part: self.part_reference(part),
                pad: pads.get(pad)?.number.to_string(),
            })
        };
        let end = match what {
            Figure::EndOhms(_, part, pad) | Figure::EndFarads(_, part, pad) => pin(part, pad),
            _ => None,
        };
        // A box is left by choosing another line, so it is its own line that changes.
        self.change_signals(cx, |signals| {
            signals.change_drive(&name, |drive| match (what, &end) {
                (Figure::DriverOhms(_), _) => drive.ohms = value,
                (Figure::SeriesOhms(_), _) => drive.series = value,
                (Figure::EndOhms(..), Some(pin)) => drive.change_end(pin, |end| end.ohms = value),
                (Figure::EndFarads(..), Some(pin)) => drive.change_end(pin, |end| end.farads = value),
                _ => {}
            });
        });
        if value.is_none() {
            // Made again with what it goes back to.
            self.simulation.fields.remove(&what);
        }
        self.ask_for_edge(cx);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn figures_are_read_as_people_type_them() {
        assert_eq!(ohms("33"), Some(33.));
        assert_eq!(ohms("4.7k"), Some(4700.));
        assert_eq!(ohms("50 Ω"), Some(50.));
        assert_eq!(ohms("fifty"), None);
        for typed in ["5", "5p", "5 pF"] {
            assert!((picofarads(typed).unwrap() - 5e-12).abs() < 1e-24, "{typed}");
        }
    }
}
