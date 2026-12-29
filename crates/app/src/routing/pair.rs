//! Both tracks of a differential pair on their way together: they follow the pointer, clicks fix them, and they
//! are laid as one step.

use ecad_edit::{Command, New, Outcome};
use ecad_model::{LayerId, Point};
use ecad_route::{Fixed, Laid, Options, PairRoute, Preview};
use gpui::Context;

use super::{
    UnderWay,
    picture::{picture, without},
    ready::Wish,
};
use crate::{
    drawings::DrawingId,
    workspace::{Selection, Workspace},
};

/// A pair that is being laid, and what the router said of it last.
pub(super) struct PairTrack {
    pub route: PairRoute,
    pub preview: Preview,
    /// The board without what it pushes aside.
    pub hidden: Option<Outcome>,
}

impl PairTrack {
    /// The layer it goes on with after the next click.
    pub(super) fn layer_to_come(&self) -> LayerId {
        self.route.next_layer().unwrap_or(self.route.layer())
    }
}

impl Workspace {
    pub(super) fn start_pair(&mut self, at: Point, cx: &mut Context<Self>) {
        let Some(world) = self.ready_world(cx) else {
            self.routing.wish = Some(Wish::Pair(at));
            return;
        };
        let (reach, grid) = self.aim(cx);
        let choices = &self.settings.routing;
        let options = Options {
            mode: choices.mode,
            corners: choices.corners,
            width: self.routing.chosen.pair.0,
            gap: self.routing.chosen.pair.1,
            via: self.routing.chosen.via,
            reach,
            grid,
            ..Options::on(self.active_layer())
        };
        let route = match PairRoute::start(world, at, options) {
            Ok(route) => route,
            Err(why) => return self.flash(why.to_string(), cx),
        };
        self.pointer.clicked = Some((DrawingId::Board, at));
        self.select(Selection::Net(route.nets()[0]), false, cx);
        let pair = PairTrack {
            preview: route.preview(),
            route,
            hidden: None,
        };
        self.routing.now = Some(UnderWay::Pair(Box::new(pair)));
        self.light_selected(Some(at), cx);
        self.show_layer_of_track();
        self.follow_pointer(at, cx);
    }

    pub(super) fn fix_pair(&mut self, at: Point, cx: &mut Context<Self>) {
        self.follow_pointer(at, cx);
        let mut fixed = Fixed::Nothing;
        self.change_pair(cx, |route| {
            fixed = route.fix();
            if fixed == Fixed::GoesOn {
                route.move_to(at);
            }
        });
        match fixed {
            Fixed::Arrived => self.lay_pair(cx),
            Fixed::GoesOn => {}
            Fixed::Nothing => self.flash("Not enough room for both tracks.", cx),
        }
    }

    /// Lays what clicks have fixed, as one step.
    pub(super) fn lay_pair(&mut self, cx: &mut Context<Self>) {
        let Some(UnderWay::Pair(pair)) = self.routing.now.take() else {
            return;
        };
        match pair.route.command() {
            Some(command) => {
                let laid = picture(&[&added(&command)], 0, &[]);
                self.lay(&command, laid, cx);
            }
            None => self.nothing_under_way(cx),
        }
        self.put_light_out(cx);
    }

    /// Takes back the last click. With none left, the pair is given up.
    pub(super) fn take_back_pair(&mut self, cx: &mut Context<Self>) {
        let mut is_back = false;
        self.change_pair(cx, |route| is_back = route.take_back());
        if !is_back {
            self.stop_routing(cx);
        }
    }

    pub(super) fn follow_pair(&mut self, at: Point, cx: &mut Context<Self>) {
        let (reach, grid) = self.aim(cx);
        self.change_pair(cx, |route| {
            route.set_aim(reach, grid);
            route.move_to(at);
        });
    }

    /// Does something to the pair on its way, and shows what comes of it.
    pub(super) fn change_pair(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut PairRoute)) {
        let Some(UnderWay::Pair(pair)) = &mut self.routing.now else {
            return;
        };
        change(&mut pair.route);
        let before = std::mem::replace(&mut pair.preview, pair.route.preview());
        if pair.preview.replaced != before.replaced {
            pair.hidden = without(self.editing.history().board(), &pair.preview.replaced);
            self.editing.version += 1;
            self.patch_board(cx);
        }
        self.show_layer_of_track();
        self.work_out_kept(cx);
        cx.notify();
    }
}

/// The tracks and vias that a command adds, to draw until the board has them.
pub(super) fn added(command: &Command) -> Laid {
    let mut laid = Laid::default();
    let (Command::Route { add, .. } | Command::Tune { add, .. }) = command else {
        return laid;
    };
    for new in add {
        match new {
            New::Track(track) => laid.tracks.push(*track),
            New::Via(via) => laid.vias.push(via.clone()),
            _ => {}
        }
    }
    laid
}
