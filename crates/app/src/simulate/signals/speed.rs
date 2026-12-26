//! How fast each signal on the board is, as the user says or, without that, as its names do.

use ecad_model::NetId;
use ecad_sim::{
    Rise,
    signals::{Edge, Signal, Speed, Speeds, Told},
};
use gpui::Context;

use crate::{
    design::names::net_short,
    simulate::Figure,
    workspace::{View, Workspace},
};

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
    pub(in crate::simulate) fn rise_of(&self, signal: Signal) -> f64 {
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
        if seconds.is_none() {
            // Made again with what it goes back to.
            self.simulation.fields.remove(&Figure::Edge(signal.net));
        }
        self.speeds_changed(cx);
    }

    /// Takes in what the user said of any speed: one that was set on a class, or behind a part, counts for others too.
    pub(super) fn speeds_changed(&mut self, cx: &mut Context<Self>) {
        self.simulation.lines.all = None;
        self.all_signals();
        self.know_speed_of_chosen();
        self.judge_signal();
        // Elsewhere nobody sees the review, and Simulate asks for it when it is opened.
        if self.view == View::Simulate {
            self.ask_for_review(cx);
        }
        self.ask_for_edge(cx);
        self.paint_results(cx);
    }

    /// One that was clicked on the board may not be in the list of signals.
    pub(super) fn know_speed_of_chosen(&mut self) {
        if let Some(signal) = self.simulation.lines.chosen {
            self.know_speed_of(signal);
        }
    }

    /// Works out how fast one signal is, unless that is known.
    pub(in crate::simulate) fn know_speed_of(&mut self, signal: Signal) {
        if self.speed_of(signal).is_none() {
            let speed = self.speeds_of(&[signal]).pop();
            self.simulation.lines.speeds.extend(speed.map(|speed| (signal, speed)));
        }
    }

    /// What a signal is taken for, such as "USB 3".
    pub(in crate::simulate) fn kind_name(&self, speed: &Speed) -> &str {
        speed.kind.name(&self.simulation.setup.signals)
    }

    /// What says so, such as "Net class PCIe"
    pub(in crate::simulate) fn told_by(&self, signal: Signal, speed: &Speed) -> String {
        let board = &self.design.board;
        let net = |net: &NetId| net_short(&self.full_net_name(*net));
        let class = |class: &u32| board.classes.get(*class as usize).map_or("", |c| &c.name).to_owned();
        match &speed.told {
            Some(Told::Set(on)) if *on == signal.net => "This net".into(),
            Some(Told::Set(on)) => format!("{}, through a series part", net(on)),
            Some(Told::SetOnClass(on)) => format!("Net class {}", class(on)),
            None => "Guess, default".into(),
            Some(Told::Name) => "Guess from net name".into(),
            Some(Told::Joined(by)) => format!("Guess from {}, through a series part", net(by)),
            Some(Told::Class(by)) => format!("Guess from net class {}", class(by)),
            Some(Told::Pin(part, pad)) => {
                let part = &board.footprints[*part];
                let function = part.pads[*pad].function.as_deref().unwrap_or("");
                format!("Guess from pin {} of {}", net_short(function), part.reference())
            }
        }
    }
}
