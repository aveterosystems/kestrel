//! The properties panel: what is selected, or the board itself when nothing is.
//!
//! - `copper`: the boxes for the width, layer and size of tracks, vias and drawings
//! - `cover`: what closes the holes of the selected vias; `drilling`: their back drills, and those of a part's holes
//! - `area`: a copper area and how it is filled; `rule_area`: a rule area and what it keeps out
//! - `board`, `sheet`: a design with nothing selected; `part`, `net`, `drawn`, `many`: what is selected
//! - `model_3d`: a part's 3D model, its own or Kestrel's, and how it fits
//! - `fields`: what symbols and child sheets say, to be changed there; `labels`: the same for labels and texts
//! - `lettering`: texts on the board, and whether drawings are filled
//! - `head_buttons`: the buttons under the heading, those that do not fit under "…"
//! - `naming`: the reference and value of a part on the board
//! - `variant`: the variant chosen: how a part differs in it, and its name

mod area;
mod board;
mod copper;
mod cover;
mod drawn;
mod drilling;
mod fields;
mod head_buttons;
mod labels;
mod lettering;
mod many;
mod model_3d;
mod naming;
mod net;
mod part;
mod rule_area;
mod sheet;
mod variant;

pub(crate) use head_buttons::SharedHeadingFit;

use ecad_model::{NetId, Side};
use ecad_nets::Item as Drawn;
use gpui::{
    AnyElement, Context, Div, ElementId, FontWeight, IntoElement, ParentElement, SharedString, Stateful, Styled,
    Window, div, prelude::*, px, relative,
};

use crate::{
    design::names::footprint_name,
    panels::section::scroller,
    widgets::rows::{cells, text},
    widgets::{button, link, marked, swatch, tip},
    workspace::{Selection, View, Workspace},
};

