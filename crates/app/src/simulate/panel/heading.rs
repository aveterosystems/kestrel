//! The result in one figure, or why there is none yet.

use ecad_model::{LayerId, NetId, Point};
use ecad_nets::is_ground;
use gpui::{AnyElement, Context, Div, Stateful, div, prelude::*};

use crate::{
    design::names::net_short,
    simulate::{
        Answer, MOST_LOST, ResultKind,
        figures::{keeps_cool, likely, millivolts, show},
        signals::Scope,
        trial::EACH_IN_WORDS,
    },
    widgets::icons,
    workspace::Workspace,
};

/// What makes a trial the real thing.
const GIVE_CURRENTS: &str = "Enter the actual currents for a real result.";

impl Workspace {
    pub(super) fn results_heading(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.result_kind == ResultKind::Signals {
            return match self.simulation.lines.scope {
                Scope::Board => self.review_heading(),
                Scope::Line => self.signal_heading(cx),
            };
        }
        if self.result_kind == ResultKind::Ground {
            return self.ground_heading();
        }
        if self.result_kind == ResultKind::Loops {
            return self.loop_heading(cx);
        }
        if self.result_kind == ResultKind::Emissions {
            return self.emission_heading(cx);
        }
        if self.result_kind == ResultKind::Network {
            return self.network_heading(cx);
        }
        let simulation = &self.simulation;
        if !simulation.problems.is_empty() {
            return self.heading("Not solved", "Fix this and it will run again.", vec![]);
        }
        // A trial is about one net only, and the next one may be on its way.
        let answer = simulation.answer(self.result_kind);
        let Some(answer) = answer.filter(|a| !a.is_trial || simulation.step.is_none()) else {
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
            _ => self.most_lost(answer, net, cx),
        };
        let found = found.unwrap_or_else(|| {
            let full = self.full_net_name(net);
            let about = if is_ground(&full) && answer.is_trial {
                format!("Return path. Colours show the voltage rise with {EACH_IN_WORDS} per part.")
            } else if is_ground(&full) {
                "Return path. Colours show the voltage rise.".to_owned()
            } else {
                "No loads on this net yet.".to_owned()
            };
            self.heading(net_short(&full), about, vec![])
        });
        let old = simulation.is_old(answer, &self.design);
        div().when(old, |s| s.opacity(0.5)).child(found).into_any_element()
    }

    fn hottest_point(&self, answer: &Answer, cx: &mut Context<Self>) -> Option<AnyElement> {
        let heat = answer.results.heat.as_ref()?;
        let hot = heat.hottest.first()?;
        let by = match heat.readings.iter().filter(|r| r.used).count() {
            0 => "",
            1 => ", by your reading",
            _ => ", by your readings",
        };
        let limit = self.simulation.board_limit();
        let verdict = match keeps_cool(hot.celsius, hot.within, limit) {
            Some(true) => "Within",
            Some(false) => "Over",
            None => "May go over",
        };
        let mut about = format!(
            "Hottest point,{}. Likely {}{by}. {verdict} the {limit}\u{a0}°C limit.",
            self.near_part(hot.at, Some(hot.layer)),
            likely(hot.celsius, hot.within)
        );
        if let Some(w) = &answer.results.unmeasured {
            about = format!("{about} {w}");
        }
        let buttons = self.place_buttons(hot.at, Some(hot.layer), cx);
        Some(self.heading(show(ResultKind::Heat, hot.celsius), about, buttons))
    }

    fn busiest_place(&self, answer: &Answer, net: NetId, cx: &mut Context<Self>) -> Option<AnyElement> {
        let power = answer.results.power.as_ref()?;
        let worst = power.worst.iter().find(|w| w.net == net)?;
        let mut about = format!(
            "Highest current density,{}. {}.",
            self.near_part(worst.at, worst.layer),
            worst.cause
        );
        if answer.is_trial {
            about += &format!(" Assumes {EACH_IN_WORDS} per part. {GIVE_CURRENTS}");
        }
        let buttons = self.place_buttons(worst.at, worst.layer, cx);
        Some(self.heading(show(ResultKind::Current, worst.density), about, buttons))
    }

    /// The part of the net that loses the most voltage.
    fn most_lost(&self, answer: &Answer, net: NetId, cx: &mut Context<Self>) -> Option<AnyElement> {
        let name = self.full_net_name(net);
        let (lost, part, volts) = answer.worst(&name)?;
        let mut sources = answer.setup.sources.iter();
        let back = sources.any(|s| s.from.net == name && s.to.is_some());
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
        let about = if answer.is_trial {
            format!("Drop to {part}{way}, assuming {EACH_IN_WORDS} per part. {GIVE_CURRENTS}")
        } else {
            format!("Drop to {part}{way}. {within} the {limit:.0}% limit.")
        };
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
            "Enter a current for at least one part to see the current density.",
        ),
        ResultKind::Heat => (
            "Heat",
            "Enter a power for at least one part, or a load on a net, to see temperatures.",
        ),
        ResultKind::Drop
        | ResultKind::Signals
        | ResultKind::Ground
        | ResultKind::Loops
        | ResultKind::Network
        | ResultKind::Emissions => (
            "Voltage drop",
            "Enter a current for at least one part to see the voltage drop.",
        ),
    }
}
