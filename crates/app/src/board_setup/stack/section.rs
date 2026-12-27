//! The board cut through: a band for every sheet, in the colours of its layers.
//!
//! Every band is level with its row of the table. Drawn to scale it cannot be, so then a line leads from the one to
//! the other.

use ecad_actions::widths::planes;
use ecad_model::{CopperUse, LayerId, LayerKind, Nm, StackKind, StackLayer};
use gpui::{
    AnyElement, Context, Div, Hsla, IntoElement, ParentElement, PathBuilder, Role, SharedString, Stateful, Styled,
    canvas, div, pattern_slash, point, prelude::*, px, relative, rgb,
};

use super::{Tab, figures::thin_in_words, name_of, sheets, total};
use crate::{
    widgets::{tick, tip},
    workspace::Workspace,
};

const RESIN: u32 = 0xb9a36c;
const MASK: u32 = 0x2f7d4f;
/// How high a row of the table is.
pub(super) const ROW: f32 = 29.;
pub(super) const WIDE: f32 = 190.;
/// The room for the lines that lead to the table.
pub(super) const LEAD: f32 = 34.;
/// Drawn to scale, a board of two layers would be too low to see anything in it.
const LEAST_HIGH: f32 = 260.;
/// How high copper and solder mask are, where every sheet has a row to itself.
const COPPER: f32 = 13.;
const COAT: f32 = 6.;

/// Where the copper of a signal layer is, as shares of the width. A plane has it all along.
const TRACKS: [(f32, f32); 5] = [(0., 0.14), (0.22, 0.22), (0.52, 0.18), (0.8, 0.08), (0.93, 0.07)];
const MIXED: [(f32, f32); 2] = [(0., 0.48), (0.56, 0.44)];
const PLANE: [(f32, f32); 1] = [(0., 1.)];

impl Workspace {
    /// The drawing, and under it how thick the board is and whether it is to scale. It starts as high up as the first
    /// row of the table.
    pub(super) fn cut_through(&self, cx: &mut Context<Self>) -> AnyElement {
        let stack = &self.design.board.stackup;
        let whole = total(stack);
        let heights = self.band_heights(stack, whole);
        let bands = sheets(stack)
            .zip(&heights)
            .map(|((i, sheet), high)| self.band(i, sheet, *high, cx));
        let count = self.design.facts.copper.len();
        let layers = if count == 1 { "layer" } else { "layers" };
        let caption = format!("{} thick, {count} copper {layers}", self.unit().full(whole as f64, 3));
        let bands: Vec<_> = bands.collect();
        let drawing = div().flex_none().relative().child(div().children(bands));
        let drawing = if self.stack_page.tab == Tab::Spans {
            let (bars, room) = self.span_bars(&heights, cx);
            drawing.w(px(WIDE + room)).children(bars)
        } else {
            drawing
                .w(px(WIDE + LEAD))
                .children(self.frames(&heights))
                .when(self.stack_page.to_scale, |s| s.child(self.leads(&heights)))
        };
        let scale = tick("to scale", "Draw to scale", self.stack_page.to_scale, &self.theme);
        let scale = scale.on_click(cx.listener(|this, _, _, cx| {
            this.stack_page.to_scale ^= true;
            cx.notify();
        }));
        drawing
            .child(div().pt(px(10.)).text_color(self.theme.ink3).child(caption))
            .child(div().pt(px(6.)).flex().child(scale.flex_none()))
            .into_any_element()
    }

    /// As high as the rows of the table, or to scale. Even then nothing is too thin to see.
    fn band_heights(&self, stack: &[StackLayer], whole: Nm) -> Vec<f32> {
        let rows = sheets(stack).count() as f32 * ROW;
        let high = |sheet: &StackLayer| match self.stack_page.to_scale {
            true => (sheet.thickness as f32 / whole.max(1) as f32 * rows.max(LEAST_HIGH)).max(1.5),
            false => ROW,
        };
        sheets(stack).map(|(_, sheet)| high(sheet)).collect()
    }

