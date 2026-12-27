//! The list to choose a grid from, on the status line and at the pointer, and stepping through it.

use ecad_model::Nm;
use gpui::{Context, IntoElement, Styled, px};

use super::step_in_words;
use crate::{
    layout::Rect,
    overlays::{MenuLine, OverlayContent, Popover},
    symbol_editor::SYMBOL_GRIDS,
    widgets::{chooser, opens},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn grid_chooser(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let now = self.symbol_grid().unwrap_or(self.settings.grids.step);
        let shown = step_in_words(now as f64, self.unit());
        opens(
            chooser("grid", "Grid", shown, &self.theme).h(px(24.)),
            cx,
            move |this, at, window, cx| {
                this.open_overlay(OverlayContent::Menu(this.grid_lines(at), None), at, window, cx);
            },
        )
    }

    /// A line of a menu for each grid, and one for what is not in the list, whose window opens beside `at` too.
    pub(crate) fn grid_lines(&self, at: Rect) -> Vec<Option<MenuLine>> {
        let unit = self.unit();
        if let Some(now) = self.symbol_grid() {
            let line = |&grid: &Nm| {
                let line = MenuLine::new(step_in_words(grid as f64, unit), move |this, _, cx| {
                    this.set_symbol_grid(grid, cx)
                });
                Some(line.on(grid == now))
            };
            return SYMBOL_GRIDS.iter().map(line).collect();
        }
        let line = |step: Nm| {
            let shown = step_in_words(step as f64, unit);
            let line = MenuLine::new(shown, move |this, _, cx| this.choose_grid(step, cx));
            Some(line.on(step == self.settings.grids.step))
        };
        // A footprint has its origin in its own middle.
        let name = if self.in_library_editor() {
            "Other size"
        } else {
            "Grid and origins"
        };
        let more = MenuLine::new(name, move |this, window, cx| {
            this.open_popover(Popover::Grid, Some(at), window, cx)
        });
        let all = self.settings.grids.all(unit);
        all.into_iter().map(line).chain([None, Some(more)]).collect()
    }

    pub(crate) fn choose_grid(&mut self, step: Nm, cx: &mut Context<Self>) {
        self.settings.grids.step = step;
        self.save_settings_soon(cx);
        cx.notify();
    }

    /// Goes to the next finer or coarser grid, and says which that is.
    pub(crate) fn step_grid(&mut self, is_coarser: bool, cx: &mut Context<Self>) {
        let unit = self.unit();
        let next = self.settings.grids.next(unit, is_coarser);
        self.choose_grid(next, cx);
        self.flash(
            format!("Grid {} {}.", step_in_words(next as f64, unit), unit.name()),
            cx,
        );
    }
}
