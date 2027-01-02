//! Turns ways over the grid into tracks and vias, led on to the middles of the pads, and measures them exactly.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ecad_connect::ItemId as Joined;
use ecad_model::{Board, Nm, Point, Track, Via};
use ecad_rules::shape::pad_centre;
use ecad_rules::{Item, ItemId};

use crate::many::bargain::rounds::Net;
use crate::many::board::grid::Place;
use crate::many::board::ground::Ground;
use crate::many::nets::task::Line;
use crate::many::search::way::Way;
use crate::many::widths::narrow::widen;
use crate::room::Room;
use crate::route::Laid;
use crate::shape::Corners;
use crate::tool::{Drill, Pen, Tool};
use crate::world::World;

/// The copper of one net, and the ends of its tracks that lie in a pad but not in its middle.
struct Copper {
    laid: Laid,
    ends: Vec<End>,
}

struct End {
    pen: Pen,
    /// The place before the end, which says where the track comes from.
    before: Point,
    at: Point,
    middle: Point,
}

/// The tracks and vias of all nets. Those that turn out to be too close to something, when measured exactly, are
/// left out with the rest of their net, and these nets are given as well.
pub(in crate::many) fn lay(world: &World, ground: &Ground, nets: &[Net]) -> (Laid, BTreeSet<usize>) {
    let copper: Vec<Copper> = nets
        .iter()
        .enumerate()
        .map(|(n, net)| copper(world, ground, n, net))
        .collect();
    let mut wrong = BTreeSet::new();
    loop {
        let kept = || {
            copper
                .iter()
                .enumerate()
                .filter(|(n, _)| !wrong.contains(n))
                .map(|(_, copper)| copper)
        };
        let mut laid = Laid::default();
        for copper in kept() {
            laid.tracks.extend(copper.laid.tracks.iter().cloned());
            laid.vias.extend(copper.laid.vias.iter().cloned());
        }
        let with = world_with(world, &laid);
        let clash = first_clashes(&with, &laid);
        if clash.is_empty() {
            let ends = kept().flat_map(|copper| &copper.ends);
            lead_to_middles(world, &with, &mut laid, ends);
            widen(world, &mut laid);
            return (laid, wrong);
        }
        wrong.extend((0..nets.len()).filter(|&n| clash.contains(&ground.lines[n].own.net)));
    }
}

/// The tracks and vias of all nets as they stand, however close they are to each other.
pub(in crate::many) fn unchecked(world: &World, ground: &Ground, nets: &[Net]) -> Laid {
    let mut laid = Laid::default();
    for (n, net) in nets.iter().enumerate() {
        let own = copper(world, ground, n, net).laid;
        laid.tracks.extend(own.tracks);
        laid.vias.extend(own.vias);
    }
    laid
}

/// The board once this is laid, with its areas as they were.
pub(crate) fn world_with(world: &World, laid: &Laid) -> Arc<World> {
    let board = world.board();
    let tracks = board.tracks.iter().chain(&laid.tracks).cloned().collect();
    let vias = board.vias.iter().chain(&laid.vias).cloned().collect();
    let board = Board {
        tracks: Arc::new(tracks),
        vias: Arc::new(vias),
        ..board.clone()
    };
    Arc::new(World::new(Arc::new(world.rules().after(&board))))
}

