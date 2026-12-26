//! The 3D models of the parts: the STEP file each footprint names, copied in once and placed as often as it is used,
//! or Kestrel's own model of the package when that file cannot be found or read.

use std::{collections::HashMap, sync::Arc};

use ecad_model::{Board, Footprint, Model3d};
use ecad_render::three::{Library, generic, place};
use ecad_step::{Part, Writer};

use crate::frame::Frame;

/// Puts the models of the parts in place.
pub(crate) struct Parts<'a> {
    pub board: &'a Board,
    pub library: &'a Library,
    pub frame: &'a Frame,
    /// Where parts stand, above and below, as the 3D view measures it.
    pub lands: [f64; 2],
    /// The parts of each file copied so far, or why it could not be.
    pub copied: HashMap<Arc<str>, Result<Vec<Part>, String>>,
    pub notes: Vec<String>,
}

impl Parts<'_> {
    /// Places the models of one footprint.
    pub fn add(&mut self, writer: &mut Writer, footprint: &Footprint) {
        let name = footprint.reference();
        let mut missing = vec![];
        for model in footprint.models.iter().filter(|m| m.visible && m.opacity > 0.0) {
            let parts = self
                .copied
                .entry(model.path.clone())
                .or_insert_with(|| {
                    let data = self.library.data(&model.path)?;
                    writer.copy(&data).map_err(|e| e.to_string())
                })
                .clone();
            match parts {
                Ok(parts) => {
                    if model.scale.iter().any(|s| (s - 1.0).abs() > 1e-6) {
                        self.notes.push(format!(
                            "{name}: its model is scaled, which a STEP file cannot hold, so it is at its own size."
                        ));
                    }
                    let to = self
                        .frame
                        .model(place(footprint, &unscaled(model), self.frame.origin, self.lands));
                    parts.into_iter().for_each(|part| writer.place(part, name, to));
                }
                Err(why) => missing.push(why),
            }
        }
        if missing.is_empty() {
            return;
        }
        if !self.add_generic(writer, footprint) {
            self.notes.push(format!(
                "{name}: {} No generic model fits it either.",
                missing.join(" ")
            ));
        }
    }

    /// Kestrel's own model of the package, where a model with no offset, turn or scale would stand. Whether there is
    /// one.
    fn add_generic(&mut self, writer: &mut Writer, footprint: &Footprint) -> bool {
        let Some(generic) = generic(footprint, &self.board.layers) else {
            return false;
        };
        let plain = Model3d {
            path: Arc::from(""),
            visible: true,
            opacity: 1.0,
            offset: [0.0; 3],
            scale: [1.0; 3],
            rotate: [0.0; 3],
        };
        let name = footprint.reference();
        let part = writer.part(generic.family.name());
        if !writer.mesh(part, &generic.mesh()) {
            return false;
        }
        let to = self
            .frame
            .model(place(footprint, &plain, self.frame.origin, self.lands));
        writer.place(part, name, to);
        true
    }
}

/// The model at its own size, as a STEP file can only turn and move what it places.
fn unscaled(model: &Model3d) -> Model3d {
    Model3d {
        scale: [1.0; 3],
        ..model.clone()
    }
}
