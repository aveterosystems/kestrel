//! The back drills of the selected vias, or of the plated holes of the selected part, and whether the pads of a part are
//! test points. Each side has the last layer its drill takes, how wide it is, and the most barrel it can leave.

use ecad_edit::{Command, Item, Setting, is_plated_hole};
use ecad_model::{BackDrill, LayerId, MM, Machining, Nm, PadUse};
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::cover::same;
use crate::{
    editing::boxes::Figure,
    overlays::{MenuLine, OverlayContent},
    widgets::rows::{pairs, row},
    widgets::{chooser, mixed_tick, opens},
    workspace::Workspace,
};

const SIDES: [&str; 2] = ["Drill back from top", "Drill back from bottom"];
const WIDTHS: [Figure; 2] = [Figure::BackDrillTop, Figure::BackDrillBottom];

/// How much wider than its hole a new back drill is, as makers usually ask for.
const MARGIN: Nm = MM / 5;

/// A hole that can be back drilled: what is done to it, and how wide it is drilled at first.
struct Hole {
    machining: Machining,
    drill: Nm,
}

impl Workspace {
    /// The section for the vias among what is selected. Nothing when there are none.
    pub(super) fn via_back_drills(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let holes = self.chosen_holes(|item| matches!(item, Item::Via(_)));
        if holes.is_empty() {
            return None;
        }
        let body = self.back_drill_rows(&holes, window, cx);
        Some(self.section("Back drilling", self.unit().name(), body, window, cx))
    }

    /// What machines are told about parts: whether they are in the position files and, for a `part` of the board,
    /// whether its pads are test points and the back drills of its plated holes if it has any.
    pub(super) fn part_fabrication(
        &mut self,
        part: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let mut body: Vec<_> = self.position_tick(cx).into_iter().collect();
        let mut note = "";
        if let Some(part) = part {
            body.push(self.test_point_tick(part, cx));
            let holes = self.chosen_holes(|item| matches!(item, Item::Footprint(_)));
            if !holes.is_empty() {
                note = self.unit().name();
                body.extend(self.back_drill_rows(&holes, window, cx));
            }
        }
        (!body.is_empty()).then(|| self.section("Fabrication", note, body, window, cx))
    }

    fn test_point_tick(&self, part: usize, cx: &mut Context<Self>) -> AnyElement {
        let pads = self
            .design
            .board
            .footprints
            .get(part)
            .map(|f| f.pads.clone())
            .unwrap_or_default();
        let marked = pads.iter().filter(|pad| !pad.number.is_empty());
        let on = marked.clone().any(|pad| pad.used_as == PadUse::TestPoint);
        let all = marked.clone().all(|pad| pad.used_as == PadUse::TestPoint);
        let state = if on && !all { None } else { Some(on) };
        let tick =
            mixed_tick("testpoint", "Test point", state, &self.theme).on_click(cx.listener(move |this, _, _, cx| {
                let command = Command::Set {
                    items: this.selection.things(),
                    to: Setting::TestPoint(!all),
                };
                this.edit(&command, cx);
            }));
        div().flex().mb(px(4.)).child(tick).into_any_element()
    }

    fn back_drill_rows(&mut self, holes: &[Hole], window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![];
        let mut stubs = vec![];
        for side in 0..2 {
            let ends = same(
                holes
                    .iter()
                    .map(|hole| hole.machining.back_drills[side].map(|d| d.span.1)),
            );
            let chooser = self.end_chooser(side, ends, holes, cx).flex_1().min_w_0();
            let is_drilled = holes.iter().any(|hole| hole.machining.back_drills[side].is_some());
            let width = is_drilled.then(|| self.figure_boxes(&[WIDTHS[side]], window, cx).flex_1().min_w_0());
            out.push(
                div()
                    .flex()
                    .gap(px(6.))
                    .mb(px(6.))
                    .child(chooser)
                    .children(width)
                    .into_any_element(),
            );
            let drill = same(holes.iter().map(|hole| hole.machining.back_drills[side])).flatten();
            if let Some(stub) = drill.and_then(|drill| self.design.board.stub_left(&drill)) {
                stubs.push(row(
                    ["Top stub", "Bottom stub"][side].to_string(),
                    self.unit().full(stub as f64, 3),
                ));
            }
        }
        if !stubs.is_empty() {
            out.push(pairs(&self.theme, stubs));
        }
        out
    }

