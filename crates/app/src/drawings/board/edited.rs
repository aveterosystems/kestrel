//! A footprint in the footprint editor: a small board of its own with every layer on show, changed step by step.

use std::sync::Arc;

use ecad_model::{LayerId, LayerSet, Point, Rect};
use ecad_render::{Grid, Item, LayerMode, Mark, Scene, Theme};

use crate::drawings::board::{BoardDraw, BoardLook, shown::Moment};

/// What the footprint editor shows over its footprint.
pub(crate) struct EditedLook {
    pub visible: LayerSet,
    pub active: LayerId,
    pub theme: Arc<Theme>,
    pub grid: Option<Grid>,
    pub selected: Arc<Vec<Item>>,
    pub hovered: Option<Item>,
    pub marks: Vec<Mark>,
    pub still: bool,
}

impl BoardDraw {
    /// Goes over to another version of the footprint once it is on the graphics card. The view stays where it is.
    pub(crate) fn show_edited(&mut self, scene: Arc<Scene>, version: u64) {
        let moment = Moment {
            scene,
            patch: None,
            changes: Arc::default(),
            carries: false,
            version,
        };
        self.shown.go_to(moment, Point::ZERO);
        self.look.version = version;
    }

    /// Brings an area into view at once, as when a footprint is opened.
    pub(crate) fn show_area(&mut self, area: Rect) {
        self.eye.show(area);
    }

    /// Whether `look` is what is drawn already, so that the canvas need not be drawn again.
    pub(crate) fn shows_look(&self, look: &EditedLook) -> bool {
        self.look == self.edited_look(look)
    }

    pub(crate) fn look_edited(&mut self, look: &EditedLook) {
        let look = self.edited_look(look);
        self.look_at(look);
    }

    /// The things at a place on the footprint, the likeliest first.
    pub(crate) fn things_at(&self, at: Point) -> Vec<Item> {
        self.pick(at)
    }

    /// The things inside an area, or touching it.
    pub(crate) fn things_in(&self, area: Rect, touching: bool) -> Vec<Item> {
        self.pick_box(area, touching)
    }

    fn edited_look(&self, look: &EditedLook) -> BoardLook {
        BoardLook {
            visible: look.visible,
            active: look.active,
            mode: LayerMode::All,
            front: 1.0,
            theme: look.theme.clone(),
            net_colours: None,
            grid: look.grid,
            names: true,
            part_names: true,
            unnamed: Arc::default(),
            flipped: false,
            selected: look.selected.clone(),
            hovered: look.hovered,
            traced: vec![],
            marks: look.marks.clone(),
            still: look.still,
            ..self.look.clone()
        }
    }
}
