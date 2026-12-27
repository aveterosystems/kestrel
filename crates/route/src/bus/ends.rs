//! What the tracks end on: the pads of the same nets round the pointer, or a row of vias to another layer.

use ecad_model::{NetId, Nm, Point, Via};
use ecad_rules::ItemId;
use ecad_rules::shape::pad_centre;

use super::lanes::{Side, lead_length, setback, side_of, way};
use super::row::Row;
use super::{BusRoute, Lanes, Run};
use crate::push::{Piece, apart};
use crate::route::{Look, Spot, drill, find, only};
use crate::shape::{Path, square_to};

/// How far apart the pads of two neighbouring nets may be to be taken for one row.
const PARTNER_REACH: Nm = 3_000_000;

impl Row {
    /// With the tracks going `hold` straight on past the pads.
    pub fn side(&self, hold: f64) -> Side<'_> {
        Side {
            at: &self.at,
            reach: self.reach + hold,
        }
    }
}

impl BusRoute {
    /// The row of pads or vias of all nets round the one under the pointer, in the order of the tracks. `None` when
    /// one of them has none there, or when they stand in another order.
    pub(super) fn pads_at(&self, pointer: Point) -> Option<Row> {
        let layers = only(self.run.layer);
        let look = |at, net, reach| Look { at, reach, layers, net };
        let rows = self.runs.iter().map(|run| &run.from).chain([&self.run.from]);
        let old: Vec<Point> = rows.flat_map(|row| row.at.iter().copied()).collect();
        let is_pad = |spot: &Spot| matches!(spot.item, ItemId::Pad(..) | ItemId::Via(_)) && !old.contains(&spot.at);
        // Each net is looked for by itself, as an area of another may lie nearer under its pad.
        let near = |at, reach| {
            let one = move |&net| find(&self.world, look(at, Some(net), reach)).filter(is_pad);
            self.nets.iter().map(one)
        };
        // The middle of the tracks often points between two pads, so any that the tracks cover will do.
        let reach = self.options.reach.max(self.run.lanes.half() as Nm);
        let hit = near(pointer, reach).flatten();
        let hit = hit.min_by(|a, b| a.at.distance(pointer).total_cmp(&b.at.distance(pointer)))?;
        // Those of the same part, and round a pad without its fellows whatever is near.
        let of_part = match hit.item {
            ItemId::Pad(part, _) => self.nets.iter().map(|&net| self.pad_of(part, net, hit.at)).collect(),
            _ => None,
        };
        let reach = PARTNER_REACH * self.nets.len() as Nm;
        let is_new = |spots: &Vec<Spot>| spots.iter().all(is_pad);
        let of_part: Option<Vec<Spot>> = of_part.filter(is_new);
        let spots = of_part.or_else(|| near(hit.at, reach).collect())?;
        let half = |spot: &Spot| super::pick::half_box(&self.world, spot.item, spot.at);
        let places: Vec<(Point, [f64; 2])> = spots.iter().map(|spot| (spot.at, half(spot))).collect();
        let (row, order) = Row::of(&places)?;
        let goes_up = order.iter().copied().eq(0..order.len());
        let goes_down = order.iter().rev().copied().eq(0..order.len());
        match (goes_up, goes_down) {
            (true, _) => Some(row),
            (_, true) => Some(Row::new(row.at.into_iter().rev().collect(), row.way, row.reach)),
            _ => None,
        }
    }

    /// The pad of a net on a part that is nearest to a place, on the layer of the run.
    fn pad_of(&self, part: u32, net: NetId, near: Point) -> Option<Spot> {
        let part_there = self.world.board().footprints.get(part as usize)?;
        let pads = part_there.pads.iter().filter(|pad| pad.net == net);
        let places = pads.map(|pad| pad_centre(pad, &part_there.place));
        let layers = only(self.run.layer);
        let spots = places.filter_map(|at| {
            let look = Look {
                at,
                reach: 0,
                layers,
                net: Some(net),
            };
            find(&self.world, look).filter(|spot| matches!(spot.item, ItemId::Pad(n, _) if n == part))
        });
        spots.min_by(|a, b| a.at.distance(near).total_cmp(&b.at.distance(near)))
    }

    /// The row of vias that the next click lays across the end of a middle line, with as much added to the line as
    /// the tracks need to come to them.
    pub(super) fn vias_at(&self, middle: &Path) -> Option<(Path, Vec<Via>)> {
        let (_, span) = self.next?;
        let whole = self.whole(middle);
        let points = whole.points();
        let [.., before, end] = *points else { return None };
        let kind = self.world.board().kind_of_span(span);
        let via = |net| drill(&self.world, net, end, kind, span.layers, self.options.via).via(end);
        let mut vias: Vec<Via> = self.nets.iter().map(|&net| via(net)).collect();
        let offsets = self.via_offsets(&vias);
        let side = side_of(points.first_chunk()?, &self.run.from.at);
        let left = square_to(before, end);
        let mut put = |end: Point| {
            for (via, by) in vias.iter_mut().zip(&offsets) {
                via.at = stepped(end, left, by * side);
            }
            row_of(&vias)
        };
        let back = way(end, before);
        let lead_out = lead_length(end, back, put(end).side(0.0), &self.run.lanes)?;
        let lead_in = match *points {
            [start, _] => lead_length(
                start,
                way(start, end),
                self.run.from.side(self.run.hold),
                &self.run.lanes,
            )?,
            [.., a, b, c] => setback(a, b, c, self.run.lanes.half()),
            _ => 0.0,
        };
        let lack = lead_in + lead_out - before.distance(end);
        let mut middle = middle.clone();
        if lack > 0.0 {
            let end = stepped(end, back, -lack.ceil() - 1.0);
            put(end);
            middle.go_to(end);
        }
        Some((middle, vias))
    }

    /// How far to the side of the middle line each via goes: as the tracks, or further where vias need more.
    fn via_offsets(&self, vias: &[Via]) -> Vec<f64> {
        let Lanes { offsets: lanes, .. } = &self.run.lanes;
        let mut offsets = vec![0.0; vias.len()];
        for n in 1..vias.len() {
            let needed = apart(&self.world, &Piece::via(&vias[n - 1]), &Piece::via(&vias[n]));
            offsets[n] = offsets[n - 1] + needed.max(lanes[n] - lanes[n - 1]);
        }
        let middle = offsets.last().copied().unwrap_or(0.0) / 2.0;
        offsets.into_iter().map(|place| place - middle).collect()
    }

    /// The middle line from the start of the run to the end of a head.
    pub(super) fn whole(&self, head: &Path) -> Path {
        let Run { middle, .. } = &self.run;
        Path::through(middle.points().iter().chain(head.points().iter().skip(1)).copied())
    }
}

/// The row that vias stand in.
pub(super) fn row_of(vias: &[Via]) -> Row {
    let at: Vec<Point> = vias.iter().map(|via| via.at).collect();
    let along = at.first().zip(at.last()).map_or((1.0, 0.0), |(&a, &b)| way(a, b));
    let widest = vias.iter().map(|via| via.size).max().unwrap_or(0);
    Row::new(at, along, widest as f64 / 2.0)
}

/// Some way on from a place.
pub(super) fn stepped(at: Point, way: (f64, f64), by: f64) -> Point {
    Point::new(at.x + (way.0 * by).round() as Nm, at.y + (way.1 * by).round() as Nm)
}
