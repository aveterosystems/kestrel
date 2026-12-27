//! A drawing of the design being made: parts glide to their places, copper and wires grow. It is drawn in place of the
//! design itself, so that whoever watches the assistant at work sees its draft and has their own design untouched.
//!
//! - this file: going from one step to the next, in time with the drawing's clock
//! - `board`, `sheet`: a step on either, ready to draw at any moment of it
//! - `playing`: asking for steps, from one state of the design to another
//! - `joins`: the connections still to route while parts move and nets are laid

mod board;
mod joins;
mod playing;
mod sheet;

use ecad_canvas::wgpu::{Device, Queue};

pub(crate) use board::BoardReel;
use board::BoardStep;
pub(crate) use playing::Snapshot;
pub(crate) use sheet::SheetReel;
use sheet::SheetStep;

use crate::drawings::card::Card;

/// A step made ready to be drawn.
pub(crate) trait Reel: Sized + Send + 'static {
    /// What it is made of: a state of the design, and the one after it.
    type Step: Send + 'static;

    /// Runs away from the interface.
    fn make(step: Self::Step, device: &Device, queue: &Queue) -> Result<Self, String>;

    /// One step in place of two, from before the first to after the second.
    fn joined(first: Self::Step, second: Self::Step) -> Self::Step;

    /// Has it drawn as it is after so many seconds, or as soon after as it is ready.
    fn go_to(&mut self, seconds: f64, device: &Device, queue: &Queue);

    /// Whether what is drawn is the state it ends at.
    fn is_over(&self) -> bool;
}

/// Steps, one shown after the other. Without any it is empty, and the design is drawn itself.
pub(crate) struct Film<R: Reel> {
    /// What is on show, and what the clock said when it began.
    on: Option<(R, f64)>,
    coming: Option<Card<R>>,
    asked: Option<R::Step>,
    /// The design is as far as the last step, so its own drawing takes over from there.
    is_last: bool,
    /// Whether the picture on show has just become the end of a step.
    has_arrived: bool,
}

impl<R: Reel> Default for Film<R> {
    fn default() -> Self {
        Self {
            on: None,
            coming: None,
            asked: None,
            is_last: false,
            has_arrived: false,
        }
    }
}

impl<R: Reel> Film<R> {
    /// Shows a step after those there are. Whoever is quicker than the film has steps joined into one. What is on show
    /// stays until the step can begin.
    pub(crate) fn show(&mut self, step: R::Step) {
        self.is_last = false;
        self.asked = Some(match self.asked.take() {
            Some(first) => R::joined(first, step),
            None => step,
        });
    }

    /// Nothing comes after what there is, as the design itself is as far.
    pub(crate) fn finish(&mut self) {
        self.is_last = true;
    }

    /// Shows the design again, though not all of the film may have been seen.
    pub(crate) fn drop_all(&mut self) {
        *self = Self::default();
    }

    /// The same if the design is as far, so that whoever goes on with it doesn't have to wait.
    pub(crate) fn skip(&mut self) {
        if self.is_last {
            self.drop_all();
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.on.is_none() && !self.is_waiting()
    }

    /// Goes on with the film. `clock` is `None` where nothing is to move, and then each step is at its end at once.
    /// False once all of it has been shown.
    pub(crate) fn go_on(&mut self, clock: Option<f64>, device: &Device, queue: &Queue) -> bool {
        if self.coming.is_none()
            && let Some(step) = self.asked.take()
        {
            let (device, queue) = (device.clone(), queue.clone());
            self.coming = Some(Card::make(move || R::make(step, &device, &queue)));
        }
        let was_moving = self.is_moving();
        if let Some((reel, began)) = &mut self.on {
            reel.go_to(clock.map_or(f64::INFINITY, |now| now - *began), device, queue);
        }
        self.has_arrived = was_moving && !self.is_moving();
        if !self.is_moving() {
            self.change_reel(clock.unwrap_or_default());
        }
        self.is_waiting() || self.is_moving()
    }

    /// Whether the picture on show has just become the end of a step, with the copper areas as they are by then.
    pub(crate) fn has_arrived(&self) -> bool {
        self.has_arrived
    }

    fn is_moving(&self) -> bool {
        self.on.as_ref().is_some_and(|(reel, _)| !reel.is_over())
    }

    fn change_reel(&mut self, clock: f64) {
        let Some(mut coming) = self.coming.take() else { return };
        coming.poll();
        match coming {
            Card::Here(reel) => {
                self.has_arrived |= reel.is_over();
                self.on = Some((reel, clock));
            }
            Card::Waiting(_) => self.coming = Some(coming),
            // Then the step before it stays on show until there is another.
            Card::Failed(_) => {}
        }
    }

    /// What is on show. `None` until the first step is ready.
    pub(crate) fn reel(&self) -> Option<&R> {
        self.on.as_ref().map(|(reel, _)| reel)
    }

    fn is_waiting(&self) -> bool {
        self.coming.is_some() || self.asked.is_some()
    }

    /// Has the drawing of the design take over if that `is_ready` to go on from the last step. True when it does.
    pub(crate) fn hand_over(&mut self, is_ready: bool) -> bool {
        let is_over = self.is_last && is_ready && !self.is_empty();
        if is_over {
            self.drop_all();
        }
        is_over
    }
}
