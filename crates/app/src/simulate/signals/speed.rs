//! How fast each signal on the board is, as its names say or as the user does.

use ecad_sim::{
    Rise,
    signals::{Edge, Kind, Signal, Speed, Speeds, Told},
};
use gpui::Context;

use crate::{design::names::net_short, simulate::Figure, workspace::Workspace};

impl Workspace {
    /// Works out how fast these signals are.
    pub(super) fn speeds_of(&self, signals: &[Signal]) -> Vec<Speed> {
        let joined: Vec<_> = self.find_signals().into_iter().map(|s| s.nets).collect();
        let speeds = Speeds::new(&self.design.board, &joined);
        let said = &self.simulation.setup.signals;
        signals.iter().map(|s| speeds.of(*s, said)).collect()
    }

    /// How fast a signal is. `None` before the signals were listed.
    pub(in crate::simulate) fn speed_of(&self, signal: Signal) -> Option<&Speed> {
        self.simulation.lines.speeds.get(&signal)
    }

    /// The seconds its signal takes from 10 to 90 %. A slow one is taken for ordinary logic where some edge is needed.
    pub(in crate::simulate) fn edge_of(&self, signal: Signal) -> f64 {
        let edge = self.speed_of(signal).and_then(Speed::edge);
        edge.unwrap_or(Edge::of_ordinary_logic()).long_rise()
    }

    /// Takes in how fast the user says a signal is, or goes back to what its names say.
    pub(super) fn set_edge(&mut self, signal: Signal, seconds: Option<f64>, cx: &mut Context<Self>) {
        let net = self.full_net_name(signal.net);
        self.change_signals(cx, |s| {
            s.edges.retain(|e| e.net != net);
            s.edges.extend(seconds.map(|seconds| Rise { net, seconds }));
        });
        let speed = self.speeds_of(&[signal]).pop();
        self.simulation.lines.speeds.extend(speed.map(|speed| (signal, speed)));
        if seconds.is_none() {
            // Made again with what the names say.
            self.simulation.fields.remove(&Figure::Edge(signal.net));
        }
        self.judge_signal();
        self.ask_for_review(cx);
        self.paint_results(cx);
    }

    /// What a signal is taken for, such as "USB 3".
    pub(in crate::simulate) fn kind_name(&self, speed: &Speed) -> &'static str {
        match speed.kind {
            Kind::Link(link) => link.name,
            Kind::Slow => "Slow",
        }
    }

    /// What says so, such as "by its net class PCIe".
    pub(in crate::simulate) fn told_by(&self, speed: &Speed) -> String {
        let board = &self.design.board;
        match &speed.told {
            None => "nothing says what it is".into(),
            Some(Told::Name) => "by its name".into(),
            Some(Told::Joined(net)) => format!("by {}, behind a part in series", net_short(&self.full_net_name(*net))),
            Some(Told::Class(class)) => {
                let class = board.classes.get(*class as usize);
                format!("by its net class {}", class.map_or("", |c| &c.name))
            }
            Some(Told::Pin(part, pad)) => {
                let part = &board.footprints[*part];
                let function = part.pads[*pad].function.as_deref().unwrap_or("");
                format!("by pin {} of {}", net_short(function), part.reference())
            }
        }
    }
}
