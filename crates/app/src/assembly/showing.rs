//! What the drawings of the board light and outline while it is built.

use ecad_fab::first_pad;
use ecad_model::{Point, Rect, mm};
use ecad_render::{Item, Mark, Tone};
use gpui::Context;

use crate::{drawings::board::CLOSE, workspace::Workspace};

/// How much of the board shows round a part, so that it can be found on the one that lies on the table.
const AROUND: f64 = 12.;

impl Workspace {
    /// The parts to light: those of the line that are still to be placed, or all of them once it is done. Empty when no
    /// board is built or something else is selected.
    pub(crate) fn parts_to_light(&self) -> Vec<u32> {
        if self.selected_parts().is_empty() {
            return vec![];
        }
        let line = self.line_at().map(|line| &self.bom.list.lines[line].parts);
        line.map_or(vec![], |line| self.still_to_place(line))
    }

    /// The selected parts that are still to be placed, which get an outline. `None` when no board is built or something
    /// else is selected.
    pub(crate) fn outlines_to_place(&self) -> Option<Vec<Item>> {
        self.assembly.as_ref()?;
        let selected: Vec<u32> = self.selected_parts().iter().map(|part| *part as u32).collect();
        let parts = self.still_to_place(&selected).into_iter().map(Item::Footprint);
        (!selected.is_empty()).then(|| parts.collect())
    }

    /// The first pads of the lit parts, where it matters which way round they go.
    pub(crate) fn first_pads(&self) -> Vec<Item> {
        let first = |part: u32| {
            let footprint = self.design.board.footprints.get(part as usize)?;
            Some(Item::Pad(part, first_pad(footprint)? as u32))
        };
        self.parts_to_light().into_iter().filter_map(first).collect()
    }

    /// The same as marks on the flat board.
    pub(crate) fn first_pad_marks(&self) -> impl Iterator<Item = Mark> {
        let board = &self.design.board;
        self.first_pads().into_iter().map(|pad| {
            let Rect { min, max } = pad.bounds(board);
            Mark::Dot(Point::new((min.x + max.x) / 2, (min.y + max.y) / 2), Tone::Ink)
        })
    }

    /// Brings parts into view with some of the board round them. A view that has all that stays as it is.
    pub(crate) fn reveal_to_build(&self, parts: Rect, cx: &mut Context<Self>) {
        let area = surroundings(parts, self.design.scene.outline);
        self.update_board(cx, |board| board.eye.look_into(area, CLOSE));
        self.update_board_3d(cx, |board| board.eye.reveal(area));
    }

    /// Those that are not placed yet, or all when every one is.
    fn still_to_place(&self, parts: &[u32]) -> Vec<u32> {
        let left = self.placed().left(&self.design.board, parts);
        if left.is_empty() { parts.to_vec() } else { left }
    }
}

/// An area with some of the board round it. One that lies off the board stays by itself.
pub(super) fn surroundings(parts: Rect, board: Rect) -> Rect {
    let around = parts.grown(mm(AROUND));
    let area = Rect {
        min: Point::new(around.min.x.max(board.min.x), around.min.y.max(board.min.y)),
        max: Point::new(around.max.x.min(board.max.x), around.max.y.min(board.max.y)),
    };
    if area.is_empty() { parts } else { area }
}
