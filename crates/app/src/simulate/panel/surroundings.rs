//! The air round the board: how warm it is, how the board is held in it, and how it moves.

use ecad_sim::{Standing, WindFrom};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, px};

use crate::{
    overlays::{MenuLine, OverlayContent},
    simulate::Figure,
    widgets::{
        chooser, opens,
        rows::{pairs, row},
    },
    workspace::Workspace,
};

const HELD: &[(&str, Standing)] = &[("Lies flat", Standing::Flat), ("Upright, as drawn", Standing::Upright)];
const SIDES: &[(&str, Option<WindFrom>)] = &[
    ("Not known", None),
    ("The left", Some(WindFrom::Left)),
    ("The right", Some(WindFrom::Right)),
    ("The top", Some(WindFrom::Top)),
    ("The bottom", Some(WindFrom::Bottom)),
];

impl Workspace {
    /// `from_copper` is a fact that belongs below these.
    pub(super) fn surroundings_section(
        &mut self,
        from_copper: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let air = self.simulation.setup.air.clone();
        let value = |this: &Self| this.simulation.setup.air.ambient_c.to_string();
        let warm = self.figure_field(Figure::Air, "Air temperature", value, window, cx);
        let mut facts: Vec<(SharedString, AnyElement)> = vec![("Air, °C".into(), in_a_row(warm))];
        if air.film.is_some() {
            facts.push(row("Cooling", "Set for each face"));
        } else {
            let held = self.one_of(
                "board held",
                "How the board is held",
                HELD,
                air.board,
                cx,
                |this, v, cx| this.change_setup(cx, |s| s.setup.air.board = v),
            );
            let value = |this: &Self| this.simulation.setup.air.speed.to_string();
            let speed = self.figure_field(Figure::Wind, "Air speed in metres per second", value, window, cx);
            facts.push(("Board".into(), held));
            facts.push(("Speed, m/s".into(), in_a_row(speed)));
            if air.speed > 0. {
                let from = self.one_of(
                    "wind from",
                    "Wind direction",
                    SIDES,
                    air.wind_from,
                    cx,
                    |this, v, cx| this.change_setup(cx, |s| s.setup.air.wind_from = v),
                );
                facts.push(("Comes from".into(), from));
            }
        }
        let value = |this: &Self| {
            let limit = this.simulation.setup.board_limit_c;
            limit.map_or(String::new(), |celsius| celsius.to_string())
        };
        let limit = self.figure_field(Figure::BoardLimit, "Board temperature limit", value, window, cx);
        facts.push(("Board limit, °C".into(), in_a_row(limit)));
        facts.extend(from_copper.map(|watts| row("From copper", watts)));
        let note = self.when_shut("Surroundings", |_| match air.speed {
            speed if speed > 0. => format!("{} °C, {speed} m/s", air.ambient_c),
            _ => format!("{} °C, still air", air.ambient_c),
        });
        self.section("Surroundings", note, vec![pairs(&self.theme, facts)], window, cx)
    }

    /// Shows which of a few things is set, and opens a list to choose another.
    pub(super) fn one_of<T: Copy + PartialEq + 'static>(
        &self,
        id: impl Into<gpui::ElementId>,
        label: impl Into<SharedString>,
        choices: &'static [(&'static str, T)],
        now: T,
        cx: &mut Context<Self>,
        set: impl Fn(&mut Self, T, &mut Context<Self>) + Copy + 'static,
    ) -> AnyElement {
        let shown = choices.iter().find(|c| c.1 == now).map_or("", |c| c.0);
        let button = chooser(id, label, shown, &self.theme).h(px(21.));
        let button = opens(button, cx, move |this, at, window, cx| {
            let line = |&(name, value): &(&'static str, T)| {
                let line = MenuLine::new(name, move |this: &mut Self, _, cx| set(this, value, cx));
                Some(line.on(value == now))
            };
            let list = choices.iter().map(line).collect();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        div().flex().child(button).into_any_element()
    }
}

/// A box as wide as the others in a list of facts, clear of a box below it.
pub(super) fn in_a_row(field: gpui::Div) -> AnyElement {
    field.w(px(76.)).mb(px(3.)).into_any_element()
}
