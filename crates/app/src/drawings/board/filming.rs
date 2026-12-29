//! The board being made, drawn in place of the board of the design.

use ecad_canvas::Frame;
use ecad_model::Point;
use ecad_render::View;

use super::BoardDraw;
use crate::drawings::film::BoardReel;

impl BoardDraw {
    /// True while a step is on its way or on show, and the drawing of the design has to wait for it.
    pub(super) fn film_goes_on(&mut self, frame: &Frame) -> bool {
        let is_on = self.film.go_on(self.eye.time(), frame.device, frame.queue);
        if let Some(reel) = self.film.reel() {
            self.eye.grows_to(reel.outline());
        }
        is_on
    }

    /// The view of a step. What is selected, pointed at or found goes by the numbers of the design.
    pub(super) fn view_of(&self, reel: &BoardReel) -> View {
        View {
            patch: reel.patch(),
            moved: Point::ZERO,
            light: None,
            painting: None,
            selected: Default::default(),
            hovered: None,
            flags: Default::default(),
            pulled: Point::ZERO,
            marks: vec![],
            laying: None,
            shading: None,
            ratsnest: match self.look.shows_ratsnest {
                true => reel.ratsnest(),
                false => Default::default(),
            },
            ..self.view()
        }
    }
}
