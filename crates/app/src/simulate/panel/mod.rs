//! The results in the panels at the side. This file holds what every kind of result shares.
//!
//! - `analysis`: the Simulation panel, with the choice of what to simulate
//! - `heading`: the result in one figure, at the top
//! - `verdict`: whether the board passes, for a board with nothing selected
//! - `power`: voltage drop and current density
//! - `heat`: temperatures; `chips`: what data sheets say of the parts; `surroundings`: the air
//! - `heatsinks`: what stands on the parts; `cables`: what leaves the board by wire
//! - `readings`: what was measured on the real board
//! - `ground`: how whole the ground is, and what cuts it
//! - `copper`: how thick the outer copper counts
//! - `loops`: the inductance of switching loops
//! - `emissions`: what the board radiates against the limit; `emissions_source`: the source on show and the method;
//!   `emissions_air`: its field near the board and which way it radiates
//! - `network`: decoupling, the impedance a load sees into its supply; `network_chart`: that against frequency;
//!   `network_capacitors`: what each capacitor does there
//! - `board_signals`: what signals lose where they change layer, and the list of them all
//! - `speed`: how fast one signal is; `protocols`: what each net class carries, and the user's own protocols
//! - `in_properties`: the protocol and the impedance of a net, in the properties of that net
//! - `signal_heading`: the impedance of a line in one figure
//! - `signals`: a line's target, its length, delay and loss, and its crosstalk
//! - `aggressors`: the nets that the crosstalk check finds coupling into a line, on any layer
//! - `edge`: an edge along the track, `edge_chart`: its voltage against time, and `edge_ends`: what is at its ends;
//!   `edge_models`: IBIS models on its pins, the receivers' thresholds and the resistor at the driver
//! - `places`: the worst places of a line, and the rows of the list of signals
//! - `cross_section`: the cut across a line, drawn to scale; `as_made`: the same line over boards as made
//! - `width`: the width that gives an impedance; `width_chart`: impedance against width

mod aggressors;
mod analysis;
mod as_made;
mod board_signals;
mod cables;
mod chips;
mod copper;
mod cross_section;
mod edge;
mod edge_chart;
mod edge_ends;
mod edge_models;
mod emissions;
mod emissions_air;
mod emissions_source;
mod ground;
mod heading;
mod heat;
mod heatsinks;
mod in_properties;
mod loops;
mod network;
mod network_capacitors;
mod network_chart;
mod places;
mod power;
mod protocols;
mod readings;
mod signal_heading;
mod signals;
mod speed;
mod surroundings;
mod verdict;
mod width;
mod width_chart;

use ecad_model::{LayerId, NetId, Point, Side};
use ecad_render::Item as Drawn;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use crate::{
    simulate::{Figure, ResultKind, USUAL_LIMIT, fields::figure_of, trial::smallest_hole},
    theme::Theme,
    widgets::link,
    widgets::rows::{cells, pairs, row, text},
    workspace::Workspace,
};

/// How many problems the panel lists.
const SOME: usize = 60;

/// How much of a list it shows before the user asks for all.
pub(super) const FEW: usize = 8;

impl Workspace {
    pub(crate) fn results_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if !self.design.has_board {
            return vec![self.heading("No board", "No board in this design.", vec![])];
        }
        let mut out = vec![self.results_heading(cx)];
        let theme = self.theme.clone();
        if self.file.is_some() && self.design.setup_file.is_none() {
            let why = "Couldn't read this project's simulation setup. The file wasn't changed, and changes here \
                won't be saved.";
            out.push(div().mb(px(12.)).text_color(theme.err).child(why).into_any_element());
        }
        let problems = match self.result_kind {
            ResultKind::Loops => self.simulation.loops.problems(),
            ResultKind::Network => self.simulation.network.problems(),
            ResultKind::Emissions => self.simulation.emitters.problems(),
            _ => &self.simulation.problems,
        };
        let problems = problems.iter().take(SOME).enumerate();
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
            out.push(self.section("To fix", "", problems, window, cx));
        }
        if self.result_kind == ResultKind::Signals {
            out.extend(self.signal_sections(window, cx));
            return out;
        }
        if self.result_kind == ResultKind::Ground {
            out.extend(self.ground_sections(window, cx));
            return out;
        }
        if self.result_kind == ResultKind::Loops {
            out.extend(self.loop_sections(window, cx));
            return out;
        }
        if self.result_kind == ResultKind::Emissions {
            out.extend(self.emission_sections(window, cx));
            return out;
        }
        if self.result_kind == ResultKind::Network {
            out.extend(self.network_sections(window, cx));
            return out;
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

    /// The part at a place, on its own side of the board if it is on an outer layer.
    pub(super) fn near_part(&self, at: Point, layer: Option<LayerId>) -> String {
        let design = &self.design;
        let side = layer
            .and_then(|l| design.board.layers.get(l.0 as usize))
            .map(|l| l.side);
        let side = side.filter(|s| *s != Side::Inner);
        let away = |p: &&usize| {
            let r = Drawn::Footprint(**p as u32).bounds(&design.board);
            // Inside a part comes first, and there one on this side whose middle is nearest.
            let edge = Point::new(at.x.clamp(r.min.x, r.max.x), at.y.clamp(r.min.y, r.max.y));
            let middle = Point::new(r.min.x.midpoint(r.max.x), r.min.y.midpoint(r.max.y));
            let behind = side.is_some_and(|s| s != design.board.footprints[**p].side);
            (edge.distance(at) as i64, behind, middle.distance(at) as i64)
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
        let facts = vec![("Use, mm".into(), size.w(px(76.)).into_any_element())];
        let mut about = format!("{odd} vias have no hole size in the file.");
        let is_unset = self.simulation.setup.copper.unset_hole_mm.is_none();
        if let Some(size) = smallest_hole(&self.design).filter(|_| is_unset) {
            about += &format!(" Using {size} mm, the board's minimum.");
        }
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
        let mut facts = vec![
            row("Squares", r.squares.to_string()),
            row("Time", time),
            row("Error", format!("About {}%, mesh only", figure_of(error * 100.))),
        ];
        if self.result_kind == ResultKind::Heat && self.simulation.setup.board_limit_c.is_none() {
            facts.push(row("Board limit", format!("{USUAL_LIMIT} °C, our default")));
        }
        let mut body = vec![pairs(&self.theme, facts)];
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

    pub(crate) fn part_reference(&self, part: usize) -> String {
        let footprint = self.design.board.footprints.get(part);
        footprint.map_or(String::new(), |f| f.reference().to_owned())
    }
}

/// What a folded section holds: the names of a few parts, or how many there are.
fn names_of(parts: &[String]) -> String {
    match parts {
        [] => "None".to_owned(),
        [_] | [_, _] => parts.join(", "),
        _ => format!("{} parts", parts.len()),
    }
}

/// A line under a list that says what can be done with it.
fn remark(text: impl Into<SharedString>, theme: &Theme) -> AnyElement {
    div()
        .mt(px(6.))
        .text_color(theme.ink3)
        .child(text.into())
        .into_any_element()
}
