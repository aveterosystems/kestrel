//! Switching loops: their inductance, what each capacitor does in them, and how that was worked out.

use ecad_sim::loops::LoopResult;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Stateful, Styled, Window, div, prelude::*, px};

use crate::{
    panels::section::list_line,
    simulate::{ResultKind, loops::Found, loops::part_name, nanohenries, panel::remark},
    widgets::{
        icons, link,
        rows::{cells, grey, pairs, row},
    },
    workspace::{View, Workspace},
};

impl Workspace {
    /// The loop on show in one figure, or why there is none.
    pub(super) fn loop_heading(&self, cx: &mut Context<Self>) -> AnyElement {
        let loops = &self.simulation.loops;
        let Some(all) = &loops.found else {
            return self.heading("Solving…", "Finding the loops.", vec![]);
        };
        let Some(found) = loops.chosen() else {
            debug_assert!(all.is_empty());
            let about = "No switching converter with a capacitor at its switches was found. If there is one, add its small \
                current loop to the layout needs.";
            return self.heading("No switching loops", about, vec![]);
        };
        let go = self.head_button("go", "Go to it", icons::action("go", false));
        let go = go.on_click(cx.listener(|this, _, _, cx| this.go_to_loop(cx)));
        match (&found.answer, found.result()) {
            (_, Some(result)) => {
                let about = format!(
                    "Loop inductance at {}. The smaller, the less ringing and radiation. No standard sets a limit, so \
                     use it to compare layouts.",
                    found.name
                );
                self.heading(nanohenries(result.henries), about, vec![go])
            }
            (Some(_), None) => self.heading("Not solved", "Fix this and it will run again.", vec![go]),
            (None, None) => self.heading("Solving…", format!("{}.", loops.step.unwrap_or("Starting")), vec![go]),
        }
    }

    pub(super) fn loop_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let count = self.simulation.loops.found.as_ref().map_or(0, Vec::len);
        if count == 0 {
            return vec![];
        }
        let mut out = vec![];
        if count > 1 {
            let rows = (0..count).filter_map(|i| self.loop_line(i, cx)).collect();
            out.push(self.section("Switching loops", "", vec![Self::wide_rows(rows)], window, cx));
        }
        let table = self.loop_capacitors(cx);
        out.push(self.section("Capacitors", "", table, window, cx));
        out.extend(self.holes_section(window, cx));
        out.extend(self.loop_method(window, cx));
        out
    }

    /// One loop with its inductance, which opens it.
    pub(super) fn loop_line(&self, which: usize, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let loops = &self.simulation.loops;
        let found = loops.found.as_ref()?.get(which)?;
        let small = match (&found.answer, found.result()) {
            (_, Some(result)) => nanohenries(result.henries),
            (Some(_), None) => "Not solved".to_owned(),
            (None, None) => "…".to_owned(),
        };
        let is_seen = self.view == View::Simulate && self.result_kind == ResultKind::Loops;
        let on = is_seen && loops.chosen == which;
        let mut name = format!("{} loop", found.name);
        // A chip with several converters has a loop for each.
        let is_alike = |other: &&Found| other.name == found.name;
        if loops.found.iter().flatten().filter(is_alike).count() > 1 {
            let first = part_name(&self.design.board, &found.asked.capacitors[0]);
            name = format!("{name}, {first}");
        }
        let line = list_line(("loop", which), name, small, on, self.row_height(), &self.theme);
        Some(
            line.when(on, |s| s.bg(self.theme.pick))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.view != View::Simulate || this.result_kind != ResultKind::Loops {
                        this.simulate(ResultKind::Loops, cx);
                    }
                    this.show_loop(which, cx);
                })),
        )
    }

    fn loop_capacitors(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let Some(found) = self.simulation.loops.chosen() else {
            return vec![];
        };
        let titles = [(0., "Part"), (56., "Current"), (76., "Alone")];
        let titles = titles.map(|(wide, name)| (wide, grey(name, theme)));
        let mut out = vec![cells(titles.into()).into_any_element()];
        let mut order: Vec<usize> = (0..found.asked.capacitors.len()).collect();
        if let Some(result) = found.result() {
            order.sort_by(|a, b| result.capacitors[*b].share.total_cmp(&result.capacitors[*a].share));
        }
        out.extend(order.into_iter().map(|i| self.loop_capacitor(found, i, cx)));
        out.push(remark(
            "Share of the switched current, and the inductance with that capacitor alone.",
            theme,
        ));
        out
    }

    fn loop_capacitor(&self, found: &Found, which: usize, cx: &mut Context<Self>) -> AnyElement {
        let passed = &found.asked.capacitors[which];
        let part = passed.part;
        let board = &self.design.board;
        let name = link(("loop part", part), part_name(board, passed).to_owned(), &self.theme)
            .flex_none()
            .on_click(cx.listener(move |this, _, _, cx| this.show_part(part, cx)));
        let value = div().min_w_0().truncate().text_color(self.theme.ink3);
        let name = div()
            .flex()
            .gap(px(7.))
            .child(name)
            .child(value.child(board.footprints[part].value().to_owned()));
        let result = found.result().and_then(|r| r.capacitors.get(which));
        let share = result.map_or("–".to_owned(), |c| format!("{:.0} %", c.share * 100.));
        let alone = result.map_or("–".to_owned(), |c| c.alone.map_or("Not joined".into(), nanohenries));
        let columns = vec![
            (0., name.into_any_element()),
            (56., share.into_any_element()),
            (76., alone.into_any_element()),
        ];
        cells(columns).h(px(26.)).into_any_element()
    }

    fn loop_method(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let answer = self.simulation.loops.chosen()?.answer.as_ref()?.as_ref().ok()?;
        let result: &LoopResult = &answer.result;
        let facts = vec![
            row("Method", "Partial inductances (Ruehli, 1972)"),
            row("Squares", format!("{:.2} mm", result.square_mm)),
            row("Time", format!("{:.1} s", answer.seconds)),
            row("Error", format!("About {:.0}%, copper only", result.error * 100.)),
        ];
        let words = [
            "Colours show the current for 1 A in the loop, at the switching edge.",
            "Parts count as flat metal 0.2 mm above their pads. What is inside them comes on top, and is the same for \
             every layout with the same parts.",
        ];
        let body = std::iter::once(pairs(&self.theme, facts)).chain(words.map(|w| {
            let line = div().mt(px(6.)).text_color(self.theme.ink2).child(w);
            line.into_any_element()
        }));
        let body = body.collect();
        Some(self.section("Method", "", body, window, cx))
    }
}
