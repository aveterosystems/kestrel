//! Keeping up with edits: the board before stays on show until all of the new one is on the graphics card.

use std::sync::Arc;

use ecad_canvas::{Fade, Frame};
use ecad_edit::{Change, Item as Edited};
use ecad_render::{
    Item, Scene,
    three::{GpuScene, Library, Scene as Scene3},
};

use crate::drawings::{
    board::{SharedBoardOnCard, shown::follow},
    board_3d::{
        Board3dDraw,
        draw::{Made, Stage},
    },
    card::{Card, Loaded},
};

/// A newer state of the board, on its way to the graphics card.
pub(super) struct Next {
    scene: Arc<Scene>,
    loaded: Loaded<Scene, Made>,
    /// What has changed since its scene was made.
    since: Vec<Change>,
}

impl Board3dDraw {
    /// Notes a change that is not on show yet.
    pub(crate) fn changed(&mut self, change: &Change) {
        self.since.push(change.clone());
        if let Some(next) = &mut self.next {
            next.since.push(change.clone());
        }
    }

    /// Goes over to a new scene of the same board, at once if nobody is looking.
    pub(crate) fn go_to(&mut self, scene: Arc<Scene>) {
        let next = Next {
            scene,
            loaded: Loaded::default(),
            since: vec![],
        };
        if matches!(self.stage, Stage::Hidden) || self.loaded.here().is_none() {
            self.take(next);
        } else {
            self.next = Some(next);
        }
    }

    fn take(&mut self, next: Next) {
        (self.scene, self.loaded, self.since) = (next.scene, next.loaded, next.since);
        self.next = None;
        self.mark();
    }

    /// Takes over the marks of the look. After a change their numbers are of a board that is not on show yet.
    pub(super) fn mark(&mut self) {
        if self.since.is_empty() {
            self.marked = (self.look.selected.clone(), self.look.hovered);
        }
    }

    /// Takes over the next board once it is there with all its models. True while it is on its way.
    pub(super) fn settle(&mut self, frame: &mut Frame) -> bool {
        let Some(next) = &mut self.next else { return false };
        let whole = match on_card(&mut next.loaded, &next.scene, &self.library, &self.shared, frame) {
            Ok(made) => made.poll(),
            Err(waiting) => return waiting,
        };
        if whole && let Some(next) = self.next.take() {
            self.take(next);
            if !self.look.still {
                frame.fade = Fade::Begin;
            }
        }
        !whole
    }

    /// The number that something on show has on the board now.
    pub(super) fn now(&self, item: Item) -> Option<Item> {
        item.follow(|i| follow(&self.since, i))
    }

    /// The number that a part had on the board that is on show.
    pub(super) fn part_then(&self, part: usize) -> Option<u32> {
        let back = |i: Edited, c: &Change| c.reversed().follow(i);
        match self.since.iter().rev().try_fold(Edited::Footprint(part as u32), back)? {
            Edited::Footprint(n) => Some(n),
            _ => None,
        }
    }
}

/// What there is on the graphics card for a scene, or else whether it is on its way there.
pub(super) fn on_card<'a>(
    loaded: &'a mut Loaded<Scene, Made>,
    scene: &Arc<Scene>,
    library: &Library,
    shared: &SharedBoardOnCard,
    frame: &Frame,
) -> Result<&'a mut Made, bool> {
    let mut flat = None;
    if !loaded.holds(frame.device, scene) {
        flat = match shared.borrow_mut().scene(frame, scene) {
            Card::Here(made) => Some(made.clone()),
            other => return Err(matches!(other, Card::Waiting(_))),
        };
    }
    let library = library.clone();
    let card = loaded.get(frame.device, scene, move |device, scene| {
        let flat = flat.ok_or("The flat board is missing.")?;
        let mut solid = GpuScene::new(device, Arc::new(Scene3::build(scene)), flat);
        solid.load(device, library, || {});
        Ok(Made::new(solid))
    });
    match card {
        Card::Here(made) => Ok(made),
        other => Err(matches!(other, Card::Waiting(_))),
    }
}
