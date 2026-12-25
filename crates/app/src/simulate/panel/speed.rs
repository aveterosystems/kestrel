//! How fast a signal is: the protocol it carries, what says so, and the box for the figure of its own part.

use ecad_sim::{
    Carrier,
    signals::{Kind, Speed},
};
use gpui::{AnyElement, Context, IntoElement, Styled, Window, px};

use crate::{
    simulate::{
        Figure,
        panel::{protocols::in_picoseconds, remark},
        signals::{Signal, signal_name},
    },
    widgets::rows::pairs,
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
            ("Edge, ps".into(), edge.w(px(76.)).into_any_element()),
        ];
        rows.extend(self.own_changes(signal).map(|words| ("Layer changes".into(), words)));
        let body = vec![
            pairs(&self.theme, rows),
            remark(self.about_speed(signal, &speed), &self.theme),
        ];
        Some(self.section("Speed", "", body, window, cx))
    }

    fn about_speed(&self, signal: Signal, speed: &Speed) -> String {
        if speed.typed.is_some() {
            return "The edge is as you typed it, from 10 to 90 %. Clear the box to go by the protocol.".into();
        }
        let told = self.told_by(signal, speed);
        let choose = if speed.is_guess() {
            " Choose the right protocol, here or for its whole net class under Whole board."
        } else {
            ""
        };
        let edge = match speed.kind {
            Kind::Link(link) => format!(
                "The edge goes from 10 to 90 %, and is as quick as it may be: {}. Source: {}. Type the figure of your own \
                 part if you know it.",
                link.quickest(),
                link.source
            ),
            Kind::Own(..) => "The edge goes from 10 to 90 %, as your own protocol says.".into(),
            Kind::Slow => {
                "Slow signals, and those that seldom switch, do no harm with their edges, so it is not reviewed.".into()
            }
        };
        format!("{told}{choose} {edge}")
    }
}
