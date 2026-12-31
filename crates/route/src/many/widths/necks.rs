//! Where tracks are narrower than their net asks for once all is laid, measured along the copper: from full width or an
//! area over pads, vias and branches to where the next ends it. It is told, so that the designer can judge the current.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use ecad_connect::{Connectivity, ItemId as Joined};
use ecad_model::{LayerId, NetId, Nm, Point, Track};
use ecad_rules::shape::pad_centre;
use ecad_rules::{Item, ItemId};

use crate::many::widths::narrow::{ends, runs, usual};
use crate::many::widths::web::{Web, farthest};
use crate::neck_length;
use crate::room::NOWHERE;
use crate::route::{Laid, drill};
use crate::world::World;

/// A narrower track between a pad and the full width, or a smaller via.
#[derive(Clone, Debug, PartialEq)]
pub struct Neck {
    pub net: NetId,
    /// The nearest pad of the net.
    pub pad: ItemId,
    /// Where it is, on the layer of its longest part.
    pub at: Point,
    pub layer: LayerId,
    /// How wide its narrowest part is.
    pub width: Nm,
    /// What the net asks for.
    pub usual: Nm,
    /// Along the copper outside pads and vias. `None` for a via.
    pub length: Option<Nm>,
    /// How long one like this may be, so that its middle gets at most twice as warm as the usual track.
    pub longest: Nm,
}

impl Neck {
    /// Whether it gets too warm at the current that the usual track may carry.
    pub fn is_too_long(&self) -> bool {
        self.length > Some(self.longest)
    }
}

/// Tracks are measured in pieces of this at most.
const PIECE: f64 = 10_000.0;
/// The parts that the heat of a neck is counted in. So many are all that it may have.
const ALL: f64 = 1e6;

/// All necks with something of what was laid, on the board that it is laid on already, the worst first. Differential
/// pairs have none, as their width is for the impedance, and nets that may be narrow anywhere.
pub(in crate::many) fn necks(world: &World, joined: &Connectivity, laid: &Laid) -> Vec<Neck> {
    let board = world.board();
    let first_new = board.tracks.len() - laid.tracks.len();
    let is_narrow =
        |n: &usize| ends(&board.tracks[*n]).is_some() && board.tracks[*n].width < usual(world, &board.tracks[*n]);
    let new = (first_new..board.tracks.len()).filter(is_narrow);
    let nets = new.map(|n| board.tracks[n].net);
    let is_asked = |net: &NetId| board.neck_of(*net).is_none_or(|neck| neck.longest < Nm::MAX);
    let nets: BTreeSet<NetId> = nets
        .filter(|net| !world.rules().is_side_by_side(*net) && is_asked(net))
        .collect();
    let mut necks = Vec::new();
    for net in nets {
        let copper = Copper::new(world, joined, net);
        necks.extend(copper.necks(first_new));
    }
    necks.extend(small_vias(world, laid));
    necks.sort_by_key(|neck| {
        let share = neck
            .length
            .map(|length| length as f64 / neck.longest.max(1) as f64 * ALL);
        (
            !neck.is_too_long(),
            neck.length.is_none(),
            Reverse(share.unwrap_or(0.0) as Nm),
            neck.net,
        )
    });
    necks
}

fn small_vias(world: &World, laid: &Laid) -> Vec<Neck> {
    let small = laid.vias.iter().filter_map(|via| {
        let usual = drill(world, via.net, NOWHERE, via.kind, via.span, None).size;
        let is_small = via.size < usual && !world.rules().is_side_by_side(via.net);
        let pad = nearest_pad(world, via.net, via.at).filter(|_| is_small)?;
        Some(Neck {
            net: via.net,
            pad,
            at: via.at,
            layer: via.span.0,
            width: via.size,
            usual,
            length: None,
            longest: 0,
        })
    });
    let mut small: Vec<Neck> = small.collect();
    small.sort_by_key(|neck| (neck.net, neck.pad, neck.width));
    small.dedup_by_key(|neck| (neck.net, neck.pad));
    small
}

