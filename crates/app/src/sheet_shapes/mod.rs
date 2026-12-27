//! Lines, shapes, texts, pictures and tables on a sheet: putting them there, how they look, and their corners.
//!
//! The clicks and keys that draw lines and shapes are those of the tools that draw on the board, in `outlines`, and
//! those of texts are in `sheet_tools`.
//!
//! - `looks`: the width, style, colour and fill of a shape, of those that are selected or of the next one
//! - `section`: choosing them in the properties
//! - `texts`: putting texts and text boxes on a sheet, and changing what they say in their place
//! - `pictures`: putting pictures on a sheet, and how large they are
//! - `tables`: putting tables on a sheet, and changing their cells, rows and columns
//! - `letters`: the size, weight and alignment of texts and labels, in the properties
//! - `figures`: the boxes there for the width of lines, the height of letters, and the size of pictures and tables
//! - `grips`: dragging the corners of the drawing, text box or picture that is selected and the lines of a table, and
//!   taking a corner away

mod figures;
mod grips;
mod letters;
mod looks;
mod pictures;
mod section;
mod tables;
mod texts;

use ecad_edit::schematic::{Command, New, Setting, SheetItem};
use ecad_model::{Schematic, ShapeKind};
use gpui::{Context, Window};

use figures::Figure;
use looks::Looks;
pub(crate) use looks::{Look, opaque};
pub(crate) use pictures::is_picture;
pub(crate) use tables::TableLineKind;
use texts::NextTexts;
pub(crate) use texts::TEXT_BOX;

use crate::{
    editing::typed::{About, TypedBoxes},
    workspace::Workspace,
};

/// The tool, by its id among the commands.
pub(crate) const SHEET_SHAPE: &str = "sheetshape";

#[derive(Default)]
pub(crate) struct SheetShapes {
    /// How the next line or shape will look.
    next: Looks,
    next_texts: NextTexts,
    figures: TypedBoxes<Figure, About>,
    drag: Option<grips::ShapeDrag>,
}

impl SheetShapes {
    /// Puts back what was typed and not entered.
    pub(crate) fn forget_typed(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        self.figures.forget(window, cx);
    }

    /// Whether a corner is being dragged.
    pub(crate) fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Lets go of a corner without moving it.
    pub(crate) fn end_drag(&mut self) {
        self.drag = None;
    }
}

impl Workspace {
    /// Whether the tool in hand draws lines and shapes on a sheet.
    pub(crate) fn draws_sheet_shape(&self) -> bool {
        self.tool == SHEET_SHAPE && self.can_draft()
    }

    /// What is selected on the sheets, or the new thing that follows the pointer.
    fn things_on_show(&self) -> (&Schematic, Vec<SheetItem>) {
        match self.new_in_hand() {
            Some((schematic, items)) => (schematic, items.to_vec()),
            None => (&self.design.schematic, self.chosen_on_sheets()),
        }
    }

    /// Changes something about each of these, as one step, or about what follows the pointer.
    fn set_each(&mut self, list: Vec<(SheetItem, Setting)>, by_slider: bool, cx: &mut Context<Self>) {
        let Some((_, first)) = list.first() else { return };
        let command = if list.iter().all(|(_, to)| to == first) {
            Command::Set {
                items: list.iter().map(|(item, _)| *item).collect(),
                to: first.clone(),
            }
        } else {
            Command::Replace(list)
        };
        if self.new_in_hand().is_some() {
            if let Err(why) = self.do_in_hand(command, cx) {
                self.flash(why.to_string(), cx);
            }
        } else if by_slider {
            self.draft_by_key(&command, cx);
        } else {
            self.draft(&command, cx);
        }
    }

    /// The same for what was typed in a box, which says itself why it can't be done.
    fn try_each(
        &mut self,
        list: Vec<(SheetItem, Setting)>,
        by_slider: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let base = match self.new_in_hand() {
            Some((schematic, _)) => schematic,
            None => self.drafting.history().schematic(),
        };
        Command::Replace(list.clone()).on(base).map_err(|why| why.to_string())?;
        self.set_each(list, by_slider, cx);
        Ok(())
    }

    /// Puts one drawing on the sheet as one step, and selects it.
    pub(crate) fn put_on_sheet(&mut self, kinds: Vec<ShapeKind>, cx: &mut Context<Self>) {
        let looks = self.sheet_shapes.next;
        let shapes = kinds.into_iter().map(|kind| looks.of_new(kind)).collect();
        if let Some(change) = self.draft(&self.adding(New::Drawing(shapes)), cx) {
            let drawn = self.selection_of(&change.added);
            self.select(drawn, false, cx);
        }
    }
}
