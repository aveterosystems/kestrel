//! The results in the panels at the side. This file holds what every kind of result shares.
//!
//! - `verdict`: whether the board passes, in the health panel
//! - `power`: voltage drop and current density
//! - `heat`: temperatures

mod heat;
mod power;
mod verdict;

use ecad_model::{NetId, Point};
use ecad_render::Item as Drawn;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    design::names::net_short,
    panels::properties::rows::{cells, pairs, row, text},
    simulate::{
        Figure, MOST_LOST, ResultKind,
        fields::figure_of,
        figures::{millivolts, show},
        is_ground,
    },
    theme::Theme,
    widgets::{button, link},
    workspace::Workspace,
};

/// How many problems the panel lists.
const SOME: usize = 60;

/// How much of a list it shows before the user asks for all.
const FEW: usize = 8;

impl Workspace {
    pub fn results_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if !self.design.has_board {
            return vec![self.heading("No board", "This design has only a schematic.", vec![])];
        }
        let mut out = vec![self.results_heading(cx)];
        if self.result_kind == ResultKind::Signals {
            return out;
        }
        let theme = self.theme.clone();
        if self.file.is_some() && self.design.setup_file.is_none() {
            let why = "The simulation setup beside this project could not be read. It is left as it is, and nothing you change here is kept.";
            out.push(div().mb(px(12.)).text_color(theme.err).child(why).into_any_element());
        }
        let problems = self.simulation.problems.iter().take(SOME).enumerate();
        let problems: Vec<AnyElement> = problems
            .map(|(i, p)| {
                let place = p.at.map(|at| {
                    link(("problem", i), "Go to", &theme)
                        .on_click(cx.listener(move |this, _, _, cx| this.go_to_place(at, None, cx)))
                });
                let words = div().child(p.text.clone());
                div().mb(px(8.)).child(words).children(place).into_any_element()
            })
            .collect();
        if !problems.is_empty() {
            out.push(self.section("To put right", "", problems, window, cx));
        }
        out.extend(self.holes_section(window, cx));
        if self.result_kind == ResultKind::Heat {
            out.extend(self.heat_sections(window, cx));
        } else {
            out.extend(self.power_sections(window, cx));
        }
        out.extend(self.method_section(window, cx));
        out
    }

    fn results_heading(&self, cx: &mut Context<Self>) -> AnyElement {
        let simulation = &self.simulation;
        let (title, about) = match self.result_kind {
            ResultKind::Current => (
                "Current",
                "Give at least one part a current to see how it spreads through the copper.",
            ),
            ResultKind::Heat => (
                "Heat",
                "Give at least one part a power, or a net a load, to see how warm the board gets.",
            ),
            ResultKind::Signals => ("Signals", "Signals cannot be simulated yet."),
            ResultKind::Drop => (
                "Voltage drop",
                "Give at least one part a current to see how much voltage is lost on the way.",
            ),
        };
        if !simulation.problems.is_empty() {
            return self.heading(
                "Not solved",
                "Put this right first, then it runs again by itself.",
                vec![],
            );
        }
        let Some(a) = simulation.answer(self.result_kind) else {
            return match simulation.step {
                Some(step) => self.heading("Solving…", format!("{step}."), vec![]),
                None => self.heading(title, about, vec![]),
            };
        };
        let go = |at: Point, layer, cx: &mut Context<Self>| {
            vec![
                button("go", "Go to", &self.theme)
                    .on_click(cx.listener(move |this, _, _, cx| this.go_to_place(at, layer, cx))),
            ]
        };
        let net = simulation.net.unwrap_or_default();
        let full = self.full_net_name(net);
        match self.result_kind {
            ResultKind::Heat => {
                let hot = a.results.heat.as_ref().and_then(|h| h.hottest.first());
                hot.map(|h| {
                    let about = format!("Hottest point,{}", self.near_part(h.at));
                    self.heading(show(ResultKind::Heat, h.celsius), about, go(h.at, Some(h.layer), cx))
                })
            }
            ResultKind::Current => {
                let worst = a
                    .results
                    .power
                    .as_ref()
                    .and_then(|p| p.worst.iter().find(|w| w.net == net));
                worst.map(|w| {
                    self.heading(
                        show(ResultKind::Current, w.density),
                        format!("Busiest place,{}. {}.", self.near_part(w.at), w.cause),
                        go(w.at, w.layer, cx),
                    )
                })
            }
            _ => simulation.worst(&full).map(|(lost, part, volts)| {
                let back = self.supply_of(net).is_some_and(|s| s.to.is_some());
                let way = if back { " and back" } else { "" };
                let within = if lost <= MOST_LOST * volts.abs() {
                    "Within"
                } else {
                    "Over"
                };
                let at = self.design.facts.part_of.get(&*part).copied();
                let buttons = at.map(|p| {
                    button("go", "Go to", &self.theme)
                        .on_click(cx.listener(move |this, _, _, cx| this.show_part(p, cx)))
                });
                let limit = MOST_LOST * 100.;
                let about = format!("Lost on the way to {part}{way}. {within} the {limit:.0}% limit.");
                self.heading(millivolts(lost), about, buttons.into_iter().collect())
            }),
        }
        .unwrap_or_else(|| {
            let ground = is_ground(&full);
            let about = if ground {
                "The way back to the sources. The colours show how far it rises."
            } else {
                "Nothing takes current from this net yet."
            };
            self.heading(net_short(&full), about, vec![])
        })
    }

    fn result_part_line(&self, p: usize, value: AnyElement, typed: Div, cx: &mut Context<Self>) -> AnyElement {
        let name = self.part_reference(p);
        let about = self.design.board.footprints[p].value().to_owned();
        let part = div()
            .flex()
            .gap(px(7.))
            .child(
                link(("load", p), name, &self.theme)
                    .flex_none()
                    .on_click(cx.listener(move |this, _, _, cx| this.show_part(p, cx))),
            )
            .child(div().min_w_0().truncate().text_color(self.theme.ink3).child(about));
        cells(vec![
            (0., part.into_any_element()),
            (-62., value),
            (70., typed.into_any_element()),
        ])
        .h(px(26.))
        .into_any_element()
    }

    /// The first few of a list, those the user has to do with, and a way to see the rest.
    pub(super) fn first_few<T: Copy>(
        &self,
        id: &'static str,
        list: Vec<T>,
        keep: impl Fn(T) -> bool,
        cx: &mut Context<Self>,
    ) -> (Vec<T>, Option<AnyElement>) {
        let (all, count) = (self.simulation.all.contains(id), list.len());
        let few = list.into_iter().enumerate();
        let few: Vec<T> = few.filter(|(i, v)| all || *i < FEW || keep(*v)).map(|v| v.1).collect();
        let more = (few.len() < count || (all && count > FEW)).then(|| {
            let words = if all {
                "Show fewer".to_owned()
            } else {
                format!("Show all {count}")
            };
            let link = link(id, words, &self.theme).on_click(cx.listener(move |this, _, _, cx| {
                let all = &mut this.simulation.all;
                if !all.remove(id) {
                    all.insert(id);
                }
                cx.notify();
            }));
            div().flex().mt(px(4.)).child(link).into_any_element()
        });
        (few, more)
    }

    fn near_part(&self, at: Point) -> String {
        let design = &self.design;
        let away = |p: &&usize| {
            let r = design.scene.item_bounds(Drawn::Footprint(**p as u32));
            // Inside a part comes first, and there the one whose middle is nearest.
            let edge = Point::new(at.x.clamp(r.min.x, r.max.x), at.y.clamp(r.min.y, r.max.y));
            let middle = Point::new(r.min.x.midpoint(r.max.x), r.min.y.midpoint(r.max.y));
            (edge.distance(at) as i64, middle.distance(at) as i64)
        };
        let near = design.facts.part_list.iter().min_by_key(away);
        near.map_or(String::new(), |p| format!(" near {}", self.part_reference(*p)))
    }

    fn holes_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let vias = self.design.board.vias.iter();
        let odd = vias.filter(|v| ecad_sim::odd_hole(v)).count();
        if odd == 0 {
            return None;
        }
        let value = |this: &Self| {
            let size = this.simulation.setup.copper.unset_hole_mm;
            size.map_or(String::new(), |v| v.to_string())
        };
        let size = self.figure_field(Figure::Hole, "Size for unset holes", value, window, cx);
        let facts = vec![("Take as, mm".into(), size.w(px(76.)).into_any_element())];
        let about = format!("{odd} vias have no real hole size in the file.");
        let about = div()
            .mb(px(6.))
            .text_color(self.theme.ink2)
            .child(about)
            .into_any_element();
        let body = vec![about, pairs(&self.theme, facts)];
        Some(self.section("Unset holes", "", body, window, cx))
    }

    /// How it was worked out, what was taken for granted and what was left out.
    fn method_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let a = self.simulation.answer(self.result_kind)?;
        let r = &a.results;
        let error = match self.result_kind {
            ResultKind::Heat => r.heat.as_ref()?.error,
            _ => r.power.as_ref()?.error,
        };
        let time = if r.seconds < 1. {
            format!("{:.0} ms", r.seconds * 1e3)
        } else {
            format!("{:.1} s", r.seconds)
        };
        let mut body = vec![pairs(
            &self.theme,
            vec![
                row("Squares", r.squares.to_string()),
                row("Time", time),
                row("Error", format!("About {}% from the squares", figure_of(error * 100.))),
            ],
        )];
        let words = r.assumptions.iter().chain(&r.left_out);
        body.extend(words.map(|w| {
            div()
                .mt(px(6.))
                .text_color(self.theme.ink2)
                .child(text(w.clone()))
                .into_any_element()
        }));
        let note = self.simulation.step.map_or("", |_| "Improving…");
        Some(self.section("Method", note, body, window, cx))
    }

    pub(super) fn full_net_name(&self, net: NetId) -> String {
        let n = self.design.board.nets.get(net.0 as usize);
        n.map_or(String::new(), |n| n.name.to_string())
    }

    pub(super) fn part_reference(&self, part: usize) -> String {
        let footprint = self.design.board.footprints.get(part);
        footprint.map_or(String::new(), |f| f.reference().to_owned())
    }
}

/// The title of a column.
fn grey(text: &'static str, theme: &Theme) -> AnyElement {
    div().text_color(theme.ink3).child(text).into_any_element()
}

/// A line under a list that says what can be done with it.
fn remark(text: &'static str, theme: &Theme) -> AnyElement {
    div().mt(px(6.)).text_color(theme.ink3).child(text).into_any_element()
}