    fn band(&self, at: usize, sheet: &StackLayer, high: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let name = name_of(sheet);
        let about = format!("{name}, {}", thin_in_words(sheet.thickness, self.unit()));
        div()
            .id(("band", at))
            .role(Role::Button)
            .aria_label(SharedString::from(name))
            .relative()
            .w(px(WIDE))
            .h(px(high))
            .cursor_pointer()
            .tooltip(tip(theme, about, String::new()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.stack_page.chosen = at;
                cx.notify();
            }))
            .child(self.stuff(sheet))
    }

    /// Around the chosen band, and around the planes that its impedance goes by. They are drawn over all bands, and
    /// clear of their own, which may be thin.
    fn frames(&self, heights: &[f32]) -> Vec<Div> {
        let stack = &self.design.board.stackup;
        let chosen = stack.get(self.stack_page.chosen).map(|sheet| sheet.kind);
        let planes = match chosen {
            Some(StackKind::Copper(layer)) if self.stack_page.tab == Tab::Impedance => {
                planes(&self.design.board, layer)
            }
            _ => vec![],
        };
        let ink = |i: usize, sheet: &StackLayer| match sheet.kind {
            _ if i == self.stack_page.chosen => Some(self.theme.act),
            StackKind::Copper(layer) if planes.contains(&layer) => Some(self.theme.ink),
            _ => None,
        };
        let mut top = 0.;
        let mut frames = vec![];
        for ((i, sheet), high) in sheets(stack).zip(heights) {
            let frame = ink(i, sheet).map(|ink| {
                let frame = div().absolute().top(px(top - 2.)).left(px(-2.));
                let frame = frame.w(px(WIDE + 4.)).h(px(high + 4.)).rounded(px(4.));
                frame.border_2().border_color(ink)
            });
            frames.extend(frame);
            top += high;
        }
        frames
    }

    /// What the sheet looks like, cut through.
    fn stuff(&self, sheet: &StackLayer) -> Div {
        let resin: Hsla = rgb(RESIN).into();
        let field = self.theme.float.blend(resin.opacity(0.24));
        let whole = div().absolute().inset_0();
        match sheet.kind {
            StackKind::Finish => {
                let coat = div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bg(Hsla::from(rgb(MASK)).opacity(0.85));
                // It lies against the copper, which is below it on the top of the board.
                let above = |s: &&StackLayer| !matches!(s.kind, StackKind::Copper(_));
                let mut top = self.design.board.stackup.iter().take_while(above);
                let over = top.any(|s| s.name == sheet.name);
                whole.child(match (self.stack_page.to_scale, over) {
                    (true, _) => coat.h_full(),
                    (_, true) => coat.bottom_0().h(px(COAT)),
                    (_, false) => coat.top_0().h(px(COAT)),
                })
            }
            StackKind::Prepreg => whole.bg(field),
            StackKind::Core => whole.bg(field).child(div().absolute().inset_0().bg(pattern_slash(
                resin.opacity(0.55),
                1.5,
                7.,
            ))),
            StackKind::Copper(layer) => whole.bg(field).child(self.foil(layer)),
        }
    }

    /// Copper with resin around it, or on the outside of the board.
    fn foil(&self, layer: LayerId) -> Div {
        let kind = self.design.board.layers.get(layer.0 as usize).map(|l| l.kind);
        let runs: &[(f32, f32)] = match kind {
            Some(LayerKind::Copper(CopperUse::Power)) => &PLANE,
            Some(LayerKind::Copper(CopperUse::Mixed)) => &MIXED,
            _ => &TRACKS,
        };
        let copper = &self.design.facts.copper;
        let foil = div().absolute().left_0().right_0();
        let foil = if self.stack_page.to_scale {
            foil.h_full()
        } else if copper.first() == Some(&layer) {
            foil.top_0().h(px(COPPER))
        } else if copper.last() == Some(&layer) {
            foil.bottom_0().h(px(COPPER))
        } else {
            foil.top(px((ROW - COPPER) / 2.)).h(px(COPPER))
        };
        let ink = self.colour_of(layer);
        foil.children(runs.iter().map(|&(from, wide)| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(relative(from))
                .w(relative(wide))
                .bg(ink)
        }))
    }

    /// From the middle of every band to the middle of its row.
    fn leads(&self, heights: &[f32]) -> impl IntoElement + use<> {
        let mut top = 0.;
        let stack = &self.design.board.stackup;
        let chosen = self.stack_page.chosen;
        let theme = &self.theme;
        let ends: Vec<(f32, f32, Hsla)> = sheets(stack)
            .zip(heights)
            .enumerate()
            .map(|(row, ((i, _), high))| {
                let from = top + high / 2.;
                top += high;
                let ink = if i == chosen {
                    theme.act
                } else {
                    theme.ink3.opacity(0.45)
                };
                (from, (row as f32 + 0.5) * ROW, ink)
            })
            .collect();
        canvas(
            |_, _, _| {},
            move |area, _, window, _| {
                for (from, to, ink) in ends {
                    let at = |x: f32, y: f32| area.origin + point(px(x), px(y));
                    let mut path = PathBuilder::stroke(px(1.));
                    path.move_to(at(3., from));
                    path.line_to(at(8., from));
                    path.line_to(at(LEAD - 9., to));
                    path.line_to(at(LEAD - 4., to));
                    if let Ok(path) = path.build() {
                        window.paint_path(path, ink);
                    }
                }
            },
        )
        .absolute()
        .top_0()
        .left(px(WIDE))
        .w(px(LEAD))
        .h(px(1.))
    }
}
