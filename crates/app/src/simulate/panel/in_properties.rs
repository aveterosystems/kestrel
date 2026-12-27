//! What the signal of a net is, in the properties of the net: the protocol it carries and the impedance asked of it. In
//! Simulate the Simulation panel has both, with the results.

use ecad_model::NetId;
use ecad_nets::is_ground;
use ecad_sim::{Carrier, signals::Signal};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::{
    simulate::{Figure, panel::signals::plain, signals::signal_name},
    widgets::rows::{pairs, text},
    workspace::{View, Workspace},
};

impl Workspace {
    /// Nothing for supplies and ground, which carry no signal.
    pub(crate) fn net_signal_section(
        &mut self,
        net: NetId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let board = &self.design.board;
        let name = &board.nets.get(net.0 as usize).filter(|_| net != NetId::NONE)?.name;
        let is_supply = is_ground(name) || self.simulation.rails.iter().any(|rail| rail.net == net);
        if is_supply || !self.design.has_board || self.view == View::Simulate {
            return None;
        }
        let signal = Signal::of(board, net);
        self.know_speed_of(signal);
        let speed = self.speed_of(signal)?.clone();
        let on = Carrier::Net(self.full_net_name(signal.net));
        let protocol = self.protocol_chooser(on, self.kind_and_guess(&speed), cx);
        let target = move |this: &Self| this.target_of(signal).map_or(String::new(), |t| plain(t.ohms));
        let asked = target(self);
        let label = format!("Impedance of {} in ohms", signal_name(&self.design, signal));
        let ohms = self.figure_field(Figure::Target(signal.net), label, target, window, cx);
        let pair = signal
            .partner
            .map(|_| div().text_color(self.theme.ink3).child("Differential"));
        let ohms = div()
            .flex()
            .items_center()
            .gap(px(7.))
            .child(ohms.w(px(76.)))
            .children(pair);
        let rows = vec![
            ("Protocol".into(), protocol),
            ("Set by".into(), text(self.told_by(signal, &speed))),
            ("Impedance, Ω".into(), ohms.into_any_element()),
        ];
        let set = (!speed.is_guess()).then(|| self.kind_and_guess(&speed));
        let asked = (!asked.is_empty()).then(|| format!("{asked} Ω"));
        let note: Vec<String> = set.into_iter().chain(asked).collect();
        let body = vec![pairs(&self.theme, rows)];
        Some(self.section("Signal", note.join(", "), body, window, cx))
    }
}
