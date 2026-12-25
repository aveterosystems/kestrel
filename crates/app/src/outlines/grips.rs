//! The corners of the one area or drawing that is selected: dragged to move them, the middle of an edge dragged to
//! add one, and one taken away from the menu of a right click on it.

use ecad_edit::outline::{Grip, drag_grip, edges, grips, remove_corner};
use ecad_edit::{Command, Item};
use ecad_model::{Point, mm};
use ecad_render::{Mark, Tone};
use gpui::{App, Context};

use crate::{
    editing::places::snapped,
    overlays::MenuLine,
    workspace::{Selection, Workspace},
};

/// How near a grip a press takes it, in pixels.
const REACH: f64 = 7.;

/// A corner on its way.
pub(super) struct GripDrag {
    item: Item,
    grip: Grip,
    /// Where it would go, and the outline that would make.
    to: Option<(Point, Vec<(Point, Point)>)>,
}

impl Workspace {
    /// Takes the grip under a press, if there is one. True when it did.
    pub(crate) fn grip_pressed(&mut self, at: Point, cx: &App) -> bool {
        self.outlines.grip = self
            .grip_at(at, cx)
            .map(|(item, grip)| GripDrag { item, grip, to: None });
        self.outlines.grip.is_some()
    }

    /// Takes the grip along to a place on the grid, and works out the outline that would make.
    pub(crate) fn drag_grip_to(&mut self, at: Point, cx: &mut Context<Self>) {
        let to = snapped(at, mm(f64::from(self.board_shows.grid)));
        let board = self.design.board.clone();
        let Some(dragging) = &mut self.outlines.grip else {
            return;
        };
        let outline = drag_grip(&board, dragging.item, dragging.grip, to)
            .and_then(|command| command.on(&board))
            .map(|outcome| {
                let items = outcome.change.changed.iter().chain(&outcome.change.added);
                items.flat_map(|&item| edges(&outcome.board, item)).collect()
            });
        dragging.to = Some((to, outline.unwrap_or_default()));
        cx.notify();
    }

    /// Lets go of the grip, which makes the step if it moved.
    pub(crate) fn land_grip(&mut self, cx: &mut Context<Self>) {
        let Some(GripDrag {
            item,
            grip,
            to: Some((to, _)),
        }) = self.outlines.grip.take()
        else {
            return;
        };
        if to == grip.at() && matches!(grip, Grip::Corner(_)) {
            return cx.notify();
        }
        self.reshape(drag_grip(&self.design.board, item, grip, to), cx);
    }

    /// The line of the menu that takes away the corner at a place, if one of what is selected is there.
    pub(crate) fn corner_menu_line(&self, at: Point, cx: &App) -> Option<MenuLine> {
        let (item, Grip::Corner(corner)) = self.grip_at(at, cx)? else {
            return None;
        };
        Some(MenuLine::new("Remove corner", move |this: &mut Workspace, _, cx| {
            let command = remove_corner(&this.design.board, item, corner);
            this.reshape(command, cx);
        }))
    }

    /// Whether a place on the board is on a grip of what is selected.
    pub(crate) fn is_on_grip(&self, at: Point, cx: &App) -> bool {
        self.grip_at(at, cx).is_some()
    }

    /// The grips of what is selected, and the outline a corner on its way would make.
    pub(super) fn grip_marks(&self, cx: &App) -> Vec<Mark> {
        if let Some(GripDrag {
            to: Some((to, outline)),
            ..
        }) = &self.outlines.grip
        {
            let mut marks: Vec<Mark> = outline.iter().map(|&(a, b)| Mark::Line(a, b, Tone::Gold)).collect();
            marks.push(Mark::Dot(*to, Tone::Gold));
            return marks;
        }
        let Some(item) = self.item_with_grips() else {
            return vec![];
        };
        let radius = self.pixels_on_board(3.5, cx) as i64;
        let grip = |g: Grip| match g {
            Grip::Corner(at) => Mark::Dot(at, Tone::Gold),
            Grip::Middle(..) => Mark::Ring(g.at(), radius, Tone::Gold),
        };
        grips(&self.design.board, item).into_iter().map(grip).collect()
    }

    /// The one area or drawing that is selected, while corners can be changed.
    fn item_with_grips(&self) -> Option<Item> {
        if self.tool != "select" || !self.can_edit() || self.holds_board() {
            return None;
        }
        match self.selection.things()[..] {
            [item @ (Item::Zone(_) | Item::Shape(_))] if !grips(&self.design.board, item).is_empty() => Some(item),
            _ => None,
        }
    }

    /// The grip of what is selected nearest a place, within reach.
    fn grip_at(&self, at: Point, cx: &App) -> Option<(Item, Grip)> {
        let item = self.item_with_grips()?;
        let reach = self.pixels_on_board(REACH, cx);
        let all = grips(&self.design.board, item).into_iter();
        let near = all.map(|g| (g.at().distance(at), g)).filter(|(d, _)| *d <= reach);
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, g)| (item, g))
    }

    fn reshape(&mut self, command: Result<Command, ecad_edit::Error>, cx: &mut Context<Self>) {
        match command {
            Ok(command) => {
                // A box that gets another corner becomes an outline, which is selected in its place.
                if let Some(change) = self.edit(&command, cx).filter(|c| !c.removed.is_empty()) {
                    self.select(Selection::of(change.added.iter().copied()), false, cx);
                }
            }
            Err(why) => self.flash(why.to_string(), cx),
        }
    }
}
