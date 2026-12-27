//! The properties of the dimension that is selected, and of the next one while the tool is in hand.

use ecad_dimension::{has_crossbar, measured};
use ecad_model::*;
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Window, div, prelude::*};

use super::{DIMENSION_WORDS, KINDS, Kind};
use crate::{
    editing::boxes::Figure,
    overlays::{MenuLine, OverlayContent},
    routing::name,
    widgets::{opens, row_chooser, rows::named, tick},
    workspace::{Selection, Workspace},
};

/// A dimension without a unit goes by that of the window whenever it is worked out anew. New ones have one.
const UNITS: [(Option<DimensionUnit>, &str); 4] = [
    (Some(DimensionUnit::Millimetres), "mm"),
    (Some(DimensionUnit::Mils), "mils"),
    (Some(DimensionUnit::Inches), "inches"),
    (None, "Automatic"),
];

const UNITS_SHOWN: [(UnitShown, &str); 3] = [
    (UnitShown::No, "Hidden"),
    (UnitShown::Plain, "Shown"),
    (UnitShown::InBrackets, "In brackets"),
];

const PRECISIONS: [(u8, &str); 6] = [
    (0, "0"),
    (1, "0.0"),
    (2, "0.00"),
    (3, "0.000"),
    (4, "0.0000"),
    (5, "0.00000"),
];

const TEXT_PLACES: [(TextPlace, &str); 3] = [
    (TextPlace::Outside, "Beside the line"),
    (TextPlace::Inline, "On the line"),
    (TextPlace::Free, "Custom"),
];

const FRAMES: [(TextBorder, &str); 3] = [
    (TextBorder::None, "None"),
    (TextBorder::Box, "Box"),
    (TextBorder::Circle, "Circle"),
];

impl Workspace {
    /// What the panel shows when all that is selected is one dimension.
    pub(crate) fn dimension_properties(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        if self.selection == Selection::Nothing {
            return None;
        }
        let shown = self.dimension_shown()?;
        let lock = if self.all_locked() { "Unlock" } else { "Lock" };
        let buttons = self.head_commands(&[("rotate", "Rotate"), ("lock", lock), ("delete", "Delete")], cx);
        let title = match Kind::of(shown.kind) {
            Kind::Leader => "Leader".to_owned(),
            Kind::Centre => "Centre mark".to_owned(),
            Kind::Radius => "Radius dimension".to_owned(),
            kind => format!("{} dimension", name(&KINDS, kind)),
        };
        let about = match shown.kind {
            DimensionKind::Leader { .. } | DimensionKind::Centre => String::new(),
            _ => self.unit().full(measured(&shown) as f64, 3),
        };
        let mut out = vec![self.heading(title, about, buttons)];
        out.extend(self.dimension_sections(&shown, window, cx));
        Some(out)
    }

