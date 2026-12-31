//! How fast a signal is: the protocol it carries, what says so, and the box for the figure of its own part.

use ecad_sim::{
    Carrier,
    signals::{Kind, Speed},
};
use gpui::{AnyElement, Context, IntoElement, Styled, Window, px};

use crate::{
    simulate::{
        Figure,
        panel::protocols::in_picoseconds,
        signals::{Signal, signal_name},
    },
    widgets::rows::{pairs, text},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn speed_section(
        &mut self,
        signal: Signal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let speed = self.speed_of(signal)?.clone();
        let value = move |this: &Self| {
            let edge = this.speed_of(signal).and_then(|s| s.edge());
            edge.map_or(String::new(), |e| in_picoseconds(e.long_rise()))
        };
        let label = format!("Rise time of {} in picoseconds", signal_name(&self.design, signal));
        let edge = self.figure_field(Figure::Edge(signal.net), label, value, window, cx);
        let on = Carrier::Net(self.full_net_name(signal.net));
        let protocol = self.protocol_chooser(on, self.kind_and_guess(&speed), cx);
        let mut rows = vec![
            ("Protocol".into(), protocol),
            ("Set by".into(), text(self.told_by(signal, &speed))),
            ("Rise time, ps".into(), edge.w(px(76.)).into_any_element()),
            ("Source".into(), text(rise_source(&speed))),
        ];
        if self.driver_has_model() {
            let course = self.simulation.lines.running.shown();
            let rise = course.map_or("–".into(), |c| in_picoseconds(c.edge.long_rise()));
            rows.push((
                "IBIS driver, ps".into(),
                text(format!("{rise}, used by the edge along the track")),
            ));
        }
        rows.extend(self.own_changes(signal).map(|words| ("Vias".into(), words)));
        let body = vec![pairs(&self.theme, rows)];
        Some(self.section("Speed", "", body, window, cx))
    }
}

/// Where the rise time in the box comes from.
fn rise_source(speed: &Speed) -> String {
    match speed.kind {
        _ if speed.typed.is_some() => "Custom, 10–90 %".into(),
        Kind::Link(link) => format!("{}, {}", link.quickest(), link.source),
        Kind::Own(..) => "Custom protocol, 10–90 %".into(),
        Kind::Slow => "Slow signal, not reviewed".into(),
    }
}
