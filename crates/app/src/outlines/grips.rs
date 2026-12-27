//! The corners of the one area or drawing that is selected: dragged to move them, the middle of an edge dragged to
//! add one, and one taken away from the menu of a right click on it. Also the places a dimension is dragged by.

use ecad_edit::outline::{Grip, drag_grip, edges, grips, remove_corner};
use ecad_edit::{Command, Item};
use ecad_model::Point;
use ecad_render::{Mark, Tone};
use gpui::{App, Context};

use super::gold;
use crate::{
    overlays::MenuLine,
    workspace::{Selection, Workspace},
};

/// How near a grip a press takes it, in pixels.
const REACH: f64 = 7.;

/// A corner on its way.
pub(super) struct GripDrag {
    item: Item,
    grip: Held,
    /// Where it would go, and the outline that would make.
    to: Option<(Point, Vec<Mark>)>,
}

/// What of the item is dragged.
#[derive(Clone, Copy)]
enum Held {
    Corner(Grip),
    Dimension(ecad_dimension::Grip, Point),
}

impl Held {
    fn at(self) -> Point {
        match self {
            Self::Corner(grip) => grip.at(),
            Self::Dimension(_, at) => at,
        }
    }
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
        let Some(&GripDrag { item, grip, .. }) = self.outlines.grip.as_ref() else {
            return;
        };
        let moved = match grip {
            Held::Corner(grip) => {
                let to = self.on_grid(at);
                let board = &self.design.board;
                let outline = drag_grip(board, item, grip, to)
                    .and_then(|command| command.on(board))
                    .map(|outcome| {
                        let items = outcome.change.changed.iter().chain(&outcome.change.added);
                        gold(items.flat_map(|&item| edges(&outcome.board, item)))
                    });
                (to, outline.unwrap_or_default())
            }
            Held::Dimension(grip, _) => {
                let to = self.dimension_grip_landing(item, grip, at, cx);
                let dragged = self.drag_dimension(item, grip, to);
                (to, dragged.map_or(vec![], |(_, marks)| marks))
            }
        };
        self.outlines.grip = Some(GripDrag {
            item,
            grip,
            to: Some(moved),
        });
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
        if to == grip.at() && !matches!(grip, Held::Corner(Grip::Middle(..))) {
            return cx.notify();
        }
        match grip {
            Held::Corner(grip) => self.reshape(drag_grip(&self.design.board, item, grip, to), cx),
            Held::Dimension(grip, _) => {
                if let Some((command, _)) = self.drag_dimension(item, grip, to) {
                    self.edit(&command, cx);
                }
            }
        }
    }

    /// The line of the menu that takes away the corner at a place, if one of what is selected is there.
    pub(crate) fn corner_menu_line(&self, at: Point, cx: &App) -> Option<MenuLine> {
        let (item, Held::Corner(Grip::Corner(corner))) = self.grip_at(at, cx)? else {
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
            let mut marks = outline.clone();
            marks.push(Mark::Dot(*to, Tone::Gold));
            return marks;
        }
        let radius = self.pixels_on_board(3.5, cx) as i64;
        let grip = |held: Held| match held {
            Held::Corner(Grip::Middle(..)) => Mark::Ring(held.at(), radius, Tone::Gold),
            _ => Mark::Dot(held.at(), Tone::Gold),
        };
        self.grips_shown()
            .map_or(vec![], |(_, grips)| grips.into_iter().map(grip).collect())
    }

    /// The one area, drawing or dimension that is selected with its grips, while it can be changed.
    fn grips_shown(&self) -> Option<(Item, Vec<Held>)> {
        if self.tool != "select" || !self.can_edit() || self.holds_board() {
            return None;
        }
        let things = self.selection.things();
        if let Some(dimension) = self.dimension_of(&things) {
            let all = ecad_dimension::grips(dimension).into_iter();
            return Some((things[0], all.map(|(grip, at)| Held::Dimension(grip, at)).collect()));
        }
        match things[..] {
            [item @ (Item::Zone(_) | Item::Shape(_))] => {
                let all = grips(&self.design.board, item).into_iter();
                Some((item, all.map(Held::Corner).collect()))
            }
            _ => None,
        }
    }

    /// The grip of what is selected nearest a place, within reach.
    fn grip_at(&self, at: Point, cx: &App) -> Option<(Item, Held)> {
        let (item, all) = self.grips_shown()?;
        let reach = self.pixels_on_board(REACH, cx);
        let near = all
            .into_iter()
            .map(|g| (g.at().distance(at), g))
            .filter(|(d, _)| *d <= reach);
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, g)| (item, g))
    }

    fn reshape(&mut self, command: Result<Command, ecad_edit::Error>, cx: &mut Context<Self>) {
        match command {
            Ok(command) => {
                let commands = [Some(command.clone()), self.areas_along(&command)];
                let commands: Vec<Command> = commands.into_iter().flatten().collect();
                // A box that gets another corner becomes an outline, which is selected in its place.
                if let Some(change) = self.edit_all(&commands, cx).filter(|c| !c.removed.is_empty()) {
                    self.select(Selection::of(change.added.iter().copied()), false, cx);
                }
            }
            Err(why) => self.flash(why.to_string(), cx),
        }
    }

    /// Has ground planes and other areas that reach the edge of the board go along when that is what changes.
    fn areas_along(&self, command: &Command) -> Option<Command> {
        let after = command.on(&self.design.board).ok()?;
        ecad_actions::areas_follow(&self.design.board, &after.board)
    }
}
