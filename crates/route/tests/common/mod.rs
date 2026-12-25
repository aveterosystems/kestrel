//! Small boards to route on. Tracks are 0.2 mm wide and ask for 0.2 mm, so the middles of two of them stay
//! 0.4 mm apart.
#![allow(dead_code)]

#[path = "../../../connect/tests/common/sketch.rs"]
pub mod sketch;

use std::sync::Arc;

use ecad_model::*;
use ecad_route::*;
use ecad_rules::Rules;
use ecad_rules::shape::Strokes;
use sketch::{At, at, part};

pub const TOP: LayerId = LayerId(0);
pub const BOTTOM: LayerId = LayerId(3);
/// Behind the four copper layers.
pub const EDGE: u8 = 4;

/// Four copper layers, an outline that is not drawn yet, and the nets "1" to "5".
pub fn board() -> Board {
    let mut board = sketch::board(4, 5);
    Arc::make_mut(&mut board.layers).push(Layer {
        name: "Edge.Cuts".into(),
        title: None,
        kind: LayerKind::Edge,
        side: Side::Inner,
    });
    board.classes = Arc::new(vec![NetClass {
        name: "Default".into(),
        clearance: Some(mm(0.2)),
        track_width: Some(mm(0.2)),
        via_size: Some(mm(0.6)),
        via_drill: Some(mm(0.3)),
        ..NetClass::default()
    }]);
    board
}

/// A board of 10 mm by 10 mm round the origin, with vias at least 0.5 mm from its edge.
pub fn with_edge() -> Board {
    let mut board = board();
    board.limits = Arc::new(Limits {
        edge_clearance: Some(mm(0.5)),
        ..Limits::default()
    });
    let corners = [(-5.0, -5.0), (5.0, -5.0), (5.0, 5.0), (-5.0, 5.0), (-5.0, -5.0)];
    let side = |ends: &[At]| sketch::line(EDGE, 0, ends[0], ends[1]);
    board.shapes = corners.windows(2).map(side).collect::<Vec<_>>().into();
    board
}

/// A curved track of the net "1" on the first layer.
pub fn bow(start: At, mid: At, end: At) -> Track {
    Track {
        shape: TrackShape::Arc(Arc3 {
            start: at(start),
            mid: at(mid),
            end: at(end),
        }),
        ..sketch::track(1, 0, start, end)
    }
}

pub fn with_tracks(tracks: Vec<Track>) -> Board {
    Board {
        tracks: Arc::new(tracks),
        ..board()
    }
}

pub fn with_pads(pads: Vec<Pad>) -> Board {
    let parts = pads.into_iter().map(|pad| Arc::new(part((0.0, 0.0), vec![pad])));
    Board {
        footprints: Arc::new(parts.collect()),
        ..board()
    }
}

pub fn world(board: &Board) -> Arc<World> {
    let none = |_: &Board, _: &Text, _: Option<&Footprint>| Strokes::default();
    Arc::new(World::new(Arc::new(Rules::new(
        board,
        &DesignSettings::default(),
        none,
    ))))
}

/// Starts on the first layer.
pub fn start(board: &Board, from: At) -> Route {
    start_with(board, from, Options::on(TOP))
}

pub fn start_with(board: &Board, from: At, options: Options) -> Route {
    Route::start(world(board), at(from), options).unwrap()
}

pub fn ends(track: &Track) -> (Point, Point) {
    match track.shape {
        TrackShape::Line { start, end } => (start, end),
        TrackShape::Arc(arc) => (arc.start, arc.end),
    }
}

/// The places that tracks lead through, which have to hang together.
pub fn through(tracks: &[Track]) -> Vec<Point> {
    let mut places: Vec<Point> = tracks.iter().take(1).map(|t| ends(t).0).collect();
    for track in tracks {
        assert_eq!(places.last(), Some(&ends(track).0), "{tracks:?}");
        places.push(ends(track).1);
    }
    places
}

pub fn places(all: &[At]) -> Vec<Point> {
    all.iter().copied().map(at).collect()
}
