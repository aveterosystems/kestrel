//! What is placed: a part, or several that keep their places to each other.

use ecad_model::*;
use ecad_rules::{Constraint, Rules, shape};

use super::cover::cover;
use super::ground::{SIDES, on_sides};
use super::wants::{cut_front, way};
use crate::wish::PadRef;

/// The room round the pads of a part that has no courtyard.
const MARGIN: Nm = 250_000;

/// Where a body is: its anchor, and how many quarter turns it has made from how it was given.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Spot {
    pub at: Point,
    pub turn: u8,
}

/// One pad.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pin {
    pub net: NetId,
    pub pad: PadRef,
    /// `None` for one on both sides.
    pub side: Option<u8>,
}

/// A body as it is after some quarter turns, with its anchor at the origin.
#[derive(Clone, Debug)]
pub(crate) struct Pose {
    /// What it keeps for itself on the top and the bottom.
    pub boxes: [Vec<Rect>; 2],
    /// Round all of `boxes`. Empty on a side it is not on.
    pub whole: [Rect; 2],
    /// Its pads on each side, with what copper they need round them.
    pub pads: [Vec<Rect>; 2],
    /// What has to be on the board.
    pub on_board: Vec<Rect>,
    /// Where its pins are.
    pub pins: Vec<Point>,
}

impl Pose {
    const fn empty() -> Self {
        Self {
            boxes: [Vec::new(), Vec::new()],
            whole: [Rect::EMPTY; 2],
            pads: [Vec::new(), Vec::new()],
            on_board: Vec::new(),
            pins: Vec::new(),
        }
    }
}

pub(crate) struct Body {
    /// Its parts and their places to the anchor before any turn.
    pub parts: Vec<(u32, Placement)>,
    pub pins: Vec<Pin>,
    /// By quarter turns.
    pub poses: Vec<Pose>,
    pub start: Spot,
    pub moves: bool,
    /// The box round it on both sides, in square nanometres.
    pub area: f64,
}

impl Body {
    /// Some parts of a board, as they lie there now.
    pub fn new(rules: &Rules, parts: &[u32], moves: bool, turns: bool) -> Self {
        let board = rules.board();
        let footprints = || parts.iter().map(|&n| (n, &*board.footprints[n as usize]));
        let anchor = footprints().next().map(|(_, f)| f.place.at).unwrap_or_default();
        let mut flat = Pose::empty();
        for (_, f) in footprints() {
            add_part(&mut flat, rules, f);
        }
        if flat.boxes.iter().all(Vec::is_empty) {
            flat.boxes[0].push(Rect::around([anchor]).grown(MARGIN));
        }
        let shifted = |quarter: u8| turned(&flat, anchor, quarter);
        let poses: Vec<Pose> = (0..if turns { 4 } else { 1 }).map(shifted).collect();
        let size = poses[0].whole[0].union(poses[0].whole[1]);
        let pins = footprints().flat_map(|(part, f)| {
            (0..).zip(&f.pads).map(move |(pad, p)| Pin {
                net: p.net,
                pad: PadRef { part, pad },
                side: match on_sides(board, p.layers).collect::<Vec<_>>()[..] {
                    [side] if p.drill.is_none() => Some(side as u8),
                    _ => None,
                },
            })
        });
        let place = |f: &Footprint| Placement {
            at: f.place.at - anchor,
            angle: f.place.angle,
        };
        Self {
            parts: footprints().map(|(n, f)| (n, place(f))).collect(),
            pins: pins.collect(),
            start: Spot { at: anchor, turn: 0 },
            moves,
            area: if size.is_empty() { 0.0 } else { area(&size) },
            poses,
        }
    }

    /// Lets its front stick out of the board, where that faces before any turn.
    pub fn hang_over(&mut self, faces: f64, overhang: Nm) {
        for (quarter, pose) in (0..).zip(&mut self.poses) {
            let (way, whole) = (
                way(faces + 90.0 * f64::from(quarter)),
                pose.whole[0].union(pose.whole[1]),
            );
            for r in &mut pose.on_board {
                *r = cut_front(r, &whole, way, overhang);
            }
            pose.on_board.retain(|r| r.min.x < r.max.x && r.min.y < r.max.y);
        }
    }

    /// The angle of its first part after some quarter turns.
    pub fn angle(&self, turn: u8) -> f64 {
        self.parts.first().map_or(0.0, |(_, place)| place.angle) + 90.0 * f64::from(turn)
    }