/// The nets whose new copper is too close to something. Of two new ones that meet it is the later one.
pub(in crate::many) fn first_clashes(with: &Arc<World>, laid: &Laid) -> BTreeSet<ecad_model::NetId> {
    let board = with.board();
    let old_tracks = (board.tracks.len() - laid.tracks.len()) as u32;
    let old_vias = (board.vias.len() - laid.vias.len()) as u32;
    let mut clashes = BTreeSet::new();
    let mut rooms: Vec<Room> = Vec::new();
    let mut check = |tool: Tool, a: Point, b: Point, own: ItemId| {
        let known = rooms.iter().position(|room| *room.tool() == tool);
        let at = known.unwrap_or_else(|| {
            rooms.push(Room::new(with.clone(), tool, Corners::FortyFive));
            rooms.len() - 1
        });
        let is_earlier = |hit: ItemId| match hit {
            ItemId::Track(n) if n >= old_tracks => hit < own,
            ItemId::Via(n) if n >= old_vias => hit < own,
            _ => true,
        };
        let hits = rooms[at].too_close(a, b);
        if hits.into_iter().any(|hit| is_earlier(with.thing(hit).id)) {
            clashes.insert(tool.net());
        }
    };
    for (n, track) in (old_tracks..).zip(&laid.tracks) {
        let ecad_model::TrackShape::Line { start, end } = track.shape else {
            continue;
        };
        let pen = Pen {
            net: track.net,
            width: track.width,
            layer: track.layer,
        };
        check(Tool::Track(pen), start, end, ItemId::Track(n));
    }
    for (n, via) in (old_vias..).zip(&laid.vias) {
        let drill = Drill {
            net: via.net,
            size: via.size,
            hole: via.drill,
            kind: via.kind,
            span: via.span,
            on: with.copper(),
            is_cut: false,
            cover: via.cover,
        };
        check(Tool::Via(drill), via.at, via.at, ItemId::Via(n));
    }
    clashes
}

fn copper(world: &World, ground: &Ground, n: usize, net: &Net) -> Copper {
    let line = &ground.lines[n];
    let mut copper = Copper {
        laid: Laid::default(),
        ends: Vec::new(),
    };
    // Where a way ends on another, that one needs an end there too.
    let stops: BTreeSet<Place> = net
        .ways
        .iter()
        .flat_map(|way| [way.places().next(), way.places().next_back()])
        .flatten()
        .collect();
    // Where two of its ways go down, a small via is only there as the usual one has no room.
    let mut spots = BTreeMap::new();
    for way in &net.ways {
        for (spot, is_small) in way.vias(&ground.grid) {
            *spots.entry(spot).or_default() |= is_small;
        }
        let mut tracks = tracks(ground, line, way, &stops);
        drop_kinks(world, ground.grid.step, line, &mut tracks);
        copper.ends.extend(
            tracks
                .first()
                .and_then(|(pen, a, b)| end(world, ground.grid.step, line, *pen, *b, *a)),
        );
        copper.ends.extend(
            tracks
                .last()
                .and_then(|(pen, a, b)| end(world, ground.grid.step, line, *pen, *a, *b)),
        );
        copper
            .laid
            .tracks
            .extend(tracks.iter().map(|(pen, a, b)| pen.leg(*a, *b)));
    }
    let drill = |is_small: bool| Drill {
        net: line.own.net,
        ..ground.brushes.vias[line.own.via(is_small)].drill
    };
    copper.laid.vias = spots
        .into_iter()
        .map(|(spot, is_small)| drill(is_small).via(ground.grid.point_of(spot)))
        .collect::<Vec<Via>>();
    copper
}

/// The legs of a way, with those that go straight on joined to one.
fn tracks(ground: &Ground, line: &Line, way: &Way, stops: &BTreeSet<Place>) -> Vec<(Pen, Point, Point)> {
    let grid = &ground.grid;
    let pen = |layer: usize, is_narrow: bool| {
        ground.brushes.tracks[line.own.track(is_narrow)].pen(layer, &grid.layers, line.own.net)
    };
    let mut tracks: Vec<(Pen, Point, Point)> = Vec::new();
    let mut last = None;
    for pair in way.0.windows(2) {
        let ((layer, ax, ay), (to_layer, bx, by)) = (grid.split(pair[0].place()), grid.split(pair[1].place()));
        if pair[0].place() == pair[1].place() {
            continue;
        }
        if layer != to_layer {
            last = None;
            continue;
        }
        let pen = pen(layer, pair[0].is_narrow() || pair[1].is_narrow());
        let now = Some((pen, bx - ax, by - ay));
        let goes_on = last == now && !stops.contains(&pair[0].place());
        match tracks.last_mut().filter(|_| goes_on) {
            Some(track) => track.2 = grid.point(bx, by),
            None => tracks.push((pen, grid.point(ax, ay), grid.point(bx, by))),
        }
        last = now;
    }
    tracks
}

