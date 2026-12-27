//! What is dragged, and why it cannot be.

use std::fmt;

use ecad_model::{Nm, Point, Track, TrackShape, Via};
use ecad_rules::ItemId;

use super::DragOptions;
use super::arm::{Arm, is_movable};
use crate::own::OwnCopper;
use crate::route::{Look, Spot, ends, find, only};
use crate::shape::{Path, on_leg};
use crate::tool::Drill;
use crate::world::World;

/// Why something cannot be dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoDrag {
    /// There is no track or via.
    Nothing,
    Locked,
    /// An arc that turns too far to round a corner between two tracks.
    Arc,
    /// Only straight tracks are broken.
    NotStraight,
    NoTrack,
    /// It joins a pad or other copper that would be left behind.
    Held,
}

impl fmt::Display for NoDrag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Nothing => "No track or via to drag here.",
            Self::Locked => "This is locked.",
            Self::Arc => "This arc turns too far to be dragged.",
            Self::NotStraight => "Arcs can't be broken.",
            Self::NoTrack => "No track to break here.",
            Self::Held => "This is connected to copper that can't move with it.",
        })
    }
}

impl std::error::Error for NoDrag {}

/// What gives way when something is dragged.
pub(super) struct Held {
    /// The corner or via, or a place on the leg.
    pub at: Point,
    pub arms: Vec<Arm>,
    /// Tracks so short that they are all within the joint, and go.
    pub stubs: Vec<u32>,
    pub via: Option<(u32, Via)>,
    /// Whether it is a leg between two corners, which keeps its direction.
    pub is_leg: bool,
    /// The track that was whole before the corner was put into it.
    pub broken: Option<u32>,
}

/// The track or via at a place, one on the layer in hand before others.
pub(super) fn spot_at(world: &World, pointer: Point, options: &DragOptions) -> Result<Spot, NoDrag> {
    let look = |layers| Look {
        at: pointer,
        reach: options.reach,
        layers,
        net: None,
    };
    let spot = find(world, look(only(options.layer))).or_else(|| find(world, look(world.copper())));
    spot.ok_or(NoDrag::Nothing)
}

impl Held {
    pub fn pick(world: &World, pointer: Point, options: &DragOptions) -> Result<Self, NoDrag> {
        let spot = spot_at(world, pointer, options)?;
        let own = OwnCopper { world, net: spot.net };
        match spot.item {
            ItemId::Via(n) => Self::via(own, n),
            ItemId::Track(n) if own.track(n).locked => Err(NoDrag::Locked),
            ItemId::Track(n) if !is_movable(own.track(n)) => Err(NoDrag::Arc),
            ItemId::Track(n) => Ok(Self::corner(own, n, spot.at).unwrap_or_else(|| Self::leg(own, n, pointer))),
            _ => Err(NoDrag::Nothing),
        }
    }

    /// A new corner in the track at a place. In the middle of it when the place is one of its ends.
    pub fn broken(world: &World, pointer: Point, options: &DragOptions) -> Result<Self, NoDrag> {
        let spot = spot_at(world, pointer, options)?;
        let own = OwnCopper { world, net: spot.net };
        match spot.item {
            ItemId::Track(n) if own.track(n).locked => Err(NoDrag::Locked),
            ItemId::Track(n) if is_movable(own.track(n)) => Ok(Self {
                is_leg: false,
                broken: Some(n),
                ..Self::leg(own, n, pointer)
            }),
            ItemId::Track(_) => Err(NoDrag::NotStraight),
            _ => Err(NoDrag::NoTrack),
        }
    }

    fn via(own: OwnCopper, n: u32) -> Result<Self, NoDrag> {
        let via = own.world.board().vias[n as usize].clone();
        if via.locked {
            return Err(NoDrag::Locked);
        }
        let mut joined: Vec<ItemId> = Vec::new();
        for drill in drills(own.world, &via).iter().filter(|drill| !drill.is_cut) {
            for item in own.touching(via.at, drill.size, drill.on, ItemId::Via(n)) {
                if !joined.contains(&item) {
                    joined.push(item);
                }
            }
        }
        let (arms, stubs) = arms(own, via.at, via.widest(), &joined).ok_or(NoDrag::Held)?;
        Ok(Self {
            at: via.at,
            arms,
            stubs,
            via: Some((n, via)),
            is_leg: false,
            broken: None,
        })
    }

    /// The corner or junction at a place on a track. `None` when there is none or it is held by something else.
    fn corner(own: OwnCopper, n: u32, at: Point) -> Option<Self> {
        let track = own.track(n);
        let (start, end) = ends(track);
        let mut joined = own.touching(at, track.width, only(track.layer), ItemId::Track(n));
        if joined.is_empty() && at != start && at != end {
            return None;
        }
        joined.push(ItemId::Track(n));
        let (arms, stubs) = arms(own, at, track.width, &joined)?;
        // The end of a track on a pad would come loose from it.
        let is_end = arms.len() < 2 && joined.iter().any(|item| !matches!(item, ItemId::Track(_)));
        if is_end {
            return None;
        }
        Some(Self {
            at,
            arms,
            stubs,
            via: None,
            is_leg: false,
            broken: None,
        })
    }

