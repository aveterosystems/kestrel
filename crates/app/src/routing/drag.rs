//! Dragging a track or a via that is there, with everything that is joined to it kept joined and every rule kept.

use ecad_edit::{Groups, Item, Outcome};
use ecad_model::{Point, TrackShape};
use ecad_route::{Clash, Drag, DragOptions, Dragged};
use gpui::Context;

use super::{
    UnderWay,
    picture::{picture, without},
    ready::Wish,
};
use crate::{
    drawings::{DrawingId, Thing},
    editing::places::{distance, snapped},
    workspace::{Selection, Workspace, editable},
};

/// What a drag begins with, and what ends it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Taking {
    /// The button that is down, until it is let go.
    Held,
    /// Taken up as it is, until the next click.
    Carried,
    /// The corner that a break makes in a track, until the next click.
    Broken,
}

/// What is being dragged, and what the router said of it last.
pub(super) struct Dragging {
    pub drag: Drag,
    pub now: Dragged,
    pub in_the_way: Vec<Clash>,
    pub taking: Taking,
    /// The board without what goes.
    pub hidden: Option<Outcome>,
    at: Point,
}

impl Workspace {
    /// Whether a press on something drags it with the router: one track or via that is not part of more.
    // shortcut: a track of a group that a drag beside it lays again leaves the group, until steps of the router keep it
    pub(crate) fn is_for_router(&self, thing: Item) -> bool {
        let selected = self.selection.things();
        matches!(thing, Item::Track(_) | Item::Via(_))
            && !(selected.len() > 1 && selected.contains(&thing))
            && self.is_alone(thing)
            && self.design.demands.board.is_ok()
    }

    /// Whether it is in no group. The router lays other tracks for those that it drags, and they would not be in it.
    fn is_alone(&self, thing: Item) -> bool {
        Groups::on(&self.design.board).outermost(thing, None).is_none()
    }

    /// Drags a track or via from a place on it.
    pub(crate) fn drag_with_router(&mut self, thing: Item, at: Point, taking: Taking, cx: &mut Context<Self>) {
        self.pointer.clicked = Some((DrawingId::Board, at));
        self.select(Selection::of([thing]), false, cx);
        if self.ready_world(cx).is_some() {
            self.begin_drag(at, taking, cx);
        } else {
            let (from, to) = (at, at);
            self.routing.wish = Some(Wish::Drag {
                from,
                to,
                taking,
                let_go: false,
            });
        }
    }

    pub(super) fn begin_drag(&mut self, at: Point, taking: Taking, cx: &mut Context<Self>) {
        let Some(world) = self.ready_world(cx) else { return };
        let layer = match self.selection.things()[..] {
            [Item::Track(n)] => self.design.board.tracks.get(n as usize).map(|track| track.layer),
            _ => None,
        };
        let options = DragOptions {
            layer: layer.unwrap_or(self.active_layer()),
            mode: self.settings.routing.mode,
            reach: self.aim(cx).0,
        };
        let begun = match taking {
            Taking::Broken => Drag::broken(world, at, options),
            Taking::Held | Taking::Carried => Drag::start(world, at, options),
        };
        match begun {
            Ok(drag) => {
                self.pointer.over = None;
                let dragging = Dragging {
                    drag,
                    now: Dragged::default(),
                    in_the_way: vec![],
                    taking,
                    hidden: None,
                    at,
                };
                self.routing.now = Some(UnderWay::Drag(Box::new(dragging)));
            }
            Err(why) => {
                // The button may still be down, and drags nothing any more.
                self.drag = self.drag.take().filter(|_| taking != Taking::Held);
                self.flash(why.to_string(), cx);
            }
        }
    }

    /// Whether the button that is down drags something with the router.
    pub(crate) fn router_is_held(&self) -> bool {
        match (self.routing.dragging(), &self.routing.wish) {
            (Some(dragging), _) => dragging.taking == Taking::Held,
            (None, Some(Wish::Drag { taking, let_go, .. })) => *taking == Taking::Held && !let_go,
            _ => false,
        }
    }

    /// Whether something goes with the pointer until the next click.
    pub(crate) fn drags_until_click(&self) -> bool {
        match (self.routing.dragging(), &self.routing.wish) {
            (Some(Dragging { taking, .. }), _) | (None, Some(Wish::Drag { taking, .. })) => *taking != Taking::Held,
            _ => false,
        }
    }

