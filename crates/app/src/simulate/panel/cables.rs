//! What leaves the board by wire: the cables of connectors, and what each does to the board.

use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use crate::{
    overlays::{MenuLine, OverlayContent},
    settings::Unit,
    simulate::{
        Figure,
        fields::figure_of,
        figures::wire_text,
        panel::{names_of, remark, surroundings::in_a_row},
    },
    widgets::{
        chooser, link, opens,
        rows::{cells, pairs},
        tick,
    },
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn cables_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut body: Vec<AnyElement> = vec![];
        for part in self.simulation.cabled.clone() {
            body.push(self.cable(part, window, cx));
        }
        if self.can_have_cable().iter().all(Vec::is_empty) {
            body.push(remark("Click a part on the board to add a cable to it.", &self.theme));
        } else {
            body.push(self.cable_adder(cx));
            let about = "Cables carry heat off the board. To add one to a part not listed, click the part on the board \
                    first.";
            body.push(remark(about, &self.theme));
        }
        let note = self.when_shut("Cables", |this| {
            let cables = this.simulation.setup.cables.iter();
            names_of(&cables.map(|c| c.part.clone()).collect::<Vec<_>>())
        });
        self.section("Cables", note, body, window, cx)
    }

    /// One cable. Until it has a size there is nothing else to say about it.
    fn cable(&mut self, part: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let name = self.part_reference(part);
        let title = link(("cable", part), format!("Cable at {name}"), &self.theme)
            .on_click(cx.listener(move |this, _, _, cx| this.show_part(part, cx)));
        let remove = link(("remove cable", part), "Remove", &self.theme)
            .on_click(cx.listener(move |this, _, _, cx| this.remove_cable(part, false, cx)));
        let title = cells(vec![(0., title.into_any_element()), (-52., remove.into_any_element())]);

        let unit = self.unit();
        let (size, label) = match unit {
            Unit::Mm => (
                "Size, mm²",
                format!("Copper of the cable at {name} in square millimetres"),
            ),
            Unit::Mil => ("Size, AWG", format!("Gauge of the cable at {name}")),
        };
        let value = move |this: &Self| this.cable_at(part).map_or(String::new(), |c| wire_text(c.mm2, unit));
        let typed = self.figure_field(Figure::CableSize(part, unit), label, value, window, cx);
        let mut rows = vec![(size.into(), in_a_row(typed))];
        let guessed = self.cable_at(part).map(|c| c.guessed);
        if guessed.is_some() {
            rows.extend(self.cable_details(part, &name, window, cx));
        }
        let sure = guessed.map(|on| {
            tick(("cable guessed", part), "Size assumed", on, &self.theme)
                .on_click(cx.listener(move |this, _, _, cx| this.change_cable(part, cx, |c| c.guessed = !on)))
        });
        div()
            .mb(px(10.))
            .child(title)
            .child(pairs(&self.theme, rows))
            .children(sure)
            .into_any_element()
    }

    /// Which pins it is at, what is round it and what it carries, and then what comes of that.
    fn cable_details(
        &mut self,
        part: usize,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(SharedString, AnyElement)> {
        let value = move |this: &Self| this.cable_at(part).map_or(String::new(), |c| c.pads.join(", "));
        let pins = self.figure_field(
            Figure::CablePins(part),
            format!("Pins of {name} with a wire"),
            value,
            window,
            cx,
        );
        let mut rows = vec![
            ("Pins".into(), in_a_row(pins)),
            ("Wires".into(), self.covering_chooser(part, name, cx)),
        ];
        let known = self.knows_current_at(part);
        if !known {
            let value = move |this: &Self| {
                let amps = this.cable_at(part).and_then(|c| c.amps);
                amps.map_or(String::new(), |v| v.to_string())
            };
            let label = format!("Current in each wire at {name}");
            let amps = self.figure_field(Figure::CableAmps(part), label, value, window, cx);
            rows.push(("Current per wire, A".into(), in_a_row(amps)));
        }
        let answer = self.simulation.heat.as_ref();
        let stale = answer.is_some_and(|a| self.simulation.is_old(a, &self.design));
        let heat = answer.and_then(|a| a.results.heat.as_ref());
        let Some(does) = heat.and_then(|h| h.cables.iter().find(|c| c.part == name)) else {
            return rows;
        };
        let mut say = |what: &'static str, words: String| {
            let words = div().when(stale, |s| s.opacity(0.5)).child(words);
            rows.push((what.into(), words.into_any_element()));
        };
        if known {
            say("Current", format!("{} A at most in a wire", figure_of(does.amps)));
        }
        let what = if does.watts < 0. { "Brings" } else { "Takes off" };
        say(what, format!("{} W", figure_of(does.watts.abs())));
        if does.amps > 0. {
            say("Far away", format!("{:.0} °C from its own current", does.far));
        }
        rows
    }

    fn covering_chooser(&self, part: usize, name: &str, cx: &mut Context<Self>) -> AnyElement {
        const COVERINGS: &[(&str, bool)] = &[("Insulated", false), ("Bare", true)];
        let bare = self.cable_at(part).is_some_and(|c| c.bare);
        let label = format!("Wires at {name}");
        self.one_of(("covering", part), label, COVERINGS, bare, cx, move |this, bare, cx| {
            this.change_cable(part, cx, |c| c.bare = bare)
        })
    }

    /// Chooses a part to give a cable.
    fn cable_adder(&self, cx: &mut Context<Self>) -> AnyElement {
        let button = chooser("add cable", "Add a cable", "Add a cable", &self.theme).h(px(21.));
        let button = opens(button, cx, |this, at, window, cx| {
            let line = |part: usize| {
                let about = this.design.board.footprints[part].value().to_owned();
                let name = format!("{}  {about}", this.part_reference(part));
                Some(MenuLine::new(name, move |this: &mut Self, _, cx| {
                    this.simulation.cabled.push(part);
                    cx.notify();
                }))
            };
            let [connectors, others] = this
                .can_have_cable()
                .map(|parts| parts.into_iter().map(line).collect::<Vec<_>>());
            let between = (!connectors.is_empty() && !others.is_empty()).then_some(None);
            let list = connectors.into_iter().chain(between).chain(others).collect();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        div().flex().child(button).into_any_element()
    }
}
