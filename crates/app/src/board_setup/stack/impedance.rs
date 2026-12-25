//! The table of impedances: how wide tracks have to be on every layer.
//!
//! It has a row for every sheet, like the table of layers, so the drawing stays level with both.

use ecad_model::{LayerId, StackKind, StackLayer};
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Role, Styled, Window, div, prelude::*, px};

use super::{
    figures::{Figure, thin_in_words},
    sheets,
    widths::{Fit, holds_tracks},
};
use crate::{
    simulate::planes,
    widgets::{rows::cells, tip},
    workspace::Workspace,
};

/// How high the titles are, with the boxes under them.
pub(super) const TITLES: f32 = 62.;

/// How wide the columns are, and each one of a profile, which is less in a small window.
const KIND: f32 = 84.;
const PLANES: f32 = 106.;
const PROFILE: [f32; 2] = [-138., -108.];

impl Workspace {
    pub(super) fn impedance_table(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.ask_for_widths(cx);
        let titles = self.impedance_titles(window, cx);
        let design = self.design.clone();
        let rows: Vec<AnyElement> = sheets(&design.board.stackup)
            .map(|(i, sheet)| self.impedance_row(i, sheet, cx))
            .collect();
        let theme = &self.theme;
        let missing = self
            .stack_page
            .widths
            .known
            .as_ref()
            .and_then(|known| known.as_ref().err());
        let missing = missing.map(|why| div().px(px(9.)).pt(px(10.)).text_color(theme.err).child(why.clone()));
        let note = format!(
            "Widths in {}, of tracks with nothing beside them, over planes without a break. A pair is given as width \
             and gap. The gap is the smallest that the board's rules allow, unless you type one.",
            self.unit().name()
        );
        div()
            .id("impedance")
            .role(Role::Grid)
            .aria_label("Impedance")
            .flex_1()
            .min_w_0()
            .child(titles)
            .children(rows)
            .children(missing)
            .child(
                div()
                    .px(px(9.))
                    .pt(px(10.))
                    .max_w(px(620.))
                    .text_color(theme.ink3)
                    .child(note),
            )
            .into_any_element()
    }

    fn profile_column(&self) -> f32 {
        PROFILE[usize::from(self.stack_page.narrow)]
    }

    /// The names of the columns, with the boxes of every profile under its own.
    fn impedance_titles(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let profiles = self.simulation.setup.signals.profiles.clone();
        let mut row: Vec<(f32, AnyElement)> = [("Layer", 0.), ("Kind", KIND), ("Reference", PLANES)]
            .map(|(name, wide)| (wide, div().child(name).into_any_element()))
            .into();
        for (i, profile) in profiles.iter().enumerate() {
            let ohms = self.stack_box(Figure::Ohms(i), window, cx).w(px(48.));
            let gap = profile
                .pair
                .then(|| self.stack_box(Figure::Gap(i), window, cx).w(px(56.)));
            let title = if profile.pair {
                "Pair: Ω, gap"
            } else {
                "Single track: Ω"
            };
            let boxes = div().flex().justify_end().gap(px(4.)).child(ohms).children(gap);
            let cell = div().flex().flex_col().gap(px(3.)).child(title).child(boxes);
            row.push((self.profile_column(), cell.into_any_element()));
        }
        cells(row)
            .items_end()
            .h(px(TITLES))
            .pb(px(6.))
            .px(px(9.))
            .text_color(self.theme.ink3)
    }

    fn impedance_row(&self, i: usize, sheet: &StackLayer, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let board = &self.design.board;
        let quiet = |text: String| div().truncate().text_color(theme.ink3).child(text).into_any_element();
        let mut row = vec![(0., self.sheet_name(sheet))];
        match sheet.kind {
            StackKind::Copper(layer) if holds_tracks(board, layer) => {
                let planes = planes(&self.design, layer);
                let names: Vec<&str> = planes.iter().map(|plane| self.design.layer_name(*plane)).collect();
                row.push((KIND, div().child(kind(planes.len())).into_any_element()));
                row.push((PLANES, quiet(names.join(", "))));
                row.extend(
                    self.widths_on(layer)
                        .into_iter()
                        .map(|width| (self.profile_column(), width)),
                );
            }
            StackKind::Copper(_) => row.push((KIND, quiet("Plane".into()))),
            _ => row.push((KIND, quiet(thin_in_words(sheet.thickness, self.unit())))),
        }
        // Every row has all columns, or those it has would move.
        let columns = [0., KIND, PLANES]
            .into_iter()
            .chain(std::iter::repeat(self.profile_column()));
        let count = 3 + self.simulation.setup.signals.profiles.len();
        let empty = columns
            .take(count)
            .skip(row.len())
            .map(|wide| (wide, div().into_any_element()));
        row.extend(empty.collect::<Vec<_>>());
        self.row_of_sheet(i, row, cx).into_any_element()
    }

    /// What every profile takes on a layer. Until that is known there is a dash.
    fn widths_on(&self, layer: LayerId) -> Vec<AnyElement> {
        let widths = &self.stack_page.widths;
        let known = widths.known.as_ref().and_then(|known| known.as_ref().ok());
        let fits = known.and_then(|known| known.iter().find(|(l, _)| *l == layer));
        let count = self.simulation.setup.signals.profiles.len();
        let shown = (0..count).map(|i| self.fit_cell(i, fits.and_then(|(_, fits)| fits.get(i))));
        shown.collect()
    }

    fn fit_cell(&self, i: usize, fit: Option<&Fit>) -> AnyElement {
        let theme = &self.theme;
        let show = |length: i64| self.unit().show(length as f64, 3);
        let old = self.stack_page.widths.are_old();
        let cell = div().id(("fit", i)).when(old, |s| s.opacity(0.45));
        match fit {
            None => cell.text_color(theme.ink3).child("–"),
            Some(Ok((width, None))) => cell.child(show(*width)),
            Some(Ok((width, Some(gap)))) => cell
                .flex()
                .justify_end()
                .gap(px(6.))
                .child(show(*width))
                .child(div().text_color(theme.ink3).child(format!("/ {}", show(*gap)))),
            Some(Err(why)) => {
                cell.text_color(theme.warn)
                    .child("Out of reach")
                    .tooltip(tip(theme, why.clone(), String::new()))
            }
        }
        .into_any_element()
    }
}

/// What such a line is called, by how many planes it goes by.
fn kind(planes: usize) -> &'static str {
    match planes {
        0 => "No plane",
        1 => "Microstrip",
        _ => "Stripline",
    }
}
