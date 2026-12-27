//! A sheet being drawn, in place of the sheet of the design.

use std::sync::Arc;

use ecad_canvas::Frame;
use ecad_render::SheetView;

use super::{SheetDraw, whole};

impl SheetDraw {
    /// True while a step is on its way or on show, and the sheet itself has to wait for it.
    pub(super) fn film_goes_on(&mut self, frame: &Frame) -> bool {
        let is_on = self.film.go_on(self.eye.time(), frame.device, frame.queue);
        if let Some(reel) = self.film.reel() {
            self.eye.grows_to(whole(Some(reel.scene())));
        }
        is_on
    }

    /// What is selected, pointed at or found goes by the numbers of the design.
    pub(super) fn view_of_film(&self) -> SheetView {
        SheetView {
            light: None,
            selected: Default::default(),
            hovered: None,
            flags: Default::default(),
            marks: vec![],
            ..self.view()
        }
    }

    /// Whether the sheet is drawn as a whole, and not with an edit over it.
    pub(super) fn is_whole(&self) -> bool {
        self.scene
            .as_ref()
            .is_some_and(|scene| Arc::ptr_eq(scene.whole(), scene))
    }
}