/// A place that tracks meet at, or a track.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Node {
    Item(Joined),
    Place(LayerId, Point),
    /// Tracks of full width that are shorter than they are wide.
    Stub(usize),
}

/// The narrow copper of one net.
struct Copper<'a> {
    world: &'a World,
    joined: &'a Connectivity,
    /// For the tracks of full width, which run they are in, and whether that is long enough to end a neck.
    wide: BTreeMap<usize, (usize, bool)>,
    /// How long each narrow track is outside pads and vias.
    narrow: BTreeMap<usize, Nm>,
    nodes: BTreeMap<Node, usize>,
    web: Web,
}

impl<'a> Copper<'a> {
    fn new(world: &'a World, joined: &'a Connectivity, net: NetId) -> Self {
        let tracks = &world.board().tracks;
        let is_wide = |track: &Track| track.net == net && track.width >= usual(world, track);
        let long = |run: &[usize]| run.iter().map(|&n| length(&tracks[n])).sum::<f64>();
        let mut wide = BTreeMap::new();
        for (at, run) in runs(tracks, is_wide).into_iter().enumerate() {
            let is_long = long(&run) >= tracks[run[0]].width as f64;
            wide.extend(run.into_iter().map(|n| (n, (at, is_long))));
        }
        let of_net = (0..tracks.len()).filter(|&n| tracks[n].net == net && ends(&tracks[n]).is_some());
        let narrow = of_net.filter(|n| !wide.contains_key(n));
        let narrow: BTreeMap<usize, Nm> = narrow.map(|n| (n, outside_pads(world, &tracks[n]))).collect();
        let mut copper = Self {
            world,
            joined,
            wide,
            narrow,
            nodes: BTreeMap::new(),
            web: Web::default(),
        };
        let tracks: Vec<usize> = copper.narrow.keys().copied().collect();
        tracks.into_iter().for_each(|n| copper.add(n));
        copper
    }

    /// Links a narrow track to what is at its ends.
    fn add(&mut self, n: usize) {
        let track = &self.world.board().tracks[n];
        let Some((a, b)) = ends(track) else { return };
        let item = Joined::Track(n);
        let node = self.node(Node::Item(item));
        let half = (self.share(n) * ALL / 2.0) as u32;
        let near = self.joined.joined_to(item);
        for at in [a, b] {
            let is_here = |other: &Joined| self.joined.reaches(*other, at, 0.0, track.layer);
            let here: Vec<Joined> = near.iter().copied().filter(is_here).collect();
            let pad = here
                .iter()
                .find(|other| matches!(other, Joined::Pad { .. } | Joined::Via(_)));
            let end = match pad {
                Some(&pad) => {
                    let end = self.node(Node::Item(pad));
                    self.meet(end, &self.joined.joined_to(pad));
                    if self.is_wide_pad(pad, usual(self.world, track)) {
                        self.web.end(end);
                    }
                    end
                }
                None => {
                    let end = self.node(Node::Place(track.layer, at));
                    self.meet(end, &here);
                    end
                }
            };
            self.web.link(node, end, half);
        }
    }

    fn node(&mut self, node: Node) -> usize {
        *self.nodes.entry(node).or_insert_with(|| self.web.add())
    }

    /// Has a neck end at a place where full width or an area is.
    fn meet(&mut self, end: usize, others: &[Joined]) {
        for other in others {
            match other {
                Joined::Fill { .. } => self.web.end(end),
                Joined::Track(n) => match self.wide.get(n) {
                    Some((_, true)) => self.web.end(end),
                    Some(&(run, false)) => {
                        let stub = self.node(Node::Stub(run));
                        self.web.link(end, stub, 0);
                    }
                    None => {}
                },
                _ => {}
            }
        }
    }

    fn is_wide_pad(&self, item: Joined, usual: Nm) -> bool {
        let found = crate::many::nets::task::named(item).and_then(|id| id.find(self.world.board()));
        matches!(found, Some(Item::Pad(_, pad)) if pad.size.0.min(pad.size.1) >= usual)
    }

