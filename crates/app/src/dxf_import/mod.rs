//! Importing a DXF drawing onto a layer of the board, such as an outline or a mechanical drawing, as KiCad's File >
//! Import > Graphics does. The file is chosen first; a popover then asks for the layer, the unit, the scale, the
//! width of lines and where the drawing's origin goes, and the import is one step.
//!
//! What each entity of the drawing becomes is up to `ecad_dxf`.
//!
//! - `asking`: choosing the file and reading it, away from the window
//! - `popover`: the choices, and the import itself

mod asking;
mod popover;

use std::sync::Arc;

use ecad_dxf::{Dxf, Unit};
use ecad_model::{LayerId, MM, Nm, Point};

/// The drawing to import, and how. The choices stay for the next drawing.
pub(crate) struct DxfImport {
    drawing: Option<Arc<Dxf>>,
    /// The name of its file.
    name: String,
    /// `None` takes the one the file names.
    pub unit: Option<Unit>,
    pub scale: f64,
    /// Where the drawing's origin goes.
    pub offset: Point,
    /// Of lines whose drawing gives them no width.
    pub width: Nm,
    /// `None` is the board's outline.
    pub layer: Option<LayerId>,
}

impl Default for DxfImport {
    fn default() -> Self {
        Self {
            drawing: None,
            name: String::new(),
            unit: None,
            scale: 1.,
            offset: Point::ZERO,
            // As KiCad draws a board's outline.
            width: MM / 20,
            layer: None,
        }
    }
}
