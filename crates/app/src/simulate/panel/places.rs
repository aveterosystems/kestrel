//! The worst places of a line, and the lines there are.

use gpui::{AnyElement, Context, Div, ParentElement, Stateful, Styled, Window, div, prelude::*};

use crate::{
    panels::section::list_line,
    simulate::{
        ResultKind,
        panel::{remark, speed::capital},
        signals::{Fault, Place, Scope, Signal, signal_name},
    },
    workspace::{Selection, View, Workspace},
};

impl Workspace {
    pub(super) fn worst_places(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let places = &self.simulation.lines.judged.places;
        if places.is_empty() {
            return None;
        }
        let (_, more) = self.first_few("places", (0..places.len()).collect(), |_| false, cx);
        let listed = self.listed_places().to_vec();
        let rows = listed.into_iter().enumerate().map(|(i, p)| self.place_line(i, p, cx));
        let mut body = vec![Self::wide_rows(rows.collect())];
        body.extend(more);
        let about = "The numbers are on the board as well, where there is room. The worst come first: no way back, then what is furthest off \
                     over the longest way.";
        body.push(remark(about, &self.theme));
        Some(self.section("Worst places", "", body, window, cx))
    }

    fn place_line(&self, i: usize, place: Place, cx: &mut Context<Self>) -> Stateful<Div> {
        let ohms = place.ohms.map(|z| format!("{z:.0} Ω"));
        let with = |name: &str| {
            ohms.as_ref()
                .map_or(name.trim_end_matches(',').to_owned(), |z| format!("{name} {z}"))
        };
        let sure = self
            .simulation
            .lines
            .chosen
            .is_some_and(|s| self.target_of(s).is_some());
        let what = match place.fault {
            Fault::Missing => "No return path".to_owned(),
            Fault::Partial => with("Partial return,"),
            // Most of a long place may be far less off than its worst.
            Fault::High if sure => with("Too high, up to"),
            Fault::Low if sure => with("Too low, down to"),
            Fault::High => with("Highest,"),
            Fault::Low => with("Lowest,"),
            Fault::Apart => with("Pair apart,"),
        };
        let name = format!("{}  {what}{}", i + 1, self.near_part(place.at()));
        let length = self.unit().full(place.length, 1);
        list_line(("place", i), name, length, false, self.row_height(), &self.theme)
            .child(div().relative().flex_none().text_color(self.theme.link).child("Go to"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.look_closely(place.net, place.piece, cx);
                this.go_to_place(place.at(), Some(place.piece.layer), cx);
            }))
    }

    /// Every line, to choose one from.
    pub(super) fn signal_list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut all: Vec<Signal> = self.all_signals().to_vec();
        let chosen = self.simulation.lines.chosen;
        // One that was clicked on the board may not look like a line.
        all.extend(chosen.filter(|s| !all.contains(s)));
        let keep = |s: Signal| chosen == Some(s) || self.target_of(s).is_some();
        let (few, more) = self.first_few("signals", all, keep, cx);
        // The one that would come up first is not lit before anybody has picked it.
        let picked = self.selected_net();
        let is_on = |s: Signal| chosen == Some(s) && s.nets().any(|n| Some(n) == picked);
        let rows = few.into_iter().map(|s| self.signal_line(s, is_on(s), cx));
        let mut body = vec![Self::wide_rows(rows.collect())];
        body.extend(more);
        body.push(remark(
            "The fastest first, and what each is taken for. Choose one, or click its track on the board, to see why and \
             to correct it.",
            &self.theme,
        ));
        self.section("Signals", "", body, window, cx)
    }

    /// A line with its impedance, and whether it is good if it has a target.
    pub(super) fn signal_line(&self, signal: Signal, on: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let known = self.simulation.lines.verdicts.get(&signal);
        let speed = || {
            self.speed_of(signal).map_or(String::new(), |s| {
                if s.typed.is_some() {
                    "As you typed".to_owned()
                } else {
                    // How fast it is taken to be is said with the signal itself. Here its name needs the room.
                    capital(self.kind_name(s).split(" at ").next().unwrap_or_default())
                }
            })
        };
        let small = known.map_or_else(speed, |(usual, target, _)| {
            usual.map_or("No figure".to_owned(), |z| format!("{z:.1} of {target} Ω"))
        });
        let name = signal_name(&self.design, signal);
        list_line(
            ("signal", signal.net.0 as usize),
            name,
            small,
            on,
            self.row_height(),
            &self.theme,
        )
        .when(on, |s| s.bg(self.theme.pick))
        .children(known.map(|(_, _, passes)| self.verdict(*passes)))
        .on_click(cx.listener(move |this, _, _, cx| this.show_signal(signal, cx)))
    }

    pub(in crate::simulate) fn show_signal(&mut self, signal: Signal, cx: &mut Context<Self>) {
        self.select(Selection::Net(signal.net), true, cx);
        if self.view != View::Simulate || self.result_kind != ResultKind::Signals {
            self.simulation.lines.scope = Scope::Line;
            self.simulate(ResultKind::Signals, cx);
        } else {
            self.set_scope(Scope::Line, cx);
        }
    }
}
