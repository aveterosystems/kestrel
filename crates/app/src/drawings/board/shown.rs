//! What there is of the board to draw: its scene, and what has changed since that was made. A new one takes a few
//! frames to get onto the graphics card, and until then the one before stays on show, exactly as it was.

use std::sync::Arc;

use ecad_canvas::{Fade, Frame};
use ecad_edit::Change;
use ecad_model::Point;
use ecad_render::{GpuPatch, GpuScene, Item, Patch, Scene};

use crate::{
    drawings::{board::SharedBoardOnCard, card::Card},
    workspace::{drawn, editable},
};

/// The board at one moment.
#[derive(Clone)]
pub(crate) struct Moment {
    pub scene: Arc<Scene>,
    pub patch: Option<Arc<Patch>>,
    /// What led from the board of the scene to that of the patch.
    pub changes: Arc<Vec<Change>>,
    /// Some of the patch goes with the pointer.
    pub carries: bool,
    /// Goes up with every change, and with every turn of what is carried. Numbers of items hold for one of them.
    pub version: u64,
}

/// A moment that is on the graphics card, with the marks that were last drawn on it.
struct OnCard {
    moment: Moment,
    scene: Arc<GpuScene>,
    patch: Option<Arc<GpuPatch>>,
    /// How far what is carried is from its place.
    moved: Point,
    marked: Marked,
}

/// What is outlined: what is selected, and what is under the pointer.
type Marked = (Arc<Vec<Item>>, Option<Item>);

/// What is wanted, and what is on show for it.
pub(super) struct Shown {
    pub wanted: Moment,
    moved: Point,
    /// What happened to the board after the moment that is wanted. The next one is still being made.
    since: Vec<Change>,
    /// The patch of the moment that is wanted, on its way to the graphics card.
    coming: Option<Card<Arc<GpuPatch>>>,
    on_card: Option<OnCard>,
}

impl Shown {
    /// `version` is that of the board the scene was made from.
    pub(super) fn new(scene: Arc<Scene>, version: u64) -> Self {
        let wanted = Moment {
            scene,
            patch: None,
            changes: Arc::default(),
            carries: false,
            version,
        };
        Self {
            wanted,
            moved: Point::ZERO,
            since: vec![],
            coming: None,
            on_card: None,
        }
    }

    /// Goes over to another moment as soon as it is on the graphics card.
    pub(super) fn go_to(&mut self, moment: Moment, moved: Point) {
        (self.wanted, self.moved) = (moment, moved);
        self.since.clear();
        self.coming = None;
    }

    /// The board has changed, and the moment that shows it will follow.
    pub(super) fn changed(&mut self, change: Change) {
        self.since.push(change);
    }

    /// Moves what is carried.
    pub(super) fn carry(&mut self, by: Point) {
        if !self.wanted.carries {
            return;
        }
        self.moved = by;
        if let Some(on) = self.on_card.as_mut().filter(|on| on.moment.is(&self.wanted)) {
            on.moved = by;
        }
    }

    /// Everything is made anew for another graphics card.
    pub(super) fn forget_card(&mut self) {
        (self.coming, self.on_card) = (None, None);
    }

    /// Takes over what has got onto the graphics card. True while something is still on its way there.
    /// New copper fades in there.
    pub(super) fn settle(&mut self, frame: &mut Frame, loaded: &SharedBoardOnCard) -> bool {
        if let Some(on) = &mut self.on_card
            && on.moment.is(&self.wanted)
        {
            on.moment = self.wanted.clone();
            return false;
        }
        let same = self
            .on_card
            .as_ref()
            .filter(|on| Arc::ptr_eq(&on.moment.scene, &self.wanted.scene));
        let scene = match same {
            Some(on) => on.scene.clone(),
            None => match loaded.borrow_mut().scene(frame, &self.wanted.scene) {
                Card::Here(scene) => scene.clone(),
                other => return matches!(other, Card::Waiting(_)),
            },
        };
        let mut patch = None;
        if let Some(wanted) = &self.wanted.patch {
            let card = self.coming.get_or_insert_with(|| {
                let (device, queue, wanted) = (frame.device.clone(), frame.queue.clone(), wanted.clone());
                Card::make(move || {
                    let made = GpuPatch::new(&device, &queue, wanted);
                    made.map(Arc::new).map_err(|e| e.to_string())
                })
            });
            card.poll();
            match card {
                Card::Waiting(_) => return true,
                Card::Here(made) => patch = Some(made.clone()),
                // Then the scene stands without it until there is a new one.
                Card::Failed(_) => {}
            }
        }
        self.coming = None;
        if self
            .on_card
            .as_ref()
            .is_some_and(|on| self.wanted.has_new_copper(&on.moment))
        {
            frame.fade = Fade::Begin;
        }
        self.on_card = Some(OnCard {
            moment: self.wanted.clone(),
            scene,
            patch,
            moved: self.moved,
            marked: Marked::default(),
        });
        false
    }

