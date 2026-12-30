//! The sections of the panel where the next track, via, pair or bends are given their size and layers. They are there
//! before the first click as well as while something is on its way.

use ecad_model::{LayerId, Nm};
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::{choices::name, choosers::lines, shading::CLEARANCES};
use crate::{editing::boxes::Figure, fanout::span_name, overlays::MenuLine, widgets::link, workspace::Workspace};

/// How many sizes that are in use a list offers.
const OFFERED: usize = 6;
const BY_RULES: &str = "From rules";

impl Workspace {
    /// The width and layer of a track, or the width, gap and layer of a pair, with `figures` under them.
    pub(super) fn track_section(
        &mut self,
        figures: Option<AnyElement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (is_pair, is_bus) = (self.tool == "pair", self.tool == "multi");
        let under_way = figures.is_some();
        let mut body = vec![];
        if is_pair || is_bus {
            let boxes = self.figure_boxes(&[Figure::NextWidth, Figure::NextGap], window, cx);
            body.push(boxes.into_any_element());
            let chosen = if is_pair {
                self.routing.chosen.pair
            } else {
                self.routing.chosen.bus
            };
            if chosen != (None, None) {
                let back = link("pairrules", BY_RULES, &self.theme);
                let back = back.on_click(cx.listener(move |this, _, _, cx| match is_pair {
                    true => this.choose_pair(None, None, cx),
                    false => this.choose_bus(None, None, cx),
                }));
                body.push(div().flex().mt(px(4.)).child(back).into_any_element());
            }
        } else {
            let list = self.choice_box("width", "Widths", self.name_of_width(), cx, Self::width_lines);
            body.push(self.beside(&[Figure::NextWidth], list, window, cx));
        }
        let pick = |this: &mut Self, layer: LayerId, cx: &mut Context<Self>| this.go_to_layer(layer, cx);
        body.push(self.layer_chooser("laylayer", Some(self.layer_to_lay_on()), true, cx, pick));
        body.push(self.clearance_box(cx));
        body.extend(figures);
        let title = match (is_pair, under_way) {
            _ if is_bus => "Tracks",
            (true, false) => "Pair",
            (true, true) => "This pair",
            (false, false) => "Track",
            (false, true) => "This track",
        };
        self.section(title, self.unit().name(), body, window, cx)
    }

    /// Where the clearance shows while tracks are laid.
    fn clearance_box(&self, cx: &mut Context<Self>) -> AnyElement {
        let now = name(&CLEARANCES, self.settings.routing.clearance.shown);
        let list = self.choice_box("clearances", "Show clearance", now, cx, |this| {
            let now = this.settings.routing.clearance.shown;
            lines(CLEARANCES, now, |choices, shown| choices.clearance.shown = shown)
        });
        div().flex().mt(px(6.)).child(list).into_any_element()
    }