    fn leg(own: OwnCopper, n: u32, pointer: Point) -> Self {
        let track = own.track(n);
        let (start, end) = ends(track);
        let near = on_leg(pointer, start, end);
        let half = track.width as f64 / 2.0;
        let is_at_end = near.distance(start) <= half || near.distance(end) <= half;
        let middle = Point::new((start.x + end.x) / 2, (start.y + end.y) / 2);
        let at = if is_at_end { on_leg(middle, start, end) } else { near };
        Self {
            at,
            arms: vec![Arm::along(own, at, 0, n, start), Arm::along(own, at, 0, n, end)],
            via: None,
            stubs: Vec::new(),
            is_leg: true,
            broken: None,
        }
    }

    /// The track that was broken and its two halves, where the corner has not been moved.
    pub fn halves(&self, world: &World) -> Option<(u32, [Track; 2])> {
        let n = self.broken?;
        let track = world.board().tracks[n as usize];
        let (start, end) = ends(&track);
        let half = |start, end| Track {
            shape: TrackShape::Line { start, end },
            src: None,
            ..track
        };
        Some((n, [half(start, self.at), half(self.at, end)]))
    }

    /// Whether two arms that are alike make one track with a corner.
    pub fn is_one_track(&self) -> bool {
        matches!(&self.arms[..], [a, b] if a.pen == b.pen) && self.via.is_none()
    }

    /// Those there are now where two arms make one track.
    pub fn sharp_corners(&self) -> usize {
        let [first, second] = &self.arms[..] else { return 0 };
        let points = first.path.points().iter().rev().chain(second.path.points());
        Path::through(points.copied()).sharp_corners()
    }

    pub fn drills(&self, world: &World) -> Vec<Drill> {
        let via = self.via.iter();
        via.flat_map(|(_, via)| drills(world, via)).collect()
    }
}

/// What a via is on all of its layers: one drill for each look.
pub(crate) fn drills(world: &World, via: &Via) -> Vec<Drill> {
    let board = world.board();
    let span = world.copper().iter().filter(|l| (via.span.0..=via.span.1).contains(l));
    let mut drills: Vec<Drill> = Vec::new();
    for layer in span {
        let milled = board.milled(via.machining.as_deref(), layer);
        let is_cut = milled.is_some();
        // On a layer where it never has a ring there is still its hole.
        let size = milled.unwrap_or(via.size_on(layer)).max(via.drill);
        match drills.iter_mut().find(|d| (d.size, d.is_cut) == (size, is_cut)) {
            Some(drill) => drill.on.insert(layer),
            None => drills.push(Drill {
                net: via.net,
                size,
                hole: via.drill,
                kind: via.kind,
                span: via.span,
                on: [layer].into_iter().collect(),
                is_cut,
                cover: via.cover,
            }),
        }
    }
    drills
}

/// One for each way out of a joint along the tracks there, and the tracks that are all within it. `None` when
/// something else is joined that they do not lead to.
fn arms(own: OwnCopper, at: Point, across: Nm, joined: &[ItemId]) -> Option<(Vec<Arm>, Vec<u32>)> {
    let (mut arms, mut stubs): (Vec<Arm>, Vec<u32>) = Default::default();
    let in_middle = own.at(at, own.world.copper(), NONE);
    // What only touches the rim often hangs on a track that reaches the middle, and then follows that.
    let mut order: Vec<ItemId> = joined.to_vec();
    order.sort_by_key(|item| (!in_middle.contains(item), !matches!(item, ItemId::Track(_))));
    for item in order {
        if is_led_to(own, &arms, item) {
            continue;
        }
        let ItemId::Track(n) = item else { return None };
        let away = ends_away(own, n, (at, across), joined);
        if away.is_empty() {
            if !is_movable(own.track(n)) {
                return None;
            }
            stubs.push(n);
        }
        for arm in away.into_iter().map(|end| Arm::along(own, at, across, n, end)) {
            // What stays needs one new track to it, however many ways it leads on.
            let is_known = |other: &Arm| arm.path.is_empty() && other.path == arm.path && other.pen == arm.pen;
            if !arms.iter().any(is_known) {
                arms.push(arm);
            }
        }
    }
    Some((arms, stubs))
}

/// The ends of a track where it leads away from a joint, which is so far across. An end whose copper still touches the
/// joint is one only when something is there that does not follow by itself: else it would be left as a dead end.
fn ends_away(own: OwnCopper, n: u32, (at, across): (Point, Nm), joined: &[ItemId]) -> Vec<Point> {
    let track = own.track(n);
    let (start, end) = ends(track);
    let follows =
        |item: &ItemId| matches!(item, ItemId::Track(m) if is_movable(own.track(*m))) && joined.contains(item);
    let is_away = |p: &Point| {
        let gap = p.distance(at) - across as f64 / 2.0;
        let has_others = || !own.at(*p, only(track.layer), ItemId::Track(n)).iter().all(follows);
        gap > 0.0 && (gap > track.width as f64 / 2.0 || !is_movable(track) || has_others())
    };
    [start, end].into_iter().filter(is_away).collect()
}

/// No track at all.
const NONE: ItemId = ItemId::Track(u32::MAX);

/// Whether one of the arms goes along something or ends on it.
fn is_led_to(own: OwnCopper, arms: &[Arm], item: ItemId) -> bool {
    arms.iter().any(|arm| {
        let is_gone = matches!(item, ItemId::Track(n) if arm.gone.contains(&n));
        let end = arm.path.end().filter(|_| !arm.path.is_empty());
        is_gone || end.is_some_and(|end| own.at(end, only(arm.pen.layer), NONE).contains(&item))
    })
}
