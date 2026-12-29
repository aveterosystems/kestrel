//! Whether the board passes, one line for each supply, the hottest part and each line with a target.

use std::collections::HashSet;

use ecad_model::NetId;
use ecad_needs::Rail;
use gpui::{AnyElement, Context, Div, FontWeight, Hsla, IntoElement, ParentElement, Stateful, Styled, div, prelude::*};

use crate::{
    design::names::net_short,
    panels::section::list_line,
    simulate::{
        MOST_LOST, ResultKind,
        fields::figure_of,
        figures::{give_or_take, keeps_cool, millivolts, show},
        signals::Scope,
        trial::EACH_IN_WORDS,
    },
    workspace::{View, Workspace},
};

impl Workspace {
    /// Results against their limits: what is right and wrong with the board. Without any it says what to do.
    pub(super) fn results_health(&self, cx: &mut Context<Self>) -> AnyElement {
        let simulation = &self.simulation;
        let solved = |r: &&Rail| simulation.worst(&self.full_net_name(r.net)).is_some();
        let mut rows: Vec<Stateful<Div>> = simulation
            .rails
            .iter()
            .filter(solved)
            .map(|r| self.verdict_line(r.net, cx))
            .collect();
        let heat = simulation.heat.as_ref().and_then(|a| {
            Some((
                a.results.heat.as_ref()?.hottest.first()?.clone(),
                simulation.is_old(a, &self.design),
            ))
        });
        rows.extend(heat.map(|(h, old)| {
            let limit = simulation.board_limit();
            let small = format!("{} of {limit} °C", give_or_take(h.celsius, h.within));
            list_line("hottest", "Hottest point", small, false, self.row_height(), &self.theme)
                .child(match keeps_cool(h.celsius, h.within, limit) {
                    Some(good) => self.verdict(good),
                    None => verdict_word("Unsure", self.theme.warn),
                })
                .when(old, |s| s.opacity(0.5))
                .on_click(cx.listener(|this, _, _, cx| this.simulate(ResultKind::Heat, cx)))
        }));
        let held = self.simulation.lines.all.iter().flatten();
        let held = held.filter(|s| self.simulation.lines.verdicts.contains_key(s));
        rows.extend(held.map(|s| self.signal_line(*s, false, cx)));
        rows.extend(self.review_line(cx));
        let ground = self.ground_health(cx);
        let loops = self.simulation.loops.found.as_ref().map_or(0, Vec::len);
        rows.extend((0..loops).filter_map(|i| self.loop_line(i, cx)));
        if !rows.is_empty() {
            return Self::wide_rows(rows.into_iter().chain(ground).collect());
        }
        let note = if !self.design.has_board {
            "No board to simulate.".to_owned()
        } else if self.simulation.is_only_tried() {
            format!("Assumes {EACH_IN_WORDS} per part. Enter the actual currents to see if it passes.")
        } else {
            "Choose what to simulate.".to_owned()
        };
        let ground = ground.map(|line| Self::wide_rows(vec![line]).into_any_element());
        let note = div().text_color(self.theme.ink3).child(note);
        div().child(note).children(ground).into_any_element()
    }

    /// The largest loss of a supply, or else the hottest point or how whole the ground is, for the header of the folded panel.
    pub(crate) fn results_in_short(&self) -> String {
        let simulation = &self.simulation;
        if simulation.step.is_some() {
            return "Solving…".to_owned();
        }
        let lost = |r: &Rail| Some((simulation.worst(&self.full_net_name(r.net))?.0, r.net));
        let most = simulation
            .rails
            .iter()
            .filter_map(lost)
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((volts, net)) = most {
            return format!("{} {}", self.design.net_marked(net), millivolts(volts));
        }
        let hot = simulation
            .heat
            .as_ref()
            .and_then(|a| a.results.heat.as_ref()?.hottest.first());
        match hot {
            Some(h) => show(ResultKind::Heat, h.celsius),
            None if simulation.is_only_tried() => "Assumed loads".to_owned(),
            // It needs nothing from the user, so it is there before anything was run.
            None => self.ground_in_short().map_or("Not run".to_owned(), |ground| {
                format!("Ground {}", ground.replace(" longer", ""))
            }),
        }
    }

    /// What the review of the signals found. No standard says how much may be lost, so it neither passes nor fails.
    fn review_line(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let review = &self.simulation.lines.review;
        let small = match review.worst.len() {
            _ if !review.is_done() => return None,
            0 if review.count_unknown() > 0 => format!("{} not calculated", review.count_unknown()),
            0 => "No issues".to_owned(),
            count => format!("{count} to look at"),
        };
        let line = list_line(
            "layer changes",
            "Layer changes",
            small,
            false,
            self.row_height(),
            &self.theme,
        );
        Some(line.on_click(cx.listener(|this, _, _, cx| {
            this.simulation.lines.scope = Scope::Board;
            this.simulate(ResultKind::Signals, cx);
        })))
    }

    pub(super) fn verdict(&self, good: bool) -> Div {
        if good {
            verdict_word("Pass", self.theme.ok)
        } else {
            verdict_word("Fail", self.theme.err)
        }
    }

    pub(super) fn verdict_line(&self, net: NetId, cx: &mut Context<Self>) -> Stateful<Div> {
        let simulation = &self.simulation;
        let full = self.full_net_name(net);
        let worst = simulation.worst(&full);
        let on = self.view == View::Simulate && self.result_kind != ResultKind::Heat && simulation.net == Some(net);
        let small = worst.as_ref().map_or(String::new(), |(lost, _, volts)| {
            format!("{} of {:.0} mV", figure_of(lost * 1e3), MOST_LOST * volts.abs() * 1e3)
        });
        let old = simulation
            .power
            .as_ref()
            .is_some_and(|a| simulation.is_old(a, &self.design));
        let verdict = worst.map(|(lost, _, volts)| self.verdict(lost <= MOST_LOST * volts.abs()));
        list_line(
            ("rail", net.0 as usize),
            net_short(&full),
            small,
            on,
            self.row_height(),
            &self.theme,
        )
        .when(on, |s| s.bg(self.theme.pick))
        .when(old, |s| s.opacity(0.5))
        .children(verdict)
        .on_click(cx.listener(move |this, _, _, cx| {
            if this.view != View::Simulate || this.result_kind == ResultKind::Heat {
                this.simulate(ResultKind::Drop, cx);
            }
            this.show_net_results(net, cx);
        }))
    }

    /// The parts that can be given a power: those that have one or were picked, and then those that take current.
    pub(crate) fn warm_parts(&self) -> Vec<usize> {
        let simulation = &self.simulation;
        let design = &self.design;
        let mut out: Vec<usize> = simulation.warm.clone();
        let mut rest: Vec<usize> = simulation.rails.iter().flat_map(|r| &r.loads).copied().collect();
        rest.sort_by_key(|p| design.facts.part_list.iter().position(|q| q == p));
        out.extend(rest);
        let mut seen = HashSet::new();
        out.retain(|p| seen.insert(*p));
        out
    }
}

fn verdict_word(word: &'static str, colour: Hsla) -> Div {
    div()
        .relative()
        .flex_none()
        .font_weight(FontWeight::MEDIUM)
        .text_color(colour)
        .child(word)
}
