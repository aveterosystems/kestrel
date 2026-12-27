//! Laying tracks and dragging them by itself, from places all over the board.

use std::{cell::RefCell, rc::Rc, time::Instant};

use ecad_edit::Item;
use ecad_model::{NetId, Point, Rect, TrackShape, mm};
use gpui::{AsyncWindowContext, Context, Entity};

use super::{frames, report};
use crate::{drawings::DrawingId, routing::drag::Taking, widgets::ms, workspace::Workspace};

/// How many tracks are laid and dragged.
const TIMES: usize = 4;

/// Starts tracks on pads and takes them round in circles, and then does the same with tracks that are there.
pub(super) async fn laying(view: &Entity<Workspace>, cx: &mut AsyncWindowContext) {
    let _ = view.update_in(cx, |this, window, cx| this.run("route", window, cx));
    ready(view, "The board is ready to route on", cx).await;
    let pads = view.read_with(cx, |this, _| pads_of(this));
    let mut starts = vec![];
    for at in spread(pads) {
        let begun = Instant::now();
        let is_started = view.update(cx, |this, cx| {
            show(this, at, cx);
            this.click_to_lay(at, false, cx);
            this.routing.is_under_way()
        });
        starts.push(begun.elapsed().as_secs_f64() * 1000.);
        if is_started {
            circle("Laying a track", at, view, cx).await;
        }
        view.update(cx, |this, cx| this.stop_routing(cx));
    }
    report("Starting a track", starts);
    let _ = view.update_in(cx, |this, window, cx| this.run("select", window, cx));
    let tracks = view.read_with(cx, |this, _| tracks_of(this));
    for (at, item) in spread(tracks) {
        let is_started = view.update(cx, |this, cx| {
            show(this, at, cx);
            this.drag_with_router(item, at, Taking::Carried, cx);
            this.routing.is_under_way()
        });
        if is_started {
            circle("Dragging a track with the router", at, view, cx).await;
        }
        view.update(cx, |this, cx| this.stop_routing(cx));
    }
}

/// Waits until the router can begin, and says how long that took.
async fn ready(view: &Entity<Workspace>, what: &str, cx: &mut AsyncWindowContext) {
    let begun = Instant::now();
    while view.update(cx, |this, cx| this.ready_world(cx).is_none()) && begun.elapsed().as_secs() < 20 {
        cx.background_executor().timer(ms(1)).await;
    }
    println!("{what} after {:.1?}", begun.elapsed());
}

/// Takes whatever is on its way round a place, up to 6 mm from it.
async fn circle(what: &str, at: Point, view: &Entity<Workspace>, cx: &mut AsyncWindowContext) {
    let steps = Rc::new(RefCell::new(vec![]));
    let times = steps.clone();
    frames(what, view, cx, move |this, t, cx| {
        let by = |v: f32| (v * 6e6) as i64;
        let from = Instant::now();
        this.follow_pointer(at + Point::new(by((t * 3.).sin()), by((t * 2.).sin())), cx);
        times.borrow_mut().push(from.elapsed().as_secs_f64() * 1000.);
    })
    .await;
    report(&format!("{what}, a step of the pointer"), steps.take());
}

fn show(this: &mut Workspace, at: Point, cx: &mut Context<Workspace>) {
    let round = Point::new(mm(10.), mm(10.));
    let area = Rect {
        min: at - round,
        max: at + round,
    };
    this.reveal_on_board(area, cx);
    this.pointer.spot = Some((DrawingId::Board, at));
}

fn pads_of(this: &Workspace) -> Vec<Point> {
    let parts = this.design.board.footprints.iter();
    let pads = parts.flat_map(|part| part.pads.iter().map(|pad| (pad.net, part.place.apply(pad.at))));
    pads.filter(|(net, _)| *net != NetId::NONE).map(|(_, at)| at).collect()
}

/// The middles of straight tracks that are longer than a millimetre.
fn tracks_of(this: &Workspace) -> Vec<(Point, Item)> {
    let tracks = (0..).zip(this.design.board.tracks.iter());
    let long = tracks.filter_map(|(n, track)| match track.shape {
        TrackShape::Line { start, end } if start.distance(end) > 1e6 && !track.locked => {
            let middle = Point::new((start.x + end.x) / 2, (start.y + end.y) / 2);
            Some((middle, Item::Track(n)))
        }
        _ => None,
    });
    long.collect()
}

/// A few of them, as far apart in the list as they can be.
fn spread<T: Clone>(all: Vec<T>) -> Vec<T> {
    let step = (all.len() / TIMES).max(1);
    all.into_iter().skip(step / 2).step_by(step).take(TIMES).collect()
}