    /// The last layer the drill from one side takes, or none, to choose another. `None` when the holes differ.
    fn end_chooser(&self, side: usize, end: Option<Option<LayerId>>, holes: &[Hole], cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let name = match end {
            None => "Mixed",
            Some(None) => "None",
            Some(Some(layer)) => self.design.layer_name(layer),
        };
        let id = ["backdrilltop", "backdrillbottom"][side];
        let button = chooser(id, SIDES[side], name.to_owned(), theme)
            .debug_selector(move || id.into())
            .w_full()
            .h(px(27.))
            .px(px(9.))
            .rounded(px(7.))
            .border_1()
            .border_color(theme.line)
            .bg(theme.field);
        // A new drill is as wide as one the holes have, or a little wider than the first hole.
        let width = holes
            .iter()
            .find_map(|hole| hole.machining.back_drills[side].map(|d| d.width));
        let width = width.unwrap_or(holes.first().map_or(0, |hole| hole.drill) + MARGIN);
        let label = div()
            .text_size(px(12.))
            .text_color(theme.ink3)
            .mb(px(1.))
            .child(SIDES[side]);
        div().child(label).child(opens(button, cx, move |this, at, window, cx| {
            let list = this.end_lines(side, end, width);
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        }))
    }

    /// None, then every copper layer but the outer ones.
    fn end_lines(&self, side: usize, end: Option<Option<LayerId>>, width: Nm) -> Vec<Option<MenuLine>> {
        let copper = &self.design.facts.copper;
        let (Some(&top), Some(&bottom)) = (copper.first(), copper.last()) else {
            return vec![];
        };
        let outer = [top, bottom][side];
        let line = |name: String, to: Option<BackDrill>| {
            let line = MenuLine::new(name, move |this: &mut Workspace, _, cx| {
                let command = Command::Set {
                    items: this.selection.things(),
                    to: Setting::BackDrill(side, to),
                };
                this.edit(&command, cx);
            });
            Some(line.on(end == Some(to.map(|d| d.span.1))))
        };
        let inner = copper.iter().filter(|&&layer| layer != top && layer != bottom);
        let layers = inner.map(|&layer| {
            let drill = BackDrill {
                width,
                span: (outer, layer),
            };
            line(self.design.layer_name(layer).to_owned(), Some(drill))
        });
        [line("None".into(), None), None].into_iter().chain(layers).collect()
    }

    /// The vias, or the plated holes of parts, among what is selected that `wanted` accepts. A part counts once, by its
    /// first plated hole.
    fn chosen_holes(&self, wanted: fn(Item) -> bool) -> Vec<Hole> {
        let board = &self.design.board;
        let hole = |item: Item| match item {
            Item::Via(n) => board.vias.get(n as usize).map(|via| Hole {
                machining: via.machining.as_deref().copied().unwrap_or_default(),
                drill: via.drill,
            }),
            Item::Footprint(n) => {
                let pad = board
                    .footprints
                    .get(n as usize)?
                    .pads
                    .iter()
                    .find(|pad| is_plated_hole(pad))?;
                Some(Hole {
                    machining: pad.machining.as_deref().copied().unwrap_or_default(),
                    drill: pad.drill.map_or(0, |(w, h)| w.min(h)),
                })
            }
            _ => None,
        };
        self.selection
            .things()
            .into_iter()
            .filter(|&item| wanted(item))
            .filter_map(hole)
            .collect()
    }
}
