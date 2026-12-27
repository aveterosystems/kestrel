//! Where the grid and the drill files start: set by a click, reset, and shown on the board.

use ecad_edit::{Command, Origin};
use ecad_model::Point;
use ecad_render::Mark;
use gpui::{App, Context};

use crate::{
    overlays::{OverlayContent, Popover},
    workspace::Workspace,
};

const ORIGINS: [Origin; 2] = [Origin::Grid, Origin::Drill];

/// The origin that a tool sets.
fn set_by(tool: &str) -> Option<Origin> {
    match tool {
        "gridorigin" => Some(Origin::Grid),
        "drillorigin" => Some(Origin::Drill),
        _ => None,
    }
}

impl Workspace {
    /// Whether the tool in hand sets an origin.
    pub(crate) fn sets_origin(&self) -> bool {
        set_by(self.tool).is_some()
    }

    /// Where a click of such a tool lands: on a pad, an end or a corner if there is one near, or else on the grid.
    pub(crate) fn origin_landing(&self, at: Point, cx: &App) -> Point {
        self.anchor_at(at, cx).unwrap_or(self.on_grid(at))
    }

    /// Sets the origin that the tool in hand is for, which puts the tool away.
    pub(crate) fn origin_clicked(&mut self, at: Point, cx: &mut Context<Self>) {
        let Some(of) = set_by(self.tool) else { return };
        self.put_tool_away(cx);
        self.set_origin(of, Some(at), cx);
    }

    pub(super) fn set_origin(&mut self, of: Origin, at: Option<Point>, cx: &mut Context<Self>) {
        self.edit(&Command::Origin(of, at), cx);
    }

    /// Has the grid or the drill files start at the corner of the page again.
    pub(crate) fn reset_origin(&mut self, id: &str, cx: &mut Context<Self>) {
        let of = if id == "resetgrid" { Origin::Grid } else { Origin::Drill };
        self.set_origin(of, None, cx);
    }

    /// Why an origin can't be reset. `None` for every other command.
    pub(crate) fn why_not_reset(&self, id: &str) -> Option<String> {
        let (of, why) = match id {
            "resetgrid" => (Origin::Grid, "The grid has no origin set."),
            "resetdrill" => (Origin::Drill, "No drill origin set."),
            _ => return None,
        };
        of.of(&self.design.board).is_none().then(|| why.into())
    }

    /// The origins that are set. What each is stands beside it while they are being set.
    pub(crate) fn origin_marks(&self) -> Vec<Mark> {
        let board = &self.design.board;
        // A menu opened from the window lies over it.
        let opened = self.overlay.iter().flat_map(|open| [Some(open), open.under.as_deref()]);
        let is_open = opened
            .flatten()
            .any(|open| matches!(open.what, OverlayContent::Popover(Popover::Grid)));
        let mut marks: Vec<Mark> = ORIGINS.iter().filter_map(|of| of.of(board)).map(Mark::Origin).collect();
        if is_open || self.sets_origin() {
            let words = match ORIGINS.map(|of| of.of(board)) {
                [Some(grid), Some(drill)] if grid == drill => vec![(grid, "Grid and drill origin")],
                [grid, drill] => {
                    let grid = grid.map(|at| (at, "Grid origin"));
                    grid.into_iter().chain(drill.map(|at| (at, "Drill origin"))).collect()
                }
            };
            marks.extend(words.into_iter().map(|(at, words)| Mark::Words(at, words.into())));
        }
        marks
    }
}
