//! The result in one figure, or why there is none yet.

use ecad_model::{LayerId, NetId, Point};
use gpui::{AnyElement, Context, Div, Stateful, prelude::*};

use crate::{
    design::names::net_short,
    simulate::{
        Answer, MOST_LOST, ResultKind,
        figures::{millivolts, show},
        is_ground,
        signals::Scope,
    },
    widgets::icons,
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn results_heading(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.result_kind == ResultKind::Signals {
            return match self.simulation.lines.scope {
                Scope::Board => self.review_heading(),
                Scope::Line => self.signal_heading(cx),
            };
        }
        let simulation = &self.simulation;
        if !simulation.problems.is_empty() {
            return self.heading(
                "Not solved",
                "Put this right first, then it runs again by itself.",
                vec![],
            );
        }
        let Some(answer) = simulation.answer(self.result_kind) else {
            return match simulation.step {
                Some(step) => self.heading("Solving…", format!("{step}."), vec![]),
                None => {
                    let (title, about) = before_solving(self.result_kind);
                    self.heading(title, about, vec![])
                }
            };
        };
        let net = simulation.net.unwrap_or_default();
        let found = match self.result_kind {
            ResultKind::Heat => self.hottest_point(answer, cx),
            ResultKind::Current => self.busiest_place(answer, net, cx),
            _ => self.most_lost(net, cx),
        };
        found.unwrap_or_else(|| {
            let full = self.full_net_name(net);
            let about = if is_ground(&full) {
                "The way back to the sources. The colours show how far it rises."
            } else {
                "Nothing takes current from this net yet."
            };
            self.heading(net_short(&full), about, vec![])
        })
    }

    fn hottest_point(&self, answer: &Answer, cx: &mut Context<Self>) -> Option<AnyElement> {
        let hot = answer.results.heat.as_ref()?.hottest.first()?;
        let about = format!("Hottest point,{}", self.near_part(hot.at));
        let buttons = self.place_buttons(hot.at, Some(hot.layer), cx);
        Some(self.heading(show(ResultKind::Heat, hot.celsius), about, buttons))
    }

    fn busiest_place(&self, answer: &Answer, net: NetId, cx: &mut Context<Self>) -> Option<AnyElement> {
        let power = answer.results.power.as_ref()?;
        let worst = power.worst.iter().find(|w| w.net == net)?;
        let about = format!("Busiest place,{}. {}.", self.near_part(worst.at), worst.cause);
        let buttons = self.place_buttons(worst.at, worst.layer, cx);
        Some(self.heading(show(ResultKind::Current, worst.density), about, buttons))
    }

    /// The part of the net that loses the most voltage.
    fn most_lost(&self, net: NetId, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (lost, part, volts) = self.simulation.worst(&self.full_net_name(net))?;
        let back = self.supply_of(net).is_some_and(|s| s.to.is_some());
        let way = if back { " and back" } else { "" };
        let within = if lost <= MOST_LOST * volts.abs() {
            "Within"
        } else {
            "Over"
        };
        let at = self.design.facts.part_of.get(&*part).copied();
        let buttons = at.map(|p| {
            self.head_button("go", "Go to it", icons::action("go", false))
                .on_click(cx.listener(move |this, _, _, cx| this.show_part(p, cx)))
        });
        let limit = MOST_LOST * 100.;
        let about = format!("Lost on the way to {part}{way}. {within} the {limit:.0}% limit.");
        Some(self.heading(millivolts(lost), about, buttons.into_iter().collect()))
    }

    /// Ways to look at a place on the board.
    fn place_buttons(&self, at: Point, layer: Option<LayerId>, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let go = self.head_button("go", "Go to it", icons::action("go", false));
        let mut buttons = vec![go.on_click(cx.listener(move |this, _, _, cx| this.go_to_place(at, layer, cx)))];
        if !self.board_3d.shown {
            buttons.extend(self.head_commands(&[("d3", "See in 3D")], cx));
        }
        buttons
    }
}

/// What to say when there is no result yet.
fn before_solving(kind: ResultKind) -> (&'static str, &'static str) {
    match kind {
        ResultKind::Current => (
            "Current",
            "Give at least one part a current to see how it spreads through the copper.",
        ),
        ResultKind::Heat => (
            "Heat",
            "Give at least one part a power, or a net a load, to see how warm the board gets.",
        ),
        ResultKind::Drop | ResultKind::Signals => (
            "Voltage drop",
            "Give at least one part a current to see how much voltage is lost on the way.",
        ),
    }
}
