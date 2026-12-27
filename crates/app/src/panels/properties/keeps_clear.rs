//! What is in the areas that have to stay clear: a rule area drawn on the board, and those that parts bring in their
//! footprints, such as below the antenna of a module.

use ecad_actions::kept_clear::{KeptClear, of_area, of_part};
use ecad_model::Board;
use gpui::{AnyElement, Context, Window};

use crate::{
    checks::is_same,
    widgets::rows::{Rows, pairs, row},
    workspace::Workspace,
};

/// What the areas belong to.
#[derive(Clone, Copy, PartialEq)]
enum Whose {
    Area(u32),
    Part(u32),
}

/// What was found last. The copper in an area takes a moment to add up on a large board, so it is only done again once
/// the board has changed.
pub(crate) struct Kept {
    whose: Whose,
    board: Board,
    areas: Vec<KeptClear>,
}

impl Workspace {
    /// The areas that a part keeps clear. `None` for one that keeps none.
    pub(super) fn part_keeps_clear(
        &mut self,
        part: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let is_kept = |zone: &std::sync::Arc<ecad_model::Zone>| zone.keepout.is_some();
        if !self.design.board.footprints.get(part)?.zones.iter().any(is_kept) {
            return None;
        }
        let areas = self.kept_by(Whose::Part(part as u32));
        let board = &self.design.board;
        let rows = |area: &KeptClear| -> Rows {
            vec![
                row("Layers", area.on(board)),
                row("Keeps out", area.keeps_out()),
                row("In it now", area.inside(board)),
            ]
        };
        let rows: Rows = areas.iter().flat_map(rows).collect();
        let body = vec![pairs(&self.theme, rows)];
        Some(self.section("Keeps clear", "", body, window, cx))
    }

    /// What a rule area has in it that it keeps out.
    pub(super) fn in_rule_area(&mut self, area: usize) -> AnyElement {
        let areas = self.kept_by(Whose::Area(area as u32));
        let board = &self.design.board;
        let inside = areas.first().map_or("nothing".to_owned(), |area| area.inside(board));
        pairs(&self.theme, vec![row("In it now", inside)])
    }

    fn kept_by(&mut self, whose: Whose) -> Vec<KeptClear> {
        let board = &self.design.board;
        let known = self.kept_clear.take();
        let known = known.filter(|kept| kept.whose == whose && is_same(&kept.board, board));
        let kept = known.unwrap_or_else(|| Kept {
            whose,
            board: board.clone(),
            areas: match whose {
                Whose::Area(area) => of_area(board, area).into_iter().collect(),
                Whose::Part(part) => of_part(board, part),
            },
        });
        let areas = kept.areas.clone();
        self.kept_clear = Some(kept);
        areas
    }
}
