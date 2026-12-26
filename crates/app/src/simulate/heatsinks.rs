//! The heatsinks on parts: which parts can have one, and what the user says about them.

use ecad_sim::{Heatsink, PlateFins, RatedSink, SinkKind};
use gpui::Context;

use crate::{
    simulate::{Figure, SinkFigure, figures::figure},
    workspace::Workspace,
};

impl SinkFigure {
    /// The figure a heatsink has for this, or nothing while it is not given.
    fn of(self, sink: &Heatsink) -> Option<f64> {
        let given = match (self, &sink.kind) {
            (Self::Pad, _) => return sink.pad,
            (Self::ToAir, SinkKind::Rated(r)) => r.to_air,
            (Self::AtRise, SinkKind::Rated(r)) => return r.at_rise,
            (Self::Length, SinkKind::Plates(p)) => p.length,
            (Self::Width, SinkKind::Plates(p)) => p.width,
            (Self::Height, SinkKind::Plates(p)) => p.height,
            (Self::Base, SinkKind::Plates(p)) => p.base,
            (Self::Fins, SinkKind::Plates(p)) => p.fins.into(),
            (Self::FinWidth, SinkKind::Plates(p)) => p.fin_thickness,
            _ => return None,
        };
        (given > 0.).then_some(given)
    }

    fn set(self, sink: &mut Heatsink, value: Option<f64>) {
        let given = value.unwrap_or_default();
        match (self, &mut sink.kind) {
            (Self::Pad, _) => sink.pad = value,
            (Self::ToAir, SinkKind::Rated(r)) => r.to_air = given,
            (Self::AtRise, SinkKind::Rated(r)) => r.at_rise = value,
            (Self::Length, SinkKind::Plates(p)) => p.length = given,
            (Self::Width, SinkKind::Plates(p)) => p.width = given,
            (Self::Height, SinkKind::Plates(p)) => p.height = given,
            (Self::Base, SinkKind::Plates(p)) => p.base = given,
            (Self::Fins, SinkKind::Plates(p)) => p.fins = given as u32,
            (Self::FinWidth, SinkKind::Plates(p)) => p.fin_thickness = given,
            _ => {}
        }
    }

    /// Reads what was typed, if it can be used.
    fn read(self, typed: &str) -> Option<f64> {
        figure(typed).filter(|v| match self {
            Self::Pad => (0. ..=1000.).contains(v),
            Self::Fins => (2. ..=1000.).contains(v) && v.fract() == 0.,
            _ => (0.001..=1000.).contains(v),
        })
    }
}

impl Workspace {
    pub(super) fn sink_on(&self, part: usize) -> Option<&Heatsink> {
        let name = self.part_reference(part);
        self.simulation.setup.heatsinks.iter().find(|s| s.part == name)
    }

    pub(super) fn sink_figure(&self, part: usize, which: SinkFigure) -> Option<f64> {
        which.of(self.sink_on(part)?)
    }

    pub(super) fn parts_with_sink(&self) -> Vec<usize> {
        let sinks = self.simulation.setup.heatsinks.iter();
        sinks
            .filter_map(|s| self.design.facts.part_of.get(&*s.part).copied())
            .collect()
    }

    /// Parts with a power that have no heatsink yet.
    pub(super) fn can_have_sink(&self) -> Vec<usize> {
        let warm = self.simulation.setup.parts.iter().filter(|p| p.watts > 0.);
        let parts = warm.filter_map(|p| self.design.facts.part_of.get(&*p.part).copied());
        parts.filter(|p| self.sink_on(*p).is_none()).collect()
    }

    pub(super) fn add_sink(&mut self, part: usize, cx: &mut Context<Self>) {
        let part = self.part_reference(part);
        self.change_setup(cx, |s| {
            s.setup.heatsinks.push(Heatsink {
                part,
                pad: None,
                kind: SinkKind::Plates(PlateFins::default()),
            });
        });
    }

    pub(super) fn remove_sink(&mut self, part: usize, cx: &mut Context<Self>) {
        let name = self.part_reference(part);
        self.simulation
            .fields
            .retain(|f, _| !matches!(f, Figure::Sink(p, _) if *p == part));
        self.change_setup(cx, |s| s.setup.heatsinks.retain(|h| h.part != name));
    }

    pub(super) fn change_sink(&mut self, part: usize, cx: &mut Context<Self>, change: impl FnOnce(&mut Heatsink)) {
        let name = self.part_reference(part);
        self.change_setup(cx, |s| {
            if let Some(sink) = s.setup.heatsinks.iter_mut().find(|h| h.part == name) {
                change(sink);
            }
        });
    }

    /// Describes a heatsink by its fins or by its maker's figure. The pad stays.
    pub(super) fn describe_sink(&mut self, part: usize, by_rating: bool, cx: &mut Context<Self>) {
        self.change_sink(part, cx, |sink| match (&sink.kind, by_rating) {
            (SinkKind::Plates(_), true) => sink.kind = SinkKind::Rated(RatedSink::default()),
            (SinkKind::Rated(_), false) => sink.kind = SinkKind::Plates(PlateFins::default()),
            _ => {}
        });
    }

    /// Takes in a figure of a heatsink, or takes it out. False when it cannot be used.
    pub(super) fn sink_figure_typed(
        &mut self,
        part: usize,
        which: SinkFigure,
        typed: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let value = which.read(typed);
        let good = value.is_some() || typed.is_empty();
        if good {
            self.change_sink(part, cx, |sink| which.set(sink, value));
        }
        good
    }
}
