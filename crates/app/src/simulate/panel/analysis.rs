//! The Simulation panel: the choice of what to simulate at its top, and the results under it once the board is
//! simulated.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::{
    panels::section::scroller,
    simulate::{ResultKind, signals::Scope},
    widgets::{Seg, choice, seg},
    workspace::{View, Workspace},
};

/// What can be simulated, by the names the user sees.
const ANALYSES: [(ResultKind, &str); 4] = [
    (ResultKind::Drop, "Voltage drop"),
    (ResultKind::Current, "Current"),
    (ResultKind::Heat, "Heat"),
    (ResultKind::Signals, "Signals"),
];

impl Workspace {
    /// The whole panel. Outside Simulate it offers the choice, and choosing opens Simulate.
    pub(crate) fn simulation_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let simulating = self.view == View::Simulate;
        let on = simulating
            .then(|| ANALYSES.iter().position(|a| a.0 == self.result_kind))
            .flatten();
        let names = ANALYSES.iter().map(|a| choice(a.1)).collect();
        // Shared out across the panel, so all four fit at its narrowest.
        let pick = seg("analyses", Seg::Wide, names, on, &self.theme, cx, |this, i, _, cx| {
            this.set_view(View::Simulate, cx);
            this.simulate(ANALYSES[i].0, cx);
        });
        let mut list = vec![div().px(px(10.)).pb(px(10.)).child(pick).into_any_element()];
        if simulating {
            list.extend(self.signal_scope(cx));
            list.extend(self.results_properties(window, cx));
        } else {
            let about = div().px(px(14.)).text_color(self.theme.ink3);
            list.push(about.child("Choose what to simulate.").into_any_element());
        }
        let scroll = self.scroll("simulation");
        let body = div().flex().flex_col().pb(px(10.)).children(list);
        scroller("simulation", &scroll, body).into_any_element()
    }

    /// Signals are looked at all together or one by one.
    fn signal_scope(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let lines = &self.simulation.lines;
        if self.result_kind != ResultKind::Signals || !self.design.has_board {
            return None;
        }
        let on = Some(usize::from(lines.scope == Scope::Line));
        let names = vec![choice("Whole board"), choice("One signal")];
        let pick = seg(
            "signal scope",
            Seg::Wide,
            names,
            on,
            &self.theme,
            cx,
            |this, i, _, cx| {
                this.set_scope(if i == 0 { Scope::Board } else { Scope::Line }, cx);
            },
        );
        Some(div().px(px(10.)).pb(px(10.)).child(pick).into_any_element())
    }
}