impl Workspace {
    pub(super) fn properties_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.settled(window, cx);
        let built = self.assembly_properties(window, cx);
        let routing = self.routing_properties(window, cx);
        let drawing = self.outline_properties(window, cx);
        let list = match (&self.selection, self.view) {
            _ if self.in_footprint() => self.footprint_properties(window, cx),
            _ if self.in_symbol() => self.symbol_properties(window, cx),
            _ if built.is_some() => built.unwrap_or_default(),
            _ if routing.is_some() => routing.unwrap_or_default(),
            _ if drawing.is_some() => drawing.unwrap_or_default(),
            _ if self.is_group() => self.many_properties(window, cx),
            (Selection::Nothing, view) => match self.finding_properties(window, cx) {
                Some(list) => list,
                None => {
                    let mut list = match view {
                        View::Schematic => self.sheet_properties(window, cx),
                        _ => self.board_properties(window, cx),
                    };
                    list.extend(self.variant_about(window, cx));
                    list
                }
            },
            (Selection::Parts(l), _) if l.len() == 1 => self.part_properties(l[0], window, cx),
            (Selection::Parts(l) | Selection::Tracks(l) | Selection::Vias(l), _) if l.len() > 1 => {
                self.many_properties(window, cx)
            }
            (Selection::Things(l), _) => match (self.only_area(l), self.only_rule_area(l)) {
                (Some(n), _) => self.area_properties(n, window, cx),
                (_, Some(n)) => self.rule_area_properties(n, window, cx),
                _ => self.many_properties(window, cx),
            },
            (Selection::Drawn(l), _) => {
                let (parts, net) = (self.selected_parts(), self.selected_net());
                match (&l[..], &parts[..], net) {
                    ([(_, Drawn::Symbol(_))], [part], _) => self.part_properties(*part, window, cx),
                    ([(_, Drawn::Wire(_) | Drawn::Junction(_))], _, Some(net)) => self.net_properties(net, window, cx),
                    ([one], ..) => self.drawn_properties(*one, window, cx),
                    _ => self.many_drawn_properties(window, cx),
                }
            }
            _ => match self.selected_net() {
                Some(n) => self.net_properties(n, window, cx),
                None => self.board_properties(window, cx),
            },
        };
        let scroll = self.scroll("props");
        let body = div()
            .relative()
            .flex()
            .flex_col()
            .pb(px(10.))
            .top(px(4. * (1. - p)))
            .opacity(0.25 + 0.75 * p)
            .children(list);
        scroller("props", &scroll, body).into_any_element()
    }

    /// The name of the thing, a line about it, and what can be done with it.
    pub(crate) fn heading(
        &self,
        title: impl Into<SharedString>,
        about: impl Into<SharedString>,
        buttons: Vec<Stateful<Div>>,
    ) -> AnyElement {
        let about = about.into();
        let about = div().when(!about.is_empty(), |s| {
            s.mt(px(1.)).text_color(self.theme.ink2).child(marked(about))
        });
        self.heading_about(title, about, buttons)
    }

    /// The same with a line in a colour of its own.
    fn heading_about(&self, title: impl Into<SharedString>, about: Div, buttons: Vec<Stateful<Div>>) -> AnyElement {
        let title = title.into();
        let has_buttons = !buttons.is_empty();
        let (buttons, measure) = self.head_buttons(&title, buttons);
        div()
            .when(has_buttons, |s| s.on_children_prepainted(measure))
            .px(px(14.))
            .pt(px(2.))
            .pb(px(10.))
            .child(
                div()
                    .text_size(px(18.))
                    .line_height(relative(1.25))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(marked(title)),
            )
            .child(about)
            .when(has_buttons, |s| s.child(buttons))
            .into_any_element()
    }

    /// A button that runs a command, grey while there is nothing behind it.
    pub(crate) fn command_button(&self, id: &'static str, name: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        let ready = self.is_available(id);
        let about = self.about_command(id, name);
        button(id, name, &self.theme)
            .when(!ready, |s| s.aria_description("Not available"))
            .when(!ready, |s| s.opacity(0.5))
            .tooltip(tip(&self.theme, about, self.keys.text(id)))
            .on_click(cx.listener(move |this, _, window, cx| this.run(id, window, cx)))
    }

    fn net_link(&self, id: impl Into<ElementId>, net: NetId, cx: &mut Context<Self>) -> AnyElement {
        if net == NetId::NONE || !self.design.facts.net_list.contains(&net) {
            return div()
                .text_color(self.theme.ink3)
                .child("Not connected")
                .into_any_element();
        }
        link(id, self.design.net_marked(net), &self.theme)
            .flex_initial()
            .min_w_0()
            .truncate()
            .on_click(cx.listener(move |this, _, _, cx| this.select(Selection::Net(net), false, cx)))
            .into_any_element()
    }

    fn layer_bars(&self, by: &[(f64, usize)]) -> AnyElement {
        let design = &self.design;
        let unit = self.unit();
        let most = by.iter().map(|b| b.0).fold(1., f64::max);
        div()
            .children(by.iter().enumerate().filter(|(_, b)| b.1 > 0).map(|(i, (long, n))| {
                let colour = self.layer_colour(i);
                let name = div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(swatch(colour))
                    .child(design.layer_name(design.facts.copper[i]).to_owned());
                let bar = div()
                    .h(px(6.))
                    .min_w(px(4.))
                    .rounded(px(3.))
                    .w(relative((long / most) as f32))
                    .bg(colour);
                cells(vec![
                    (66., name.into_any_element()),
                    (0., bar.into_any_element()),
                    (-42., text(n.to_string())),
                    (-66., text(unit.show(*long, 2))),
                ])
            }))
            .into_any_element()
    }

    /// Rows that reach the edges of the panel, as a list does.
    pub(crate) fn wide_rows(rows: Vec<Stateful<Div>>) -> AnyElement {
        div().mx(px(-9.)).children(rows).into_any_element()
    }

    /// A link that runs a command.
    fn command_link(&self, id: &'static str, name: &'static str, cx: &mut Context<Self>) -> AnyElement {
        div()
            .mt(px(2.))
            .mb(px(6.))
            .flex()
            .child(
                link(id, name, &self.theme).on_click(cx.listener(move |this, _, window, cx| this.run(id, window, cx))),
            )
            .into_any_element()
    }

    /// Says so when a list has been cut short.
    fn cut_short_note(&self, n: usize) -> Option<AnyElement> {
        (n > SOME).then(|| {
            div()
                .mt(px(6.))
                .text_color(self.theme.ink3)
                .child(format!("And {} more, listed in the tables.", n - SOME))
                .into_any_element()
        })
    }

    fn part_side(&self, i: usize) -> &'static str {
        if self.design.board.footprints[i].side == Side::Bottom {
            "Bottom"
        } else {
            "Top"
        }
    }

    fn part_footprint(&self, i: usize) -> &str {
        footprint_name(&self.design.board.footprints[i].library)
    }
}

/// How many of a long list the panel shows. The tables hold the rest.
const SOME: usize = 60;
