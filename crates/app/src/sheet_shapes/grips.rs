//! The corners of the one line, shape or text box on a sheet that is selected, and the lines of a table: dragged to move
//! them, the middle of a line dragged to add a corner, and one taken away from the menu of a right click on it.

use ecad_edit::outline::Grip;
use ecad_edit::schematic::{Command, Setting, SheetItem, drag_drawing, drawing_grips, without_corner};
use ecad_model::{Nm, Point, ShapeKind, Sheet};
use ecad_render::{Mark, Tone};
use gpui::{App, Context};

use crate::{
    drawings::schematic::GRID,
    editing::places::snapped,
    outlines::{gold, pieces},
    overlays::MenuLine,
    workspace::Workspace,
};

/// How near a grip a press takes it, in pixels.
const REACH: f64 = 7.;

/// A corner on its way.
pub(super) struct ShapeDrag {
    shape: SheetItem,
    grip: Grip,
    /// Where it would go, and what the drawing would be then.
    to: Option<(Point, Setting)>,
}

impl Workspace {
    /// Takes the grip under a press, if there is one.
    pub(crate) fn sheet_grip_pressed(&mut self, at: Point, cx: &App) {
        let grip = self.sheet_grip_at(at, cx);
        self.sheet_shapes.drag = grip.map(|(shape, grip)| ShapeDrag { shape, grip, to: None });
    }

    /// Takes the grip along to a place on the grid, and works out the drawing that would make.
    pub(crate) fn drag_sheet_grip_to(&mut self, at: Point, cx: &mut Context<Self>) {
        let to = snapped(at, GRID);
        let Some(&ShapeDrag { shape, grip, .. }) = self.sheet_shapes.drag.as_ref() else {
            return;
        };
        let made = self.on_its_sheet(shape, |sheet| drag_drawing(sheet, shape.item, grip, to));
        // Where it can't go it stays as it was last.
        if let (Some(Ok(made)), Some(drag)) = (made, &mut self.sheet_shapes.drag) {
            drag.to = Some((to, made));
        }
        cx.notify();
    }

    /// Lets go of the grip, which makes the step if it moved.
    pub(crate) fn land_sheet_grip(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let Some(ShapeDrag {
            shape,
            grip,
            to: Some((to, made)),
        }) = self.sheet_shapes.drag.take()
        else {
            return;
        };
        if to != grip.at() || matches!(grip, Grip::Middle(..)) {
            self.reshape_on_sheet(shape, made, cx);
        }
    }

    /// The line of the menu that takes away the corner at a place, if one of what is selected is there.
    pub(crate) fn sheet_corner_line(&self, at: Point, cx: &App) -> Option<MenuLine> {
        let (shape, Grip::Corner(corner)) = self.sheet_grip_at(at, cx)? else {
            return None;
        };
        // Shapes that are no lines have no corners to spare.
        let has_row = |sheet: &Sheet| {
            drawing_grips(sheet, shape.item)
                .iter()
                .any(|grip| matches!(grip, Grip::Middle(..)))
        };
        self.on_its_sheet(shape, has_row).filter(|has| *has)?;
        Some(MenuLine::new(
            "Remove corner",
            move |this: &mut Workspace, _, cx| match this
                .on_its_sheet(shape, |sheet| without_corner(sheet, shape.item, corner))
            {
                Some(Ok(kinds)) => this.reshape_on_sheet(shape, Setting::Shape(kinds), cx),
                Some(Err(why)) => this.flash(why.to_string(), cx),
                None => {}
            },
        ))
    }

    /// Whether a place on the sheet is on a grip of what is selected.
    pub(crate) fn is_on_sheet_grip(&self, at: Point, cx: &App) -> bool {
        self.sheet_grip_at(at, cx).is_some()
    }

    /// The grips of what is selected, or what a corner on its way would make.
    pub(crate) fn sheet_grip_marks(&self, cx: &App) -> Vec<Mark> {
        if let Some(ShapeDrag {
            to: Some((to, made)), ..
        }) = &self.sheet_shapes.drag
        {
            let kinds: Vec<ShapeKind> = match made {
                Setting::Table(table) => table.shapes().into_iter().map(|shape| shape.kind).collect(),
                Setting::Shape(kinds) => kinds.clone(),
                _ => vec![],
            };
            let mut marks = gold(kinds.iter().flat_map(pieces));
            marks.push(Mark::Dot(*to, Tone::Gold));
            return marks;
        }
        let radius = self.on_sheet(3.5, cx) as Nm;
        let mark = |grip: Grip| match grip {
            Grip::Middle(..) => Mark::Ring(grip.at(), radius, Tone::Gold),
            Grip::Corner(at) => Mark::Dot(at, Tone::Gold),
        };
        self.sheet_grips()
            .map_or(vec![], |(_, grips)| grips.into_iter().map(mark).collect())
    }

    /// The drawing or text box that is selected with its grips, if it is all that is and lies on the sheet on show.
    fn sheet_grips(&self) -> Option<(SheetItem, Vec<Grip>)> {
        if self.tool != "select" || !self.can_draft() || self.drafting.carried.is_some() {
            return None;
        }
        let [shape] = self.chosen_on_sheets()[..] else {
            return None;
        };
        if self.design.schematic.instances.get(self.sheet)?.sheet as u32 != shape.sheet {
            return None;
        }
        let grips = self.on_its_sheet(shape, |sheet| drawing_grips(sheet, shape.item))?;
        Some((shape, grips))
    }

    /// The grip of what is selected nearest a place, within reach.
    fn sheet_grip_at(&self, at: Point, cx: &App) -> Option<(SheetItem, Grip)> {
        let (shape, grips) = self.sheet_grips()?;
        let reach = self.on_sheet(REACH, cx);
        let near = grips
            .into_iter()
            .map(|grip| (grip.at().distance(at), grip))
            .filter(|(far, _)| *far <= reach);
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, grip)| (shape, grip))
    }

    /// Works something out from the sheet that a shape is on.
    fn on_its_sheet<T>(&self, shape: SheetItem, work: impl FnOnce(&Sheet) -> T) -> Option<T> {
        Some(work(self.design.schematic.sheets.get(shape.sheet as usize)?))
    }

    /// Makes other shapes of a drawing as one step. It stays selected, with all its lines.
    fn reshape_on_sheet(&mut self, shape: SheetItem, to: Setting, cx: &mut Context<Self>) {
        let command = Command::Set { items: vec![shape], to };
        if self.draft(&command, cx).is_some() {
            self.selection = self.whole_on_sheet(shape.item);
        }
    }
}
