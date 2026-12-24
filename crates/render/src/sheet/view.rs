//! How a sheet is looked at, and its colours.

use std::sync::Arc;

use ecad_nets::Item;

use super::SheetLight;
use crate::view::{Camera, Colour, Grid, Mark, rgb};

/// Every colour of a sheet. The two built-in ones come from the approved mockup.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetTheme {
    pub ground: Colour,
    pub grid: Colour,
    /// The frame and title block, and the letters along the edge.
    pub frame: Colour,
    pub zone: Colour,
    /// References, pin names and names of sheets.
    pub ink: Colour,
    /// Values, pin numbers and plain text.
    pub quiet: Colour,
    /// Lines and shapes that are not part of a symbol.
    pub graphic: Colour,
    /// The lines and the inside of a symbol.
    pub line: Colour,
    pub body: Colour,
    pub wire: Colour,
    pub bus: Colour,
    /// Lit nets, and whatever is selected.
    pub gold: Colour,
    /// Crosses over parts that are not fitted.
    pub error: Colour,
    /// The box that selects.
    pub action: Colour,
}

impl SheetTheme {
    pub fn dark() -> Self {
        Self {
            ground: rgb(0x121418),
            grid: rgb(0x6a7078),
            frame: rgb(0x2c2f33),
            zone: rgb(0x90949a),
            ink: rgb(0xedeef0),
            quiet: rgb(0xb6b9bf),
            graphic: rgb(0x5d6268),
            line: rgb(0xc5a26a),
            body: rgb(0x201e1a),
            wire: rgb(0x57c785),
            bus: rgb(0x7f9cf5),
            gold: rgb(0xf0b93a),
            error: rgb(0xff7f6b),
            action: rgb(0xf0b93a),
        }
    }

    pub fn light() -> Self {
        Self {
            ground: rgb(0xfbfcfe),
            grid: rgb(0x9aa1ab),
            frame: rgb(0xd2d6db),
            zone: rgb(0x5c6169),
            ink: rgb(0x16181c),
            quiet: rgb(0x43474e),
            graphic: rgb(0x9da2a9),
            line: rgb(0x7d4a1c),
            body: rgb(0xfff8d6),
            wire: rgb(0x177245),
            bus: rgb(0x2f45b5),
            gold: rgb(0xe0a21a),
            error: rgb(0xb3261e),
            action: rgb(0xb98412),
        }
    }
}

/// Everything about a picture but the sheet itself. Changing any of it is cheap.
#[derive(Clone, Debug)]
pub struct SheetView {
    /// Never flipped: a sheet has no other side.
    pub camera: Camera,
    /// Real pixels for each one the user counts in, for line widths and letters.
    pub pixel_ratio: f32,
    pub theme: Arc<SheetTheme>,
    pub grid: Option<Grid>,
    /// The lit nets, from [`SheetScene::light`](super::SheetScene::light).
    pub light: Option<Arc<SheetLight>>,
    pub selected: Arc<Vec<Item>>,
    pub hovered: Option<Item>,
    pub marks: Vec<Mark>,
    /// Seconds on any clock, for movement. `None` shows how everything ends up, as reduced motion wants.
    pub time: Option<f64>,
}

impl SheetView {
    pub fn new(camera: Camera) -> Self {
        Self {
            camera,
            pixel_ratio: 1.0,
            theme: Arc::new(SheetTheme::dark()),
            grid: None,
            light: None,
            selected: Arc::default(),
            hovered: None,
            marks: vec![],
            time: None,
        }
    }
}