    /// The same for the next one. Its layer has a section of its own.
    pub(crate) fn next_dimension_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let next = self.dimension_shown();
        next.map_or(vec![], |next| self.dimension_sections(&next, window, cx))
    }

    fn dimension_sections(
        &mut self,
        shown: &Dimension,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let value = self.dimension_value(shown, window, cx);
        let text = self.dimension_text(shown, window, cx);
        let lines = self.dimension_lines(shown, window, cx);
        let all = [("Value", value), ("Text", text), ("Lines", lines)];
        let some = all.into_iter().filter(|(_, rows)| !rows.is_empty());
        some.map(|(name, rows)| self.section(name, "", rows, window, cx))
            .collect()
    }

    /// What it says. A leader has its words only, and the mark of a centre says nothing.
    fn dimension_value(&mut self, shown: &Dimension, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let is_placed = self.selection != Selection::Nothing;
        let is_leader = matches!(shown.kind, DimensionKind::Leader { .. });
        if shown.kind == DimensionKind::Centre || is_leader && !is_placed {
            return vec![];
        }
        let shows = if is_leader { 1 } else { DIMENSION_WORDS.len() };
        let mut rows = vec![];
        if is_placed {
            for word in &DIMENSION_WORDS[..shows] {
                rows.push(self.dimension_word_row(word, shown, window, cx));
            }
        }
        if is_leader {
            return rows;
        }
        let value = &shown.value;
        let is_short = value.is_short;
        rows.extend([
            self.dimension_chooser(
                "Unit",
                &UNITS[..if is_placed { 4 } else { 3 }],
                value.unit,
                |d, unit| d.value.unit = unit,
                cx,
            ),
            self.dimension_chooser(
                "Show unit",
                &UNITS_SHOWN,
                value.unit_shown,
                |d, to| d.value.unit_shown = to,
                cx,
            ),
            self.dimension_chooser(
                "Precision",
                &PRECISIONS,
                value.precision,
                |d, to| d.value.precision = to,
                cx,
            ),
            self.dimension_tick("Trim trailing zeros", is_short, |d, to| d.value.is_short = to, cx),
        ]);
        rows
    }

    fn dimension_text(&mut self, shown: &Dimension, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if shown.text.is_none() {
            return vec![];
        }
        let is_placed = self.selection != Selection::Nothing;
        let mut rows = vec![];
        if let DimensionKind::Leader { frame } = shown.kind {
            let set = |d: &mut Dimension, frame| d.kind = DimensionKind::Leader { frame };
            rows.push(self.dimension_chooser("Frame", &FRAMES, frame, set, cx));
        }
        if has_crossbar(shown) {
            // The next one has not been put anywhere yet.
            let choices = &TEXT_PLACES[..if is_placed { 3 } else { 2 }];
            rows.push(self.dimension_chooser("Place", choices, shown.text_place, |d, to| d.text_place = to, cx));
        }
        if is_placed {
            rows.push(self.figure_row(Figure::TextHeight, window, cx));
            rows.push(self.figure_row(Figure::TextThickness, window, cx));
        }
        if !matches!(shown.kind, DimensionKind::Leader { .. }) {
            rows.push(self.dimension_tick("Align with the line", shown.is_aligned, align, cx));
        }
        rows
    }

    fn dimension_lines(&mut self, shown: &Dimension, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = vec![];
        if self.selection != Selection::Nothing {
            rows.push(self.layer_row(false, cx));
            rows.push(self.figure_row(Figure::Width, window, cx));
        }
        if shown.kind != DimensionKind::Centre {
            rows.push(self.figure_row(Figure::ArrowLength, window, cx));
        }
        if has_crossbar(shown) || matches!(shown.kind, DimensionKind::Leader { .. }) {
            rows.push(self.figure_row(Figure::ArrowGap, window, cx));
        }
        if has_crossbar(shown) {
            let is_inward = shown.style.is_inward;
            rows.push(self.dimension_tick("Arrows outside", is_inward, |d, to| d.style.is_inward = to, cx));
        }
        rows
    }

    /// A row that shows one property, and lists the others there are.
    fn dimension_chooser<T: Copy + PartialEq + 'static>(
        &self,
        title: &'static str,
        choices: &[(T, &'static str)],
        now: T,
        set: fn(&mut Dimension, T),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shown = Some(name(choices, now)).filter(|name| !name.is_empty());
        let button = row_chooser(title, title, shown.unwrap_or("Other"), &self.theme);
        let choices = choices.to_vec();
        let opened = opens(button, cx, move |this, at, window, cx| {
            let line = |&(one, name): &(T, &'static str)| {
                let line = MenuLine::new(name, move |this: &mut Self, _, cx| {
                    this.change_shown(|shown| set(shown, one), cx);
                });
                Some(line.on(one == now))
            };
            let list = choices.iter().map(line).collect();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        named(&self.theme, title, div().child(opened)).into_any_element()
    }

    fn dimension_tick(
        &self,
        title: &'static str,
        is_on: bool,
        set: fn(&mut Dimension, bool),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        tick(SharedString::from(title), title, is_on, &self.theme)
            .on_click(cx.listener(move |this, _, _, cx| this.change_shown(|shown| set(shown, !is_on), cx)))
            .into_any_element()
    }
}

/// Turns the text with the line, or back to be level.
fn align(dimension: &mut Dimension, is_aligned: bool) {
    dimension.is_aligned = is_aligned;
    if let Some(text) = dimension.text.as_mut().filter(|_| !is_aligned) {
        text.angle = 0.;
    }
}
