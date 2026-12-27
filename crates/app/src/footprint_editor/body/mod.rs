//! The 3D body of the footprint that is open: made of solids by hand, from the generic model or from nothing, or a file
//! that is chosen. Each change is a step of the footprint's own history, so undo takes it back.
//!
//! - `steps`: starting a body, and making a change to it
//! - `building`: the model of the footprint as it is now, made in the background, and what is wrong with it
//! - `canvas`: the 3D drawing that takes the place of the footprint, and the switch between the two
//! - `section`: the body in the properties panel; `boxes`: what is typed there; `choices`: what is chosen from lists
//! - `files`: choosing a model's file, reading a body back from one, and saving the body beside the footprint

mod boxes;
mod building;
mod canvas;
mod choices;
mod files;
mod section;
mod steps;
#[cfg(test)]
mod tests;

use std::{collections::HashMap, sync::Arc};

use ecad_make::body::{Body, Part};
use ecad_model::Model3d;
use gpui::Task;

use crate::{editing::typed::TypedBoxes, footprint_editor::FootprintEditor, parts::Stage};
use boxes::BodyField;
use building::Made;

/// The bodies of the footprint that is open, and what shows them.
#[derive(Default)]
pub(crate) struct BodyEditing {
    /// By the path that its model has in the footprint. A body that is in no file yet has a path of its own for each
    /// change, by which undo finds the one before.
    known: HashMap<Arc<str>, Arc<Body>>,
    /// How many were made here.
    count: usize,
    /// Which of the footprint's models is looked at.
    at: usize,
    /// The solid, cut-out or pins that are selected.
    part: Option<Part>,
    boxes: TypedBoxes<BodyField, u64>,
    /// The model is on show in place of the footprint.
    pub is_shown: bool,
    /// Made when the model is first shown.
    pub stage: Option<Stage>,
    /// What the footprint was made into last.
    made: Option<Made>,
    /// The version that is made, or was, and the work.
    making: Option<u64>,
    work: Option<Task<()>>,
    reading: Option<Task<()>>,
}

impl FootprintEditor {
    /// The model that is looked at.
    fn model(&self) -> Option<&Model3d> {
        self.history.footprint().models.get(self.body.at)
    }

    /// Its body, if it was made of solids here or by the assistant.
    fn body(&self) -> Option<&Arc<Body>> {
        self.body.known.get(&self.model()?.path)
    }

    /// What is selected of the body, if it is still there.
    fn body_part(&self) -> Option<Part> {
        let body = self.body()?;
        self.body.part.filter(|part| body.parts().contains(part))
    }
}