    /// The size and hole of vias, and for one placed alone the layers it joins.
    pub(super) fn via_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let is_alone = self.tool == "via";
        let boxes = self.figure_boxes(&[Figure::NextVia, Figure::NextHole], window, cx);
        let mut body = vec![boxes.into_any_element()];
        let now = self.name_of_via();
        let mut lists = div().flex().gap(px(6.)).mt(px(6.)).child(self.choice_box(
            "viasizes",
            "Sizes",
            now,
            cx,
            Self::via_size_lines,
        ));
        if is_alone && self.why_one_kind_of_via().is_none() {
            let span = self.name_of_next_span();
            lists = lists.child(self.choice_box("viakind", "Joins", span, cx, Self::span_lines));
        }
        body.push(lists.into_any_element());
        if let Some(Ok(placed)) = self.routing.via.as_ref().filter(|_| is_alone)
            && let Some(chosen) = self.routing.chosen.via
            && chosen != (placed.via.size, placed.via.drill)
        {
            let is = self.via_in_words((placed.via.size, placed.via.drill));
            let note = format!("The rules set it to {is} here.");
            body.push(
                div()
                    .mt(px(6.))
                    .text_color(self.theme.warn)
                    .child(note)
                    .into_any_element(),
            );
        }
        let title = if is_alone { "Size" } else { "Vias" };
        self.section(title, self.unit().name(), body, window, cx)
    }

    /// How high the bends of tuning may be, and how far apart.
    pub(super) fn bend_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let boxes = self.figure_boxes(&[Figure::BendHeight, Figure::BendSpacing], window, cx);
        self.section("Bends", self.unit().name(), vec![boxes.into_any_element()], window, cx)
    }

    /// Boxes with a list of usual sizes on their right.
    fn beside(&mut self, figures: &[Figure], list: Div, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let boxes = self.figure_boxes(figures, window, cx).flex_1().min_w_0();
        div().flex().gap(px(6.)).child(boxes).child(list).into_any_element()
    }

    /// Goes to the first box of the tool in hand.
    pub(super) fn type_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let figure = match self.tool {
            "via" => Figure::NextVia,
            "testpoint" => Figure::TestPointSize,
            "tune" => Figure::BendHeight,
            _ => Figure::NextWidth,
        };
        // The panel may only come on show now, and a box can be gone to once it has been made.
        let _ = self.figure_boxes(&[figure], window, cx);
        self.focus_figure(figure, window, cx);
    }

    fn layer_to_lay_on(&self) -> LayerId {
        self.routing.layer_to_come().unwrap_or(self.active_layer())
    }

    fn name_of_width(&self) -> &'static str {
        let Some(track) = self.routing.track() else {
            return if self.routing.chosen.width.is_some() {
                "Chosen"
            } else {
                BY_RULES
            };
        };
        let (widths, width) = (track.route.widths(), track.route.width());
        match width {
            _ if width == widths.usual => BY_RULES,
            _ if width == widths.least => "Narrowest",
            _ if Some(width) == widths.most => "Widest",
            _ => "Chosen",
        }
    }

    /// What the rules prefer and allow, and the widths this net or else the board has already.
    fn width_lines(&self) -> Vec<MenuLine> {
        let track = self.routing.track();
        let now = self.laying_figure(Figure::NextWidth).map(|width| width as Nm);
        let is_chosen = match track {
            Some(track) => track.route.width() != track.route.widths().usual,
            None => self.routing.chosen.width.is_some(),
        };
        let mut all: Vec<(&str, Nm)> = vec![];
        match track {
            Some(track) => {
                let (widths, facts) = (track.route.widths(), self.design.net(track.route.net()));
                all.push(("Narrowest", widths.least));
                all.extend(widths.most.map(|most| ("Widest", most)));
                if facts.tracks > 0 {
                    all.extend([("On this net", facts.width.0), ("On this net", facts.width.1)]);
                }
            }
            None => all.extend(
                self.sizes_in_use()
                    .1
                    .into_iter()
                    .take(OFFERED)
                    .map(|w| ("On this board", w)),
            ),
        }
        let mut known = vec![];
        all.retain(|(_, width)| *width > 1 && !known.contains(width) && (known.push(*width), true).1);
        let rules = MenuLine::new(BY_RULES, |this: &mut Self, _, cx| this.set_track_width(None, cx));
        let line = |(name, width): (&str, Nm)| {
            let name = format!("{name}, {}", self.unit().full(width as f64, 3));
            MenuLine::new(name, move |this: &mut Self, _, cx| {
                this.set_track_width(Some(width), cx)
            })
            .on(is_chosen && now == Some(width))
        };
        std::iter::once(rules.on(!is_chosen))
            .chain(all.into_iter().map(line))
            .collect()
    }

    fn via_in_words(&self, (size, hole): (Nm, Nm)) -> String {
        let unit = self.unit();
        format!("{} / {}", unit.show(size as f64, 3), unit.full(hole as f64, 3))
    }

    fn name_of_via(&self) -> &'static str {
        if self.routing.chosen.via.is_some() {
            "Chosen"
        } else {
            BY_RULES
        }
    }

    fn via_size_lines(&self) -> Vec<MenuLine> {
        let chosen = self.routing.chosen.via;
        let rules = MenuLine::new(BY_RULES, |this: &mut Self, _, cx| this.choose_via(None, cx));
        let used = self.sizes_in_use().0.into_iter().take(OFFERED).map(|via| {
            let name = format!("On this board, {}", self.via_in_words(via));
            MenuLine::new(name, move |this: &mut Self, _, cx| this.choose_via(Some(via), cx)).on(chosen == Some(via))
        });
        std::iter::once(rules.on(chosen.is_none())).chain(used).collect()
    }

    pub(super) fn name_of_next_span(&self) -> String {
        self.span_to_come()
            .map_or(String::new(), |(span, _)| span_name(&self.design.board, &span))
    }

    /// The layers that a via placed alone can join.
    pub(super) fn span_lines(&self) -> Vec<MenuLine> {
        let now = self.span_to_come().map(|(span, _)| span);
        let line = |span| {
            let name = span_name(&self.design.board, &span);
            MenuLine::new(name, move |this: &mut Self, _, cx| this.choose_span(span, cx)).on(now == Some(span))
        };
        self.spans_to_choose().into_iter().map(line).collect()
    }
}
