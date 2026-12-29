//! A symbol in the symbol editor: a sheet of its own with the symbol at its middle, changed step by step.

use std::sync::Arc;

use ecad_model::{Nm, Point, Rect};
use ecad_nets::Item;
use ecad_render::{Mark, SheetScene, SheetTheme};

use crate::drawings::schematic::{SheetDraw, SheetLook};

/// What the symbol editor shows over its symbol.
#[derive(Clone, PartialEq)]
pub(crate) struct EditedSheetLook {
    pub theme: Arc<SheetTheme>,
    pub selected: Arc<Vec<Item>>,
    pub hovered: Option<Item>,
    pub marks: Vec<Mark>,
    pub still: bool,
    /// The step of the dots behind the symbol.
    pub grid: Nm,
}

impl SheetDraw {
    /// Goes over to another version of the symbol. The view stays where it is.
    pub(crate) fn show_edited(&mut self, scene: Arc<SheetScene>) {
        (self.scene, self.light) = (Some(scene), None);
    }

    /// Brings an area into view at once, as when a symbol is opened.
    pub(crate) fn show_area(&mut self, area: Rect) {
        self.eye.show(area);
    }

    /// Whether `look` is what is drawn already, so that the canvas need not be drawn again.
    pub(crate) fn shows_look(&self, look: &EditedSheetLook) -> bool {
        self.look == Self::sheet_look(look) && (self.eye.still, self.grid) == (look.still, look.grid)
    }

    pub(crate) fn look_edited(&mut self, look: &EditedSheetLook) {
        (self.look, self.eye.still, self.grid) = (Self::sheet_look(look), look.still, look.grid);
    }

    /// The things at a place on the symbol, the likeliest first.
    pub(crate) fn things_at(&self, at: Point) -> Vec<Item> {
        let Some(scene) = &self.scene else { return vec![] };
        scene.pick(&self.view(), at, self.eye.near())
    }

    /// The things inside an area, or touching it.
    pub(crate) fn things_in(&self, area: Rect, touching: bool) -> Vec<Item> {
        self.scene
            .as_ref()
            .map_or_else(Vec::new, |scene| scene.pick_box(area, touching))
    }

    fn sheet_look(look: &EditedSheetLook) -> SheetLook {
        SheetLook {
            theme: look.theme.clone(),
            selected: look.selected.clone(),
            hovered: look.hovered,
            traced: None,
            flags: Arc::default(),
            faults: Arc::default(),
            marks: look.marks.clone(),
        }
    }
}
