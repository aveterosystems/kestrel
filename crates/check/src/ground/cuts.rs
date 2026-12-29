//! Where the ground of a layer has no copper: each opening with nothing but ground round it is one cut, however many
//! tracks, vias and pads made it together.

use std::collections::BTreeMap;

use ecad_model::{Board, LayerId, NetId, Nm, PadKind, Point};
use ecad_rules::{BoardEdge, Item, ItemId};

use super::Cut;
use super::copper::{Copper, intended, is_ground_net};
use super::grid::Grid;
use super::regions::Regions;
use super::runs::length_of;

/// The openings of one ground layer.
pub(super) struct Openings {
    regions: Regions,
    /// What made each of them.
    makers: Vec<Makers>,
}

/// The nets with copper in an opening, and how long their tracks in it are.
#[derive(Clone, Default)]
struct Makers(BTreeMap<NetId, f64>);

impl Openings {
    pub fn new(board: &Board, edge: &BoardEdge, copper: &Copper, layer: usize) -> Self {
        let grid = &copper.grid;
        let ground = &copper.ground[layer];
        let mut open = intended(board, edge, grid, copper.layers[layer]);
        let depth = depths(&open, grid.columns);
        let rim = rim(&depth, ground);
        for (square, open) in open.iter_mut().enumerate() {
            *open &= !ground[square] && usize::from(depth[square]) > rim;
        }
        let regions = Regions::new(&open, grid.columns, false);
        let makers = makers(board, copper.layers[layer], grid, &regions);
        Self { regions, makers }
    }

    pub fn of(&self, square: usize) -> Option<u32> {
        self.regions.of(square)
    }

    /// Whether an opening is only the clear ring round vias and pads of one net, which every plane has.
    pub fn is_own_ring(&self, opening: u32, net: NetId) -> bool {
        let Makers(makers) = &self.makers[opening as usize];
        makers.len() == 1 && makers.get(&net).is_some_and(|tracks| *tracks == 0.0)
    }

    /// Every opening as a cut, in the order of their numbers.
    pub fn cuts(&self, grid: &Grid, layer: LayerId) -> Vec<Cut> {
        let mut corners: Vec<Vec<Point>> = vec![Vec::new(); self.regions.count];
        for (region, ends) in self.regions.ends() {
            corners[region as usize].extend(ends.map(|square| grid.middle(square)));
        }
        let cut = |(corners, Makers(makers)): (Vec<Point>, &Makers)| {
            let ends = farthest(corners);
            let named = makers.iter().filter(|(net, _)| **net != NetId::NONE);
            let mut nets: Vec<(NetId, f64)> = named.map(|(net, long)| (*net, *long)).collect();
            nets.sort_by(|a, b| b.1.total_cmp(&a.1));
            Cut {
                layer,
                ends,
                // The squares reach half a side further than their middles.
                length: ends[0].distance(ends[1]) as Nm + grid.step,
                nets: nets.into_iter().map(|(net, _)| net).collect(),
            }
        };
        corners.into_iter().zip(&self.makers).map(cut).collect()
    }
}

/// How many squares deep each one lies in the marked ones, in steps to the side, as far as it matters.
fn depths(marked: &[bool], columns: usize) -> Vec<u8> {
    let mut depth: Vec<u8> = marked.iter().map(|on| if *on { DEEP } else { 0 }).collect();
    let less = |depth: &mut [u8], at: usize, near: [usize; 2]| {
        let nearest = depth[near[0]].min(depth[near[1]]);
        depth[at] = depth[at].min(nearest.saturating_add(1));
    };
    // The grid is two squares larger than the board on each side, so its outermost ones are never marked.
    for at in columns..depth.len() {
        less(&mut depth, at, [at - 1, at - columns]);
    }
    for at in (0..depth.len() - columns).rev() {
        less(&mut depth, at, [at + 1, at + columns]);
    }
    depth
}

/// Ground that keeps further from the edge than this many squares doesn't follow it.
const DEEP: u8 = 40;

/// How far ground keeps from the edge of the board all along, in squares. That strip is no cut. It ends where there is
/// at least half as much copper as further in.
fn rim(depth: &[u8], ground: &[bool]) -> usize {
    let mut squares = [[0usize; 2]; DEEP as usize];
    for (depth, ground) in depth.iter().zip(ground) {
        if (1..DEEP).contains(depth) {
            let [all, with_ground] = &mut squares[usize::from(*depth)];
            *all += 1;
            *with_ground += usize::from(*ground);
        }
    }
    let share = |[all, with_ground]: [usize; 2]| with_ground as f64 / all.max(1) as f64;
    let on_average = squares.iter().map(|&at| share(at)).sum::<f64>() / f64::from(DEEP - 1);
    let first = squares
        .iter()
        .position(|&at| on_average > 0.0 && 2.0 * share(at) >= on_average);
    // Round a corner of the board the strip is wider, and by the squares it can be off by one more.
    first.map_or(0, |first| first + first / 2 + 1)
}

fn makers(board: &Board, layer: LayerId, grid: &Grid, regions: &Regions) -> Vec<Makers> {
    let mut makers = vec![Makers::default(); regions.count];
    let mut add = |at: Point, net: NetId, long: f64| {
        if let Some(region) = grid.square(at).and_then(|square| regions.of(square)) {
            *makers[region as usize].0.entry(net).or_default() += long;
        }
    };
    let items = ItemId::all(board).filter_map(|id| id.find(board));
    for item in items.filter(|item| item.layers(board).contains(layer)) {
        let Some(net) = item.net(board).filter(|net| !is_ground_net(board, *net)) else {
            continue;
        };
        match item {
            Item::Track(track) => add(super::runs::middle_of(track), net, length_of(track)),
            Item::Via(via) => add(via.at, net, 0.0),
            Item::Pad(part, pad) if pad.kind != PadKind::Unplated => add(part.place.apply(pad.at), net, 0.0),
            Item::Zone(zone, _) => {
                let fills = zone.fills.iter().filter(|fill| fill.layer == layer);
                fills
                    .filter_map(|fill| fill.outline.first())
                    .for_each(|&at| add(at, net, 0.0));
            }
            _ => {}
        }
    }
    makers
}

/// The two of some places that are farthest apart.
pub(super) fn farthest(places: Vec<Point>) -> [Point; 2] {
    let hull = hull(places);
    let pairs = hull
        .iter()
        .enumerate()
        .flat_map(|(n, a)| hull[n..].iter().map(move |b| [*a, *b]));
    let farthest = pairs.max_by(|a, b| a[0].distance(a[1]).total_cmp(&b[0].distance(b[1])));
    farthest.unwrap_or_default()
}

/// The corners of the tightest outline round some places that has no dents.
fn hull(mut places: Vec<Point>) -> Vec<Point> {
    places.sort_unstable_by_key(|p| (p.x, p.y));
    places.dedup();
    let turns_left = |a: Point, b: Point, c: Point| {
        let ((ux, uy), (vx, vy)) = ((b.x - a.x, b.y - a.y), (c.x - a.x, c.y - a.y));
        i128::from(ux) * i128::from(vy) > i128::from(uy) * i128::from(vx)
    };
    let half = |places: &mut dyn Iterator<Item = Point>| {
        let mut out: Vec<Point> = Vec::new();
        for p in places {
            while let [.., a, b] = out[..]
                && !turns_left(a, b, p)
            {
                out.pop();
            }
            out.push(p);
        }
        out
    };
    let mut out = half(&mut places.iter().copied());
    out.extend(half(&mut places.iter().rev().copied()));
    out
}