    /// How much of what a neck may be a track takes.
    fn share(&self, n: usize) -> f64 {
        let track = &self.world.board().tracks[n];
        let copper = neck_length::copper(self.world.board());
        let longest = neck_length::longest(track.width, usual(self.world, track), copper).max(1);
        self.narrow.get(&n).copied().unwrap_or(0) as f64 / longest as f64
    }

    /// The longest way along each neck that has a track of at least this number.
    fn necks(&self, first_new: usize) -> Vec<Neck> {
        let mut left: BTreeSet<usize> = self.narrow.keys().copied().collect();
        let mut necks = Vec::new();
        while let Some(first) = left.pop_first() {
            let Some(&node) = self.nodes.get(&Node::Item(Joined::Track(first))) else {
                continue;
            };
            let [reached, _] = self.web.neck_of(node);
            let is_on = |n: &usize| {
                self.nodes
                    .get(&Node::Item(Joined::Track(*n)))
                    .is_some_and(|n| reached.contains_key(n))
            };
            let on: Vec<usize> = self.narrow.keys().copied().filter(is_on).collect();
            on.iter().for_each(|n| {
                left.remove(n);
            });
            if on.last().is_none_or(|&last| last < first_new) {
                continue;
            }
            let mut way = BTreeSet::new();
            let mut at = farthest(&reached);
            while let Some(&(_, before)) = reached.get(&at).filter(|_| way.insert(at)) {
                at = before;
            }
            let on_way = |n: &usize| way.contains(&self.nodes[&Node::Item(Joined::Track(*n))]) && self.narrow[n] > 0;
            necks.extend(self.neck(on.into_iter().filter(on_way).collect()));
        }
        necks
    }

    fn neck(&self, way: Vec<usize>) -> Option<Neck> {
        let tracks = &self.world.board().tracks;
        let long = *way.iter().max_by_key(|n| self.narrow[n])?;
        let (a, b) = ends(&tracks[long])?;
        let at = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
        let length: Nm = way.iter().map(|n| self.narrow[n]).sum();
        let share: f64 = way.iter().map(|&n| self.share(n)).sum();
        Some(Neck {
            net: tracks[long].net,
            pad: nearest_pad(self.world, tracks[long].net, at)?,
            at,
            layer: tracks[long].layer,
            width: way.iter().map(|&n| tracks[n].width).min()?,
            usual: usual(self.world, &tracks[long]),
            length: Some(length),
            longest: (length as f64 / share) as Nm,
        })
    }
}

fn length(track: &Track) -> f64 {
    ends(track).map_or(0.0, |(a, b)| a.distance(b))
}

/// How long a track is without what lies in pads and vias of its net, which carry the current there.
fn outside_pads(world: &World, track: &Track) -> Nm {
    let Some((a, b)) = ends(track) else { return 0 };
    let layers = std::iter::once(track.layer).collect();
    let near = world.near(a, b, 0, layers).filter(|&n| world.thing(n).net == track.net);
    let is_solid = |&n: &u32| matches!(world.item(n), Some(Item::Pad(..) | Item::Via(_)));
    let pads: Vec<_> = near.filter(is_solid).collect();
    let length = a.distance(b);
    let count = (length / PIECE).ceil().max(1.0) as Nm;
    let middle = |n: Nm| {
        a + Point::new(
            (b - a).x * (2 * n + 1) / (2 * count),
            (b - a).y * (2 * n + 1) / (2 * count),
        )
    };
    let is_outside = |at: Point| {
        let mut bodies = pads.iter().map(|&n| &world.thing(n).body(world.board()).copper);
        !bodies.any(|copper| copper.contains(at))
    };
    (0..count).filter(|&n| is_outside(middle(n))).count() as Nm * length as Nm / count
}

pub(in crate::many) fn nearest_pad(world: &World, net: NetId, at: Point) -> Option<ItemId> {
    let pads = (0..world.len() as u32).filter(|&n| world.thing(n).net == net);
    let pads = pads.filter_map(|n| match world.item(n)? {
        Item::Pad(part, pad) => Some((pad_centre(pad, &part.place).distance(at), world.thing(n).id)),
        _ => None,
    });
    pads.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, id)| id)
}
