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
const ANALYSES: [(ResultKind, &str); 5] = [
    (ResultKind::Drop, "Drop"),
    (ResultKind::Current, "Current"),
    (ResultKind::Heat, "Heat"),
    (ResultKind::Signals, "Signals"),
    (ResultKind::Ground, "Ground"),
];

impl Workspace {
    /// The whole panel: the circuit of the schematic, or the board. For the board, outside Simulate it offers the
    /// choice, and choosing opens Simulate.
    pub(crate) fn simulation_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let names = vec![choice("Circuit"), choice("Board")];
        let on = Some(usize::from(!self.circuit_shown()));
        let what = seg("simulated", Seg::Wide, names, on, &self.theme, cx, |this, i, _, cx| {
            this.show_circuit(i == 0, cx);
        });
        let mut list = vec![div().px(px(10.)).pb(px(10.)).child(what).into_any_element()];
        if self.circuit_shown() {
            list.extend(self.circuit_body(window, cx));
        } else {
            list.extend(self.board_simulation(window, cx));
        }
        let scroll = self.scroll("simulation");
        let body = div().flex().flex_col().pb(px(10.)).children(list);
        scroller("simulation", &scroll, body).into_any_element()
    }

    fn board_simulation(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let simulating = self.view == View::Simulate;
        // Both are about where current is dense.
        let tab = match self.result_kind {
            ResultKind::Loops | ResultKind::Network => ResultKind::Current,
            ResultKind::Emissions => ResultKind::Signals,
            kind => kind,
        };
        let on = simulating.then(|| ANALYSES.iter().position(|a| a.0 == tab)).flatten();
        let names = ANALYSES.iter().map(|a| choice(a.1)).collect();
        // Shared out across the panel, so all five fit at its narrowest.
        let pick = seg("analyses", Seg::Wide, names, on, &self.theme, cx, |this, i, _, cx| {
            this.set_view(View::Simulate, cx);
            this.simulate(ANALYSES[i].0, cx);
        });
        let mut list = vec![div().px(px(10.)).pb(px(10.)).child(pick).into_any_element()];
        if simulating {
            list.extend(self.signal_scope(cx));
            list.extend(self.current_scope(cx));
            list.extend(self.results_properties(window, cx));
        } else {
            list.push(div().px(px(14.)).child(self.results_health(cx)).into_any_element());
        }
        list
    }

    /// Current is looked at as the supplies carry it all the time, in the instant that a converter switches, or over
    /// frequency as the capacitors feed the loads.
    fn current_scope(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        const SCOPES: [ResultKind; 3] = [ResultKind::Current, ResultKind::Loops, ResultKind::Network];
        let on = SCOPES.iter().position(|s| *s == self.result_kind);
        if on.is_none() || !self.design.has_board {
            return None;
        }
        let names = vec![choice("Supplies"), choice("Switching loops"), choice("Decoupling")];
        let pick = seg(
            "current scope",
            Seg::Wide,
            names,
            on,
            &self.theme,
            cx,
            |this, i, _, cx| this.simulate(SCOPES[i], cx),
        );
        Some(div().px(px(10.)).pb(px(10.)).child(pick).into_any_element())
    }

    /// Signals are looked at all together, one by one, or by what they radiate.
    fn signal_scope(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let lines = &self.simulation.lines;
        let is_ours = matches!(self.result_kind, ResultKind::Signals | ResultKind::Emissions);
        if !is_ours || !self.design.has_board {
            return None;
        }
        let on = match self.result_kind {
            ResultKind::Emissions => Some(2),
            _ => Some(usize::from(lines.scope == Scope::Line)),
        };
        let names = vec![choice("Whole board"), choice("One signal"), choice("Emissions")];
        let pick = seg(
            "signal scope",
            Seg::Wide,
            names,
            on,
            &self.theme,
            cx,
            |this, i, _, cx| {
                if i == 2 {
                    return this.simulate(ResultKind::Emissions, cx);
                }
                if this.result_kind != ResultKind::Signals {
                    this.simulate(ResultKind::Signals, cx);
                }
                this.set_scope(if i == 0 { Scope::Board } else { Scope::Line }, cx);
            },
        );
        Some(div().px(px(10.)).pb(px(10.)).child(pick).into_any_element())
    }
}