    /// Takes what is dragged to a place. What it was before stays hidden.
    pub(crate) fn drag_to_place(&mut self, at: Point, cx: &mut Context<Self>) {
        if let Some(Wish::Drag { to, .. }) = &mut self.routing.wish {
            *to = at;
        }
        self.follow_pointer(at, cx);
    }

    pub(super) fn drag_on(&mut self, at: Point, cx: &mut Context<Self>) {
        let at = snapped(at, self.aim(cx).1);
        let Some(UnderWay::Drag(dragging)) = &mut self.routing.now else {
            return;
        };
        if at == dragging.at {
            return;
        }
        dragging.at = at;
        let before = std::mem::replace(&mut dragging.now, dragging.drag.move_to(at));
        let now = &dragging.now;
        dragging.in_the_way = match now.arrives {
            true => now.clashes.clone(),
            false => dragging.drag.in_the_way(at),
        };
        if before.replaced != dragging.now.replaced {
            dragging.hidden = without(self.editing.history().board(), &dragging.now.replaced);
            self.editing.version += 1;
            self.patch_board(cx);
        }
    }

    /// Leaves what is dragged where it is, as one step.
    pub(crate) fn land_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(Wish::Drag { let_go, .. }) = &mut self.routing.wish {
            *let_go = true;
            return;
        }
        let Some(UnderWay::Drag(dragging)) = self.routing.now.take() else {
            return;
        };
        let Some(command) = dragging.drag.command() else {
            return self.nothing_under_way(cx);
        };
        let Some(change) = self.lay(&command, picture(&[&dragging.now.laid], 0, &[]), cx) else {
            return;
        };
        // The one that was held stays selected, so that it can be dragged on.
        let board = &self.design.board;
        let far = |item: &Item| match *item {
            Item::Via(_) => Some(-1.),
            Item::Track(n) => match board.tracks.get(n as usize)?.shape {
                TrackShape::Line { start, end } => Some(distance(dragging.at, start, end)),
                TrackShape::Arc(_) => dragging.drag.is_arc().then_some(-1.),
            },
            _ => None,
        };
        let added = change.added.iter().filter_map(|item| Some((far(item)?, *item)));
        if let Some((_, nearest)) = added.min_by(|a, b| a.0.total_cmp(&b.0)) {
            self.pointer.clicked = Some((DrawingId::Board, dragging.at));
            self.select(Selection::of([nearest]), false, cx);
        }
    }

    /// Breaks a track at a place on it. The corner goes with the pointer until the next click.
    pub(crate) fn break_track(&mut self, track: Item, at: Point, cx: &mut Context<Self>) {
        self.drag_with_router(track, at, Taking::Broken, cx);
    }

    /// The straight track to break for the command, and where.
    pub(super) fn track_to_break(&self) -> Option<(Item, Point)> {
        self.thing_to_drag().filter(|(item, _)| self.is_straight_track(*item))
    }

    pub(crate) fn is_straight_track(&self, item: Item) -> bool {
        let Item::Track(n) = item else { return false };
        let track = self.design.board.tracks.get(n as usize);
        track.is_some_and(|track| matches!(track.shape, TrackShape::Line { .. }))
    }

    /// The track or via to drag for the command: the one under the pointer, or else the one that is selected.
    pub(super) fn thing_to_drag(&self) -> Option<(Item, Point)> {
        let at = self.pointer_on_board();
        let is_one = |item: &Item| matches!(item, Item::Track(_) | Item::Via(_)) && self.is_alone(*item);
        let under = match self.pointer.over {
            Some(Thing::Board(item)) => Some(editable(item)).filter(is_one),
            _ => None,
        };
        if let (Some(item), Some(at)) = (under, at) {
            return Some((item, at));
        }
        let selected: Vec<Item> = self.selection.things().into_iter().filter(is_one).collect();
        match selected[..] {
            [item @ Item::Via(n)] => Some((item, self.design.board.vias.get(n as usize)?.at)),
            [item @ Item::Track(n)] => match self.design.board.tracks.get(n as usize)?.shape {
                TrackShape::Line { start, end } => {
                    let middle = Point::new((start.x + end.x) / 2, (start.y + end.y) / 2);
                    Some((item, middle))
                }
                TrackShape::Arc(arc) => Some((item, arc.mid)),
            },
            _ => None,
        }
    }
}
