//! Where the antenna of a module is, how far it is from the edge of the board, and how much room it has.

use ecad_model::{Board, Footprint, LayerSet, Nm, Placement, Point, Polygon, Rect};

use crate::item::{Item, ItemId};
use crate::pad_gap::{drawn_body, edge_gap, gap_to_edge};
use crate::solid::{self, Solid};

/// Ground reaches a little past the last pads, and the antenna only begins at its feed. A rule of thumb.
const FEED: Nm = 1_000_000;

/// The antenna in the drawing of its part: the end of the body that reaches out furthest past the pads.
struct Antenna {
    place: Rect,
    /// The way back to the pads.
    inward: Point,
}

/// The least distance from the antenna of a module to the outline of the board, as [`edge_gap`] has it for a part. It
/// is measured from the middle of the antenna, as a side of the module may well lie at another edge. The body of an
/// antenna that is a part by itself ends with its pads, and is measured whole.
pub fn antenna_gap(board: &Board, part: &Footprint) -> Option<f64> {
    let Some(antenna) = Antenna::of(board, part) else {
        return edge_gap(board, part);
    };
    let Rect { min, max } = antenna.place;
    let middle = Point::new((min.x + max.x) / 2, (min.y + max.y) / 2);
    let size = max - min;
    let half = Point::new(antenna.inward.x * size.x / 2, antenna.inward.y * size.y / 2);
    let line = Solid::line(part.place.apply(middle + half), part.place.apply(middle - half), 0.0);
    gap_to_edge(board, &[line])
}

/// How far the copper on any layer stays from the antenna of a module, beside it and in front of it, up to `most`.
/// Nothing for a part without such an antenna.
pub fn antenna_room(board: &Board, part: usize, most: Nm) -> Option<f64> {
    let footprint = board.footprints.get(part)?;
    let antenna = Antenna::of(board, footprint)?;
    let reached = antenna.with_room(footprint, most).bounds;
    let near: Vec<Item> = copper_beside(board, part)
        .filter(|item| item.bounds.intersects(&reached))
        .collect();
    let is_free = |room: Nm| {
        let strip = antenna.with_room(footprint, room);
        near.iter().all(|item| !item.has_copper_in(&strip))
    };
    if is_free(most) {
        return Some(most as f64);
    }
    let (mut free, mut taken) = (0, most);
    while taken - free > 1_000 {
        let room = (free + taken) / 2;
        *(if is_free(room) { &mut free } else { &mut taken }) = room;
    }
    Some(free as f64)
}

/// The space round the antenna of a module that copper stays out of, with so much room beside and in front of it.
/// Nothing for a part without such an antenna.
pub fn antenna_space(board: &Board, part: usize, room: Nm) -> Option<Polygon> {
    let footprint = board.footprints.get(part)?;
    let corners = Antenna::of(board, footprint)?.corners(room);
    Some(vec![corners.map(|corner| footprint.place.apply(corner)).to_vec()])
}

impl Antenna {
    fn of(board: &Board, part: &Footprint) -> Option<Self> {
        let on_paper = Placement::default();
        let around = |solids: Vec<Solid>| solids.iter().fold(Rect::EMPTY, |all, solid| all.union(solid.bounds));
        let body = around(drawn_body(board, part, &on_paper));
        let pads = around(part.pads.iter().flat_map(|pad| solid::pad(pad, &on_paper)).collect());
        if body.is_empty() || pads.is_empty() {
            return None;
        }
        let Rect { min, max } = body;
        let end = |out: Nm, min: Point, max: Point, inward: Point| (out, Rect { min, max }, inward);
        let ends = [
            end(pads.min.x - min.x, min, Point::new(pads.min.x, max.y), Point::new(1, 0)),
            end(
                max.x - pads.max.x,
                Point::new(pads.max.x, min.y),
                max,
                Point::new(-1, 0),
            ),
            end(pads.min.y - min.y, min, Point::new(max.x, pads.min.y), Point::new(0, 1)),
            end(
                max.y - pads.max.y,
                Point::new(min.x, pads.max.y),
                max,
                Point::new(0, -1),
            ),
        ];
        let (out, place, inward) = ends.into_iter().max_by_key(|(out, ..)| *out)?;
        let size = max - min;
        (out * 5 > size.x.max(size.y)).then_some(Self { place, inward })
    }