/// Leaves out a last step to one side inside a pad, as the track before it ends in the pad as well.
fn drop_kinks(world: &World, step: Nm, line: &Line, tracks: &mut Vec<(Pen, Point, Point)>) {
    let is_kink = |&(pen, inner, outer): &(Pen, Point, Point)| {
        is_a_step(step, inner, outer) && pad_middle(world, line, pen, outer).is_some()
    };
    if tracks.len() > 1 && tracks.last().is_some_and(|&(pen, a, b)| is_kink(&(pen, b, a))) {
        tracks.pop();
    }
    if tracks.len() > 1 && is_kink(&tracks[0]) {
        tracks.remove(0);
    }
}

/// Whether two points are no further apart than two places of the grid side by side, along it or slanted.
fn is_a_step(step: Nm, a: Point, b: Point) -> bool {
    a.distance(b) < step as f64 * 1.5
}

/// The end of a track, when it is in a pad of the net but not at its middle.
fn end(world: &World, step: Nm, line: &Line, pen: Pen, before: Point, at: Point) -> Option<End> {
    let middle = pad_middle(world, line, pen, at)?;
    // A step of the grid off it is as good, and has no corner.
    (!is_a_step(step, middle, at)).then_some(End {
        pen,
        before,
        at,
        middle,
    })
}

/// The middle of the pad of the net that a point is in.
fn pad_middle(world: &World, line: &Line, pen: Pen, at: Point) -> Option<Point> {
    let board = world.board();
    let items = line.pieces.iter().flat_map(|piece| &piece.items);
    let pads = items.filter_map(|item| match *item {
        Joined::Pad { footprint, pad } => ItemId::Pad(footprint as u32, pad as u32).find(board),
        _ => None,
    });
    let mut on = pads.filter(|pad| pad.layers(board).contains(pen.layer));
    on.find_map(|item| {
        let Item::Pad(part, pad) = item else { return None };
        let outline = world.rules().outline(item, pen.layer);
        let middle = pad_centre(pad, &part.place);
        // The copper of a pad may be beside its middle, where a track would lead to nothing.
        (outline.contains(at) && outline.contains(middle)).then_some(middle)
    })
}

/// Adds tracks from the ends on to the middles of their pads, where there is room for them.
fn lead_to_middles<'a>(world: &World, with: &Arc<World>, laid: &mut Laid, ends: impl Iterator<Item = &'a End>) {
    let mut added: Vec<(ecad_model::NetId, Vec<Track>)> = Vec::new();
    for end in ends {
        let mut room = Room::new(with.clone(), Tool::Track(end.pen), Corners::FortyFive);
        let mut ways = ways_into(end).into_iter();
        if let Some(legs) = ways.find(|legs| legs.iter().all(|&(a, b)| room.is_clear(a, b))) {
            added.push((end.pen.net, legs.into_iter().map(|(a, b)| end.pen.leg(a, b)).collect()));
        }
    }
    // Each has room beside what was there before. Two that are new may still be too close to each other.
    let count = laid.tracks.len();
    loop {
        laid.tracks.truncate(count);
        laid.tracks
            .extend(added.iter().flat_map(|(_, tracks)| tracks.iter().cloned()));
        let clash = first_clashes(&world_with(world, laid), laid);
        if clash.is_empty() {
            return;
        }
        added.retain(|(net, _)| !clash.contains(net));
    }
}

/// The ways from an end to the middle of its pad, the one that goes on as the track came first.
fn ways_into(end: &End) -> Vec<Vec<(Point, Point)>> {
    let turn = |legs: &[(Point, Point)]| {
        let first = legs.first().map_or(end.middle, |leg| leg.1);
        let (a, b) = (end.at - end.before, first - end.at);
        let along = a.x as f64 * b.x as f64 + a.y as f64 * b.y as f64;
        -along / ((a.x as f64).hypot(a.y as f64) * (b.x as f64).hypot(b.y as f64)).max(1.0)
    };
    let ways = Corners::FortyFive.ways(end.at, end.middle).into_iter().flatten();
    let mut ways: Vec<Vec<(Point, Point)>> = ways.map(|way| way.legs().collect()).collect();
    ways.sort_by(|a, b| turn(a).total_cmp(&turn(b)));
    ways
}

/// How long all of it is, and how many vias it has.
pub(in crate::many) fn measure(laid: &Laid) -> (Nm, usize) {
    (laid.length() as Nm, laid.vias.len())
}