    /// The scene on show, once there is one.
    pub(super) fn scene(&self) -> Option<Arc<GpuScene>> {
        self.on_card.as_ref().map(|on| on.scene.clone())
    }

    /// Whether the board as it is now is on show, drawn as a whole.
    pub(super) fn is_whole(&self) -> bool {
        let is_shown = |on: &OnCard| on.moment.is(&self.wanted) && on.patch.is_none();
        self.since.is_empty() && self.on_card.as_ref().is_some_and(is_shown)
    }

    /// Draws another board, and until that is there still the one that was.
    pub(super) fn replace(&mut self, scene: Arc<Scene>, version: u64) {
        let on_card = self.on_card.take();
        *self = Self::new(scene, version);
        self.on_card = on_card;
    }

    /// The version of the board on show, once there is one.
    pub(super) fn version(&self) -> Option<u64> {
        self.on_card.as_ref().map(|on| on.moment.version)
    }

    /// The patch on show, and how far what is carried is from its place.
    pub(super) fn patch(&self) -> (Option<Arc<GpuPatch>>, Point) {
        let on = self.on_card.as_ref();
        on.map_or((None, Point::ZERO), |on| (on.patch.clone(), on.moved))
    }

    /// What to outline. Numbers of another moment would name other things, so then it is what it was.
    pub(super) fn mark(&mut self, version: u64, now: Marked) -> Marked {
        let Some(on) = &mut self.on_card else { return now };
        if on.moment.version == version {
            on.marked = now;
        }
        on.marked.clone()
    }

    /// Whether something worked out for a scene fits what is on show. What has changed since is not in it.
    pub(super) fn is_of(&self, scene: &Arc<Scene>) -> bool {
        let on = self.on_card.as_ref().map_or(&self.wanted, |on| &on.moment);
        Arc::ptr_eq(&on.scene, scene) && on.patch.is_none()
    }

    /// Finds things with `scene` alone or `patch`, and gives them the numbers they have on the board now.
    pub(super) fn find(
        &self,
        scene: impl FnOnce(&Scene) -> Vec<Item>,
        patch: impl FnOnce(&Scene, &Patch, &dyn Fn(Item) -> Option<Item>) -> Vec<Item>,
    ) -> Vec<Item> {
        let moment = &self.wanted;
        let found = match &moment.patch {
            None => scene(&moment.scene),
            Some(p) => patch(&moment.scene, p, &|i| follow(&moment.changes, i)),
        };
        found
            .into_iter()
            .filter_map(|i| i.follow(|i| follow(&self.since, i)))
            .collect()
    }
}

impl Moment {
    /// Whether it is drawn from the same things.
    fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.scene, &other.scene)
            && self.patch.as_ref().map(Arc::as_ptr) == other.patch.as_ref().map(Arc::as_ptr)
    }

    /// Whether nothing is other than it was a moment `before` but the copper of areas.
    fn has_new_copper(&self, before: &Self) -> bool {
        let known = before.changes.len();
        let since = self.changes.get(known..).unwrap_or_default();
        Arc::ptr_eq(&self.scene, &before.scene) && !since.is_empty() && since.iter().all(Change::is_only_copper)
    }
}

/// The number a whole item has after some changes.
pub(crate) fn follow(changes: &[Change], item: Item) -> Option<Item> {
    let to = changes.iter().try_fold(editable(item), |i, c| c.follow(i));
    to.map(drawn)
}
