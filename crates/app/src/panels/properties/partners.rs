//! The nets that go with one: the other half of its pair, and those that parts in series join to it.

use ecad_model::NetId;
use gpui::{AnyElement, Context, IntoElement, Window, prelude::*};

use crate::{
    widgets::{
        link,
        rows::{pairs, row},
    },
    workspace::{Selection, Workspace},
};

impl Workspace {
    /// All that is said of a net, with the nets that go with it below what can be chosen.
    pub(super) fn net_with_partners(
        &mut self,
        net: NetId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut out = vec![self.net_heading(net, cx)];
        out.extend(self.net_choices(&[net], window, cx));
        out.extend(self.other_half(net, window, cx));
        out.extend(self.in_series(net, window, cx));
        out.extend(self.net_facts(net, window, cx));
        out
    }

    fn other_half(&mut self, net: NetId, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let other = self.browser.pairs.get(net.0 as usize)?.as_ref()?.other;
        let long = |half| self.length_to_match(half, &[net, other]);
        let apart = long(net).zip(long(other));
        let mut rows = vec![("Other half".into(), self.partner_link("half", other, cx))];
        rows.extend(apart.map(|(a, b)| row("Length difference", self.unit().full((a - b).abs(), 2))));
        let body = vec![pairs(&self.theme, rows)];
        Some(self.section("Pair", "", body, window, cx))
    }

    fn in_series(&mut self, net: NetId, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let mut signals = self.browser.signals.iter();
        let signal = signals.find(|signal| signal.nets.contains(&net))?.clone();
        let footprints = &self.design.board.footprints;
        let parts = signal.parts.iter().filter_map(|&part| footprints.get(part));
        let parts: Vec<&str> = parts.map(|part| part.reference()).collect();
        let mut rows = vec![row("Parts", parts.join(", "))];
        for &other in signal.nets.iter().filter(|other| **other != net) {
            rows.push(("Net".into(), self.partner_link("series", other, cx)));
        }
        let long = self.signal_length(&signal);
        rows.extend(long.map(|long| row("Length of all", self.unit().full(long, 2))));
        let body = vec![pairs(&self.theme, rows)];
        Some(self.section("Through series parts", "", body, window, cx))
    }

    fn partner_link(&self, id: &'static str, net: NetId, cx: &mut Context<Self>) -> AnyElement {
        link((id, net.0 as usize), self.design.net_marked(net), &self.theme)
            .on_click(cx.listener(move |this, _, _, cx| this.select(Selection::Net(net), false, cx)))
            .into_any_element()
    }
}
