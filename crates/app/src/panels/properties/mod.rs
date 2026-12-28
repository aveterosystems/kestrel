//! The properties panel: what is selected, or the board itself when nothing is.
//!
//! - `track`: one track or via; `limits`: what the rules allow beneath the box for a size; `current`: what it can carry
//!   and has to; `layer`: the row for the layer of tracks, drawings and texts
//! - `cover`: what closes the holes of the selected vias; `drilling`: their back drills, and those of a part's holes
//! - `area`: a copper area and how it is filled; `rule_area`: a rule area and what it keeps out, with the switches
//!   of both in `area_switches`; `keeps_clear`: what is in rule areas, also those that parts bring
//! - `board`, `sheet`: a design with nothing selected, and `standing`: how its checks stand
//! - `part`, `net`, `drawn`, `many`: what is selected; `several`: parts alone, several of them
//! - `partners`: the nets that go with one: the other half of a pair, and those through parts in series
//! - `symbol`: the heading of a symbol, and one that the board does not have yet
//! - `model_3d`: a part's 3D model, its own or Kestrel's, and how it fits
//! - `fields`: what symbols and child sheets say, to be changed there; `field_end`: showing and removing a field;
//!   `differing`: what several say where they do not agree; `footprint`: the row for the footprint; `adding`: empty
//!   fields and new ones; `labels`: the same for labels and texts
//! - `included`: whether a part is on the board, in the parts list and assembled; `pins`: its pins and where they lead
//! - `lettering`: texts on the board, and whether drawings are filled
//! - `heading`: the top of it: a picture, the name, a line about it and the buttons
//! - `heat`: how warm a part gets against the limit
//! - `naming`: the reference and value of a part on the board; `net_name`: a name for a net that has none
//! - `variant`: the variant chosen: how a part differs in it, and its name

mod adding;
mod area;
mod area_switches;
mod board;
mod cover;
mod current;
mod differing;
mod drawn;
mod drilling;
mod field_end;
mod fields;
mod footprint;
mod heading;
mod heat;
mod included;
mod keeps_clear;
mod labels;
mod layer;
mod lettering;
mod limits;
mod many;
mod model_3d;
mod naming;
mod net;
mod net_name;
mod part;
mod partners;
mod pins;
mod rule_area;
mod several;
mod sheet;
mod standing;
mod symbol;
mod track;
mod variant;

pub(crate) use area::JOINS;
use ecad_model::NetId;
use ecad_nets::Item as Drawn;
use gpui::{
    AnyElement, Context, Div, ElementId, IntoElement, ParentElement, Stateful, Styled, Window, div, prelude::*, px,
    relative,
};
pub(crate) use keeps_clear::Kept;

use crate::{
    panels::section::scroller,
    widgets::rows::{cells, text},
    widgets::{button, link, swatch, tip},
    workspace::{Selection, Workspace},
};

impl Workspace {
    pub(super) fn properties_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.settled(window, cx);
        let built = self.assembly_properties(window, cx);
        let routing = self.routing_properties(window, cx);
        let drawing = (self.outline_properties(window, cx))
            .or_else(|| self.next_text_properties(window, cx))
            .or_else(|| self.next_picture_properties(window, cx))
            .or_else(|| self.next_table_properties(window, cx));
        let dimension = self.dimension_properties(window, cx);
        let list = match (&self.selection, self.view) {
            _ if self.in_footprint() => self.footprint_properties(window, cx),
            _ if self.in_symbol() => self.symbol_properties(window, cx),
            _ if built.is_some() => built.unwrap_or_default(),
            _ if routing.is_some() => routing.unwrap_or_default(),
            _ if drawing.is_some() => drawing.unwrap_or_default(),
            _ if self.is_group() => self.many_properties(window, cx),
            _ if dimension.is_some() => dimension.unwrap_or_default(),
            (Selection::Nothing, _) => match self.finding_properties(window, cx) {
                Some(list) => list,
                None => {
                    let mut list = if self.sheet_active() {
                        self.sheet_properties(window, cx)
                    } else {
                        self.board_properties(window, cx)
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
                let is_one = self.selected_wire().is_some() || self.selected_drawing().is_some();
                match (if is_one { &l[..1] } else { &l[..] }, &parts[..], net) {
                    ([(_, Drawn::Symbol(_))], [part], _) => self.part_properties(*part, window, cx),
                    ([(_, Drawn::Wire(_) | Drawn::Junction(_))], _, Some(net)) => {
                        self.net_with_partners(net, window, cx)
                    }
                    ([one], ..) => self.drawn_properties(*one, window, cx),
                    _ => self.many_drawn_properties(window, cx),
                }
            }
            _ => match (self.piece_properties(window, cx), self.selected_net()) {
                (Some(list), _) => list,
                (_, Some(n)) => self.net_with_partners(n, window, cx),
                _ => self.board_properties(window, cx),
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
    pub(crate) fn command_link(&self, id: &'static str, name: &'static str, cx: &mut Context<Self>) -> AnyElement {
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
}

/// How many of a long list the panel shows. The tables hold the rest.
const SOME: usize = 60;
