//! Starting a body, and making a change to it.

use std::sync::Arc;

use ecad_edit::footprint::Command;
use ecad_make::body::{Body, Part, from_generic};
use ecad_model::Model3d;
use ecad_render::three::generic;
use gpui::Context;

use crate::{footprint_editor::FootprintEditor, workspace::Workspace};

/// What the path of a body starts with until it is saved.
const UNSAVED: &str = "unsaved:";

/// Whether a path stands for a body that is in no file.
pub(super) fn is_unsaved(path: &str) -> bool {
    path.starts_with(UNSAVED)
}

/// A model without an offset, turn or scale.
pub(super) fn model(path: Arc<str>) -> Model3d {
    Model3d {
        path,
        visible: true,
        opacity: 1.,
        offset: [0.; 3],
        scale: [1.; 3],
        rotate: [0.; 3],
    }
}

impl FootprintEditor {
    /// The body to begin with that is like the generic model, if there is one for this footprint.
    pub(super) fn generic_body(&self) -> Option<Body> {
        let footprint = self.history.footprint();
        let layers = self.history.layers();
        Some(from_generic(&generic(footprint, layers)?, footprint, layers))
    }
}

impl Workspace {
    /// Goes over to a new body, in place of the model that is looked at.
    pub(super) fn start_body(&mut self, body: Body, cx: &mut Context<Self>) {
        let done = self.put_body(body, None, true, cx);
        self.body_done(done, cx);
        self.show_body(true, cx);
    }

    /// Changes the body, and selects what the change gives. Nothing is done if that says why it can't be.
    pub(super) fn change_solids(
        &mut self,
        change: impl FnOnce(&mut Body) -> Result<Option<Part>, String>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let now = self.footprint.open.as_deref().and_then(FootprintEditor::body);
        let now = now.ok_or("There's no body to change any more.")?.clone();
        let mut body = (*now).clone();
        let part = change(&mut body)?;
        if body == *now {
            return Ok(());
        }
        self.put_body(body, part, false, cx)
    }

    /// The same for something that can always be done.
    pub(super) fn edit_body(&mut self, change: impl FnOnce(&mut Body) -> Option<Part>, cx: &mut Context<Self>) {
        let done = self.change_solids(|body| Ok(change(body)), cx);
        self.body_done(done, cx);
    }

    /// Copies a part of the body or takes it away.
    pub(in crate::footprint_editor) fn copy_or_remove(&mut self, is_copy: bool, part: Part, cx: &mut Context<Self>) {
        self.edit_body(
            |body| {
                if is_copy {
                    return body.copy(part);
                }
                body.remove(part);
                None
            },
            cx,
        );
    }

    fn put_body(&mut self, body: Body, part: Option<Part>, is_new: bool, cx: &mut Context<Self>) -> Result<(), String> {
        let editor = self.footprint.open.as_deref_mut().ok_or("No footprint is open.")?;
        editor.body.count += 1;
        let path: Arc<str> = format!("{UNSAVED}{}", editor.body.count).into();
        editor.body.known.insert(path.clone(), body.into());
        editor.body.part = part;
        // Where the user has moved the model to stays when only its body changes.
        let now = editor.model().filter(|_| !is_new).cloned();
        let model = Model3d {
            path: path.clone(),
            ..now.unwrap_or_else(|| model(path))
        };
        self.put_model(Some(model), cx)
    }

    /// Puts a model in place of the one that is looked at, or takes that away.
    pub(super) fn put_model(&mut self, model: Option<Model3d>, cx: &mut Context<Self>) -> Result<(), String> {
        let editor = self.footprint.open.as_deref_mut().ok_or("No footprint is open.")?;
        let mut models = editor.history.footprint().models.clone();
        let at = editor.body.at.min(models.len());
        models.splice(at..(at + 1).min(models.len()), model);
        editor.body.at = at.min(models.len().saturating_sub(1));
        self.apply_to_footprint(&Command::Models(models), cx)
    }

    /// Says why something couldn't be done.
    pub(super) fn body_done(&mut self, done: Result<(), String>, cx: &mut Context<Self>) {
        if let Err(why) = done {
            self.flash(why, cx);
        }
    }
}
