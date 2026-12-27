//! The small window for the grid and the origins of the board.

use ecad_edit::Origin;
use ecad_model::Point;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use super::MeasuredFrom;
use crate::{
    editing::{amount, boxes::Figure},
    overlays::{MenuLine, OverlayContent},
    widgets::{boxed_chooser, button, heading, opens},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn grid_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![
            heading("Grid").into_any_element(),
            self.figure_boxes(&[Figure::GridStep], window, cx).into_any_element(),
        ];
        if !self.design.has_board || self.in_library_editor() {
            return out;
        }
        let origins = [
            (Origin::Grid, "Grid origin", [Figure::GridX, Figure::GridY]),
            (Origin::Drill, "Drill origin", [Figure::DrillX, Figure::DrillY]),
        ];
        for (of, title, figures) in origins {
            out.push(heading(title).into_any_element());
            out.push(self.figure_boxes(&figures, window, cx).into_any_element());
            out.push(self.origin_buttons(of, cx).into_any_element());
        }
        let about = "Both are measured from the page corner.";
        let muted = div().mt(px(8.)).text_size(px(12.)).text_color(self.theme.ink3);
        out.push(muted.child(about).into_any_element());
        out.push(heading("Coordinates from").into_any_element());
        out.push(self.measured_from_chooser(cx).into_any_element());
        out
    }

    /// Setting an origin with a click, and resetting it.
    fn origin_buttons(&self, of: Origin, cx: &mut Context<Self>) -> Div {
        let [pick, reset] = match of {
            Origin::Grid => ["gridorigin", "resetgrid"],
            Origin::Drill => ["drillorigin", "resetdrill"],
        };
        let is_set = of.of(&self.design.board).is_some();
        let theme = &self.theme;
        let run = |id: &'static str, name: &str| {
            button(id, SharedString::from(name.to_owned()), theme)
                .flex_1()
                .on_click(cx.listener(move |this, _, window, cx| match id {
                    // The window stays for what else is set in it.
                    "resetgrid" | "resetdrill" => this.reset_origin(id, cx),
                    _ => this.run(id, window, cx),
                }))
        };
        div()
            .flex()
            .gap(px(6.))
            .mt(px(6.))
            .child(run(pick, "Pick on board"))
            .child(run(reset, "Reset").when(!is_set, |s| s.opacity(0.45)))
    }

    fn measured_from_chooser(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let now = self.settings.grids.measured_from;
        let chooser = boxed_chooser("measuredfrom", "Coordinates from", now.title(), &self.theme);
        opens(chooser, cx, move |this, at, window, cx| {
            let line = |from: MeasuredFrom| {
                let line = MenuLine::new(from.title(), move |this, _, cx| {
                    this.settings.grids.measured_from = from;
                    this.save_settings_soon(cx);
                    cx.notify();
                });
                Some(line.on(from == now))
            };
            let list = MeasuredFrom::ALL.map(line).into();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        })
    }

    /// What the boxes of this window show. `None` for any other box.
    pub(crate) fn grid_figure(&self, figure: Figure) -> Option<f64> {
        let at = |of: Origin| of.of(&self.design.board).unwrap_or_default();
        let length = match figure {
            Figure::GridStep => self.settings.grids.step,
            Figure::GridX => at(Origin::Grid).x,
            Figure::GridY => at(Origin::Grid).y,
            Figure::DrillX => at(Origin::Drill).x,
            Figure::DrillY => at(Origin::Drill).y,
            _ => return None,
        };
        Some(length as f64)
    }

    /// Takes what was typed in one of them. `None` for any other box.
    pub(crate) fn set_grid_figure(
        &mut self,
        figure: Figure,
        words: &str,
        cx: &mut Context<Self>,
    ) -> Option<Result<(), &'static str>> {
        self.grid_figure(figure)?;
        let length = match amount::length(words, self.unit()) {
            Ok(length) => length,
            Err(why) => return Some(Err(why)),
        };
        let of = match figure {
            Figure::GridX | Figure::GridY => Origin::Grid,
            Figure::DrillX | Figure::DrillY => Origin::Drill,
            _ => {
                let taken = self.settings.grids.take(length);
                self.save_settings_soon(cx);
                return Some(taken);
            }
        };
        let now = of.of(&self.design.board).unwrap_or_default();
        let to = match figure {
            Figure::GridX | Figure::DrillX => Point::new(length, now.y),
            _ => Point::new(now.x, length),
        };
        self.set_origin(of, Some(to), cx);
        Some(Ok(()))
    }
}
