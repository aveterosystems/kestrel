//! The model of the footprint as it is now. Building it takes a moment, so it is done in the background.

use std::sync::Arc;

use ecad_make::body::{Body, Built, check, step};
use ecad_model::{Footprint, Layer};
use ecad_parts::Bench;
use ecad_render::{Scene, three::Library};
use gpui::{AppContext, Context};

use crate::{NAME, footprint_editor::FootprintEditor, workspace::Workspace};

/// What a version of the footprint was made into.
pub(super) struct Made {
    pub scene: Arc<Scene>,
    pub library: Library,
    /// Why the body can't be built, or what doesn't fit the footprint or its own total.
    pub wrong: Vec<String>,
    /// The body can't be built, so the scene is without it.
    has_failed: bool,
}

/// The STEP file of a body on its footprint, and what is wrong with it. The error says why there is none.
pub(super) fn built(body: &Body, footprint: &Footprint, layers: &[Layer]) -> Result<(String, Vec<String>), String> {
    let built = Built::of(body, footprint)?;
    let name = footprint.library.rsplit(':').next().unwrap_or_default();
    let wrong = check(body, &built, footprint, layers).err().unwrap_or_default();
    Ok((step(body, &built, name, NAME), wrong))
}

fn made(mut footprint: Arc<Footprint>, layers: &[Layer], body: Option<&Body>, at: usize, mut library: Library) -> Made {
    let (mut wrong, mut has_failed) = (vec![], false);
    if let (Some(body), Some(model)) = (body, footprint.models.get(at)) {
        match built(body, &footprint, layers) {
            Ok((file, found)) => {
                library.made.insert(model.path.clone(), file.into_bytes().into());
                wrong = found;
            }
            Err(why) => (wrong, has_failed) = (vec![why], true),
        }
        // Another shape must not stand in for a body that is empty or can't be built.
        if has_failed || body.parts().is_empty() {
            Arc::make_mut(&mut footprint).models.remove(at);
        }
    }
    Made {
        scene: Arc::new(Scene::build(&Bench::new(None, Some(&footprint)).board)),
        library,
        wrong,
        has_failed,
    }
}

impl Made {
    /// Keeps on show what there was before a change that can't be built.
    fn after(mut self, before: Option<Self>) -> Self {
        if let Some(before) = before.filter(|_| self.has_failed) {
            (self.scene, self.library) = (before.scene, before.library);
        }
        self
    }
}

impl FootprintEditor {
    /// What is wrong with the body, once that is known for the footprint as it is now.
    pub(super) fn wrong_with_body(&self) -> Option<&[String]> {
        let is_now = self.body.making == Some(self.history.version()) && self.body.work.is_none();
        Some(&self.body.made.as_ref().filter(|_| is_now)?.wrong)
    }
}

impl Workspace {
    /// Makes the model anew when the footprint has changed.
    pub(in crate::footprint_editor) fn build_body(&mut self, cx: &mut Context<Self>) {
        let library = self.design.library.clone();
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return;
        };
        let version = editor.history.version();
        if editor.body.making == Some(version) {
            return;
        }
        editor.body.making = Some(version);
        // Undo may have gone back to fewer models.
        let count = editor.history.footprint().models.len();
        editor.body.at = editor.body.at.min(count.saturating_sub(1));
        let (footprint, layers) = (editor.history.footprint().clone(), editor.history.layers().clone());
        let (body, at) = (editor.body().cloned(), editor.body.at);
        let work = cx.background_spawn(async move { made(footprint, &layers, body.as_deref(), at, library) });
        editor.body.work = Some(cx.spawn(async move |this, cx| {
            let made = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(editor) = this.footprint.open.as_deref_mut() else {
                    return;
                };
                // A later one is on its way.
                if editor.body.making != Some(version) {
                    return;
                }
                let made = made.after(editor.body.made.take());
                (editor.body.made, editor.body.work) = (Some(made), None);
                this.draw_body(cx);
                cx.notify();
            });
        }));
    }

    /// Makes it anew although the footprint is the same, as more is known of its model.
    pub(super) fn build_body_again(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.footprint.open.as_deref_mut() {
            editor.body.making = None;
        }
        self.build_body(cx);
    }
}