    /// Where its parts are when it is at `spot`.
    pub fn places(&self, spot: Spot) -> impl Iterator<Item = (u32, Placement)> + '_ {
        let turn = f64::from(spot.turn) * 90.0;
        self.parts.iter().map(move |&(part, place)| {
            let to = Placement {
                at: place.at.rotated(turn) + spot.at,
                angle: (place.angle + turn).rem_euclid(360.0),
            };
            (part, to)
        })
    }
}

/// In square nanometres.
pub(crate) fn area(r: &Rect) -> f64 {
    if r.is_empty() {
        return 0.0;
    }
    (r.max.x - r.min.x) as f64 * (r.max.y - r.min.y) as f64
}

/// A box somewhere else. One that holds nothing stays so.
pub(crate) fn moved(r: &Rect, by: Point) -> Rect {
    if r.is_empty() {
        return *r;
    }
    Rect {
        min: r.min + by,
        max: r.max + by,
    }
}

/// Adds what a part takes, where it is on the board.
fn add_part(pose: &mut Pose, rules: &Rules, f: &Footprint) {
    let board = rules.board();
    let edge_gap = rules.largest(Constraint::EdgeClearance).min(5 * MARGIN);
    let pad_gap = rules.largest(Constraint::Clearance).min(2 * MARGIN);
    let courtyards = rules.courtyards(f);
    let mut pads: [Vec<Rect>; 2] = Default::default();
    for pad in &f.pads {
        pose.pins.push(f.place.apply(pad.at));
        let copper = pad
            .looks(pad.layers)
            .flat_map(|(_, look)| shape::pad(&look, &f.place, 0));
        let r = copper
            .chain(shape::hole(pad, &f.place))
            .fold(Rect::EMPTY, |all, part| all.union(part.bounds()));
        if r.is_empty() {
            continue;
        }
        let is_through = pad.drill.is_some();
        for side in (0..2).filter(|&side| is_through || on_sides(board, pad.layers).any(|s| s == side)) {
            pads[side].push(r);
        }
        pose.on_board.push(r.grown(edge_gap));
    }
    for (side, pads) in pads.into_iter().enumerate() {
        let drawn = courtyards.on(SIDES[side]).map(|outline| {
            let rings = outline.parts.iter().filter_map(|part| match &part.core {
                shape::Core::Area(area) => Some(cover(area.rings())),
                _ => None,
            });
            rings.flatten().collect::<Vec<_>>()
        });
        let is_own = SIDES[side] == f.side;
        let mut boxes = drawn.unwrap_or_default();
        if boxes.is_empty() && is_own {
            let own = ecad_edit::body(board, item_of(board, f));
            boxes.push(pads.iter().fold(own, |all, r| all.union(r.grown(MARGIN))));
        }
        for pad in &pads {
            let grown = pad.grown(pad_gap / 2);
            if !boxes.iter().any(|b| b.contains(grown.min) && b.contains(grown.max)) {
                boxes.push(grown);
            }
        }
        for zone in f
            .zones
            .iter()
            .filter(|z| z.keepout.is_some_and(|k| k.footprints || k.pads))
        {
            if on_sides(board, zone.layers).any(|s| s == side) {
                boxes.extend(cover(&zone.outline));
            }
        }
        if is_own {
            pose.on_board.extend(&boxes);
        }
        boxes.retain(|b| !b.is_empty());
        pose.boxes[side].extend(boxes);
        pose.pads[side].extend(pads);
    }
}

fn item_of(board: &Board, f: &Footprint) -> ecad_edit::Item {
    let at = board.footprints.iter().position(|other| std::ptr::eq(&**other, f));
    ecad_edit::Item::Footprint(at.unwrap_or_default() as u32)
}

/// A body turned about its anchor, which then is the origin.
fn turned(pose: &Pose, anchor: Point, quarter: u8) -> Pose {
    let point = |p: Point| (p - anchor).rotated(f64::from(quarter) * 90.0);
    let turn = |r: &Rect| Rect::around([point(r.min), point(r.max)]);
    let all = |list: &Vec<Rect>| list.iter().map(turn).collect::<Vec<Rect>>();
    let boxes = [all(&pose.boxes[0]), all(&pose.boxes[1])];
    let round = |list: &Vec<Rect>| list.iter().fold(Rect::EMPTY, |all, r| all.union(*r));
    Pose {
        whole: [round(&boxes[0]), round(&boxes[1])],
        boxes,
        pads: [all(&pose.pads[0]), all(&pose.pads[1])],
        on_board: all(&pose.on_board),
        pins: pose.pins.iter().map(|&p| point(p)).collect(),
    }
}