    /// The antenna on the board with so much room on each side but that of the pads.
    fn with_room(&self, part: &Footprint, room: Nm) -> Solid {
        Solid::area(
            vec![self.corners(room).map(|corner| part.place.apply(corner)).to_vec()],
            0.0,
        )
    }

    /// The same in the drawing of its part.
    fn corners(&self, room: Nm) -> [Point; 4] {
        let Rect { mut min, mut max } = self.place.grown(room);
        let less = room + FEED;
        match (self.inward.x, self.inward.y) {
            (1, _) => max.x -= less,
            (-1, _) => min.x += less,
            (_, 1) => max.y -= less,
            _ => min.y += less,
        }
        [min, Point::new(max.x, min.y), max, Point::new(min.x, max.y)]
    }
}

/// All copper of the board but that of one part.
fn copper_beside(board: &Board, part: usize) -> impl Iterator<Item = Item> {
    let layers: LayerSet = board.copper().collect();
    let parts = (0..).zip(board.footprints.iter()).filter(move |(n, _)| *n != part);
    let of_parts = parts.flat_map(|(footprint, own)| {
        let pads = (0..own.pads.len()).map(move |pad| ItemId::Pad { footprint, pad });
        pads.chain((0..own.shapes.len()).map(move |shape| ItemId::Drawn { footprint, shape }))
    });
    let fills = (0..).zip(board.zones.iter());
    let fills = fills.flat_map(|(zone, own)| (0..own.fills.len()).map(move |fill| ItemId::Fill { zone, fill }));
    let all = (0..board.tracks.len()).map(ItemId::Track);
    let all = all.chain((0..board.vias.len()).map(ItemId::Via));
    let all = all.chain((0..board.shapes.len()).map(ItemId::Shape));
    all.chain(of_parts)
        .chain(fills)
        .filter_map(move |id| Item::new(id, board, layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use ecad_model::{
        CopperUse, Fill, Layer, LayerId, LayerKind, LineStyle, NetId, Pad, Shape, ShapeKind, Side, Source, Track,
        TrackShape, mm,
    };

    /// A module of 18 mm by 20 mm with its antenna at the top, and a courtyard that keeps 5 mm around that clear.
    #[test]
    fn a_module_is_as_far_from_the_edge_and_from_copper_as_its_antenna() {
        let layer = |kind| Layer {
            name: "".into(),
            title: None,
            kind,
            side: Side::default(),
        };
        let shape = |a, b, layer| Shape {
            kind: ShapeKind::Rect { a, b, radius: 0 },
            width: 0,
            style: LineStyle::Solid,
            fill: Fill::None,
            layer: LayerId(layer),
            net: NetId::NONE,
            src: Source::default(),
        };
        let board = Board {
            layers: Arc::new(
                [
                    LayerKind::Edge,
                    LayerKind::Fab,
                    LayerKind::Courtyard,
                    LayerKind::Copper(CopperUse::Signal),
                ]
                .map(layer)
                .to_vec(),
            ),
            shapes: Arc::new(vec![shape(Point::ZERO, Point::mm(100.0, 100.0), 0)]),
            ..Board::default()
        };
        let pads = [(-8.5, -5.0), (8.5, -5.0), (0.0, 6.0)].map(|(x, y)| Pad {
            at: Point::mm(x, y),
            size: (mm(1.0), mm(1.0)),
            ..Pad::default()
        });
        let module = |x, y, angle| Footprint {
            place: Placement {
                at: Point::mm(x, y),
                angle,
            },
            pads: pads.to_vec(),
            shapes: vec![
                shape(Point::mm(-9.0, -13.0), Point::mm(9.0, 7.0), 1),
                shape(Point::mm(-14.0, -18.0), Point::mm(14.0, 7.5), 2),
            ],
            ..Footprint::default()
        };
        let track = |a, b| Track {
            shape: TrackShape::Line { start: a, end: b },
            width: mm(0.2),
            layer: LayerId(3),
            net: NetId::NONE,
            locked: false,
            src: Source::default(),
        };
        // Its courtyard touches the edge, its antenna is as far inside as that reaches out.
        assert_eq!(antenna_gap(&board, &module(50.0, 18.0, 0.0)), Some(5e6));
        assert_eq!(antenna_gap(&board, &module(50.0, 13.0, 0.0)), Some(0.0));
        assert_eq!(antenna_gap(&board, &module(50.0, 9.0, 0.0)), Some(0.0));
        // Turned to the left.
        assert_eq!(antenna_gap(&board, &module(15.0, 50.0, 90.0)), Some(2e6));
        // Its side is at the edge, and the antenna looks into the board.
        assert_eq!(edge_gap(&board, &module(9.0, 50.0, 0.0)), Some(0.0));
        assert_eq!(antenna_gap(&board, &module(9.0, 50.0, 0.0)), Some(9e6));
        // Copper beside it, on the back as well, and none at its feed or behind it.
        let room = |angle, copper: Option<(Point, Point)>| {
            let mut board = board.clone();
            board.footprints = Arc::new(vec![Arc::new(module(50.0, 50.0, angle))]);
            board.tracks = Arc::new(copper.into_iter().map(|(a, b)| track(a, b)).collect());
            antenna_room(&board, 0, mm(15.0)).unwrap()
        };
        assert_eq!(room(0.0, None), 15e6);
        let beside = |x| Some((Point::mm(x, 38.0), Point::mm(x, 41.0)));
        let gap = room(0.0, beside(63.1));
        assert!((gap - 4e6).abs() < 2e3, "{gap}");
        assert_eq!(room(0.0, beside(58.0)), 0.0);
        assert_eq!(room(0.0, beside(75.0)), 15e6);
        let in_front = room(0.0, Some((Point::mm(45.0, 34.9), Point::mm(55.0, 34.9))));
        assert!((in_front - 2e6).abs() < 2e3, "{in_front}");
        assert_eq!(room(0.0, Some((Point::mm(20.0, 44.5), Point::mm(80.0, 44.5)))), 15e6);
        // Turned to the left, with a track along the side that is above it now.
        let turned = room(90.0, Some((Point::mm(38.0, 36.9), Point::mm(41.0, 36.9))));
        assert!((turned - 4e6).abs() < 2e3, "{turned}");
        // The space kept free ends a millimetre before the pads.
        let mut with_module = board.clone();
        with_module.footprints = Arc::new(vec![Arc::new(module(50.0, 50.0, 0.0))]);
        let corners = [(40.0, 36.0), (60.0, 36.0), (60.0, 43.5), (40.0, 43.5)];
        let space = vec![corners.map(|(x, y)| Point::mm(x, y)).to_vec()];
        assert_eq!(antenna_space(&with_module, 0, mm(1.0)), Some(space));
        // One whose pads reach to its ends is measured whole.
        let small = Footprint {
            pads: vec![pads[0].clone(), pads[1].clone()],
            shapes: vec![shape(Point::mm(-9.0, -6.0), Point::mm(9.0, -4.0), 1)],
            ..module(50.0, 18.0, 0.0)
        };
        assert_eq!(antenna_gap(&board, &small), Some(12e6));
        let mut board = board.clone();
        board.footprints = Arc::new(vec![Arc::new(small)]);
        assert_eq!(antenna_room(&board, 0, mm(15.0)), None);
        assert_eq!(antenna_space(&board, 0, mm(1.0)), None);
    }
}
