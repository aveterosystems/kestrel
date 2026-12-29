//! How a sheet is looked at.

use std::sync::Arc;

use ecad_nets::{Item, Net};

use super::{SheetFault, SheetLight, SheetTheme};
use crate::{
    camera::{Camera, Grid},
    flat::{flags::Flags, marks::Mark},
};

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
    /// The net whose wires and pins stand out, for the one under the pointer. One that is lit already stays so.
    pub traced: Option<Net>,
    /// Where something is wrong.
    pub flags: Arc<Flags>,
    /// What has a wavy line under it once the sheet is near enough.
    pub faults: Arc<Vec<SheetFault>>,
    pub marks: Vec<Mark>,
    /// Seconds on any clock, for movement. `None` shows how everything ends up, as reduced motion wants.
    pub time: Option<f64>,
}

impl SheetView {
    /// The dark theme with nothing lit.
    pub fn new(camera: Camera) -> Self {
        Self {
            camera,
            pixel_ratio: 1.0,
            theme: Arc::new(SheetTheme::dark()),
            grid: None,
            light: None,
            selected: Arc::default(),
            hovered: None,
            traced: None,
            flags: Arc::default(),
            faults: Arc::default(),
            marks: vec![],
            time: None,
        }
    }
}
