//! How fast a signal is, what says so, and the box to correct it in.

use ecad_sim::signals::Kind;
use gpui::{AnyElement, Context, IntoElement, Styled, Window, px};

use crate::{
    simulate::{
        Figure,
        panel::{remark, signals::plain},
        signals::{Signal, signal_name},
    },
    widgets::rows::{pairs, row},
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
            edge.map_or(String::new(), |e| plain((e.long_rise() * 1e13).round() / 10.))
        };
        let label = format!("Rise time of {} in picoseconds", signal_name(&self.design, signal));
        let edge = self.figure_field(Figure::Edge(signal.net), label, value, window, cx);
        let (kind, told) = (self.kind_name(&speed), self.told_by(&speed));
        let taken = if speed.typed.is_some() {
            "Else taken as"
        } else {
            "Taken as"
        };
        let mut rows = vec![
            ("Edge, ps".into(), edge.w(px(76.)).into_any_element()),
            row(taken, format!("{}, {told}", capital(kind))),
        ];
        rows.extend(self.own_changes(signal).map(|words| ("Layer changes".into(), words)));
        let about = match speed.kind {
            _ if speed.typed.is_some() => {
                "From 10 to 90 %, as you typed it. Clear the box to go by what the board says.".to_owned()
            }
            Kind::Link(link) => format!(
                "From 10 to 90 %, and as quick as it may be: {}. Source: {}. Type the figure of your own part if you know it.",
                link.quickest(),
                link.source
            ),
            Kind::Slow => {
                "It is slow, or switches so seldom that its edges do no harm, so it is not reviewed. Type how \
                           fast it rises from 10 to 90 % if that is wrong."
                    .to_owned()
            }
        };
        let body = vec![pairs(&self.theme, rows), remark(about, &self.theme)];
        Some(self.section("Speed", "", body, window, cx))
    }
}

/// As it stands at the start of a line.
pub(super) fn capital(words: &str) -> String {
    let mut letters = words.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}
