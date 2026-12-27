//! The tracks of parts that are carried, which stay joined to them.

use std::sync::Arc;

use ecad_edit::{Item, Laying as Step};
use ecad_route::Attached;
use gpui::Context;

use super::picture::picture;
use crate::{
    drawings::Thing,
    workspace::{Workspace, editable},
};

/// How far the tracks of what is carried have got.
pub(super) enum Following {
    /// The board is still being made ready, and what is carried may have been let go already.
    Waiting {
        let_go: bool,
    },
    On(Box<Attached>),
}

impl Workspace {
    /// Takes the tracks of the parts that are carried along, or lets go of them.
    pub(crate) fn take_tracks_along(&mut self, cx: &mut Context<Self>) {
        self.routing.following = None;
        let is_known = self.design.demands.board.is_ok() && self.routing.fault != Some(self.editing.revision);
        let Some(carried) = &self.editing.carried else { return };
        let wants = is_known && carried.wants_tracks();
        let own = carried.own().to_vec();
        let mut whole = vec![];
        if wants {
            let Some(world) = self.ready_world(cx) else {
                self.routing.following = Some(Following::Waiting { let_go: false });
                return;
            };
            if let Some(attached) = Attached::to(world, &own, self.settings.routing.mode) {
                whole = attached.whole().to_vec();
                self.routing.following = Some(Following::On(Box::new(attached)));
            }
        }
        let base = self.editing.history().board().clone();
        if let Some(carried) = &mut self.editing.carried {
            carried.take_along(&base, whole);
        }
        self.lay_tracks_along(cx);
    }

    /// Lays the tracks to where the parts are now.
    pub(crate) fn lay_tracks_along(&mut self, cx: &mut Context<Self>) {
        let Some(carried) = &self.editing.carried else { return };
        let brought = match &mut self.routing.following {
            Some(Following::On(attached)) => {
                attached.move_to(carried.board(self.editing.history().board()), carried.by)
            }
            _ => Default::default(),
        };
        if self.editing.bring(brought) {
            self.editing.version += 1;
            self.patch_board(cx);
        }
    }

    /// How many vias that go along with what is carried have no room where they are now.
    pub(crate) fn vias_without_room(&self) -> usize {
        match (&self.routing.following, &self.editing.carried) {
            (Some(Following::On(attached)), Some(carried)) => {
                attached.vias_without_room(carried.board(self.editing.history().board()), carried.by)
            }
            _ => 0,
        }
    }

    /// Whether what is carried can only land once its tracks are there. It then lands by itself.
    pub(crate) fn lands_with_tracks(&mut self) -> bool {
        let Some(Following::Waiting { let_go }) = &mut self.routing.following else {
            return false;
        };
        *let_go = true;
        true
    }

    /// Whether it was let go, and stays where that was.
    pub(crate) fn has_let_go(&self) -> bool {
        matches!(self.routing.following, Some(Following::Waiting { let_go: true }))
    }

    /// Nothing is carried any more.
    pub(crate) fn forget_tracks_along(&mut self) {
        self.routing.following = None;
    }

    /// The board is ready, or never will be.
    pub(super) fn tracks_can_follow(&mut self, cx: &mut Context<Self>) {
        let Some(Following::Waiting { let_go }) = self.routing.following else {
            return;
        };
        self.take_tracks_along(cx);
        if let_go {
            self.land(cx);
        } else {
            self.carried_changed(cx);
        }
    }

    /// Whether tracks go along with parts from now on, and with those that are carried.
    pub(crate) fn switch_following(&mut self, cx: &mut Context<Self>) {
        let follows = match &self.editing.carried {
            Some(carried) => !carried.follows,
            None => self.settings.routing.leave_tracks,
        };
        self.choose_routing(cx, |choices| choices.leave_tracks = !follows);
        if let Some(carried) = &mut self.editing.carried {
            carried.follows = follows;
            self.take_tracks_along(cx);
            self.carried_changed(cx);
        }
        let now = if follows {
            "Tracks move with parts."
        } else {
            "Tracks stay when parts move."
        };
        self.flash(now, cx);
    }

    /// Shows the tracks that came along until the drawing of the board has them.
    pub(crate) fn tracks_have_landed(&mut self, laid: &ecad_route::Laid) {
        if !laid.tracks.is_empty() {
            self.routing.landed = Some((self.editing.version, Arc::new(picture(&[laid], 0, &[]))));
        }
    }

    /// The parts to drag for the command: the one under the pointer, or else those that are selected.
    pub(super) fn part_to_drag(&self) -> Option<Item> {
        let is_part = |item: &Item| matches!(item, Item::Footprint(_));
        let under = match self.pointer.over {
            Some(Thing::Board(item)) => Some(editable(item)).filter(is_part),
            _ => None,
        };
        under.or_else(|| self.selection.things().into_iter().find(is_part))
    }
}

/// What to say of tracks and vias that had no room where their part has landed.
pub(crate) fn without_room(tracks: usize, vias: usize) -> Option<String> {
    let tracks = match tracks {
        0 => None,
        1 => Some("1 track had no room and wasn't laid.".to_owned()),
        many => Some(format!("{many} tracks had no room and weren't laid.")),
    };
    let vias = match vias {
        0 => None,
        1 => Some("1 via of the part has no room here. Move the part or undo.".to_owned()),
        many => Some(format!(
            "{many} vias of the part have no room here. Move the part or undo."
        )),
    };
    let all: Vec<String> = tracks.into_iter().chain(vias).collect();
    (!all.is_empty()).then(|| all.join(" "))
}

/// The step that takes away the tracks which are laid anew.
pub(crate) fn taken_away(gone: &[Item]) -> ecad_edit::Command {
    ecad_edit::Command::Route {
        what: Step::DragTrack,
        remove: gone.to_vec(),
        add: vec![],
    }
}
