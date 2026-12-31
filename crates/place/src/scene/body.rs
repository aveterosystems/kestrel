//! What is placed: a part, or several that keep their places to each other.

use ecad_model::*;
use ecad_rules::Rules;

use super::ground::on_sides;
use super::taken::{MARGIN, add_part};
use super::wants::{cut_front, way};
use crate::wish::PadRef;

/// Where a body is: its anchor, and which of its poses it has: how many quarter turns it has made from how it was
/// given, and past those the same turns of its other shapes.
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
    /// A circle round its middle that is all on it, whichever way it is turned.
    pub inside: Nm,
}

/// A body as it is after some quarter turns, with its anchor at the origin.
#[derive(Clone, Debug)]
pub(crate) struct Pose {
    /// What it keeps for itself on the top and the bottom.
    pub boxes: [Vec<Rect>; 2],
    /// What its body covers past that on each side. Others keep off it wherever they can.
    pub drawn: [Vec<Rect>; 2],
    /// Where texts about it are to go on each side. A part there is in the way of them, as it is on texts of the board.
    pub texts: [Vec<Rect>; 2],
    /// Round its courtyards and pads, without the marks beside them.
    pub yard: Rect,
    /// Round all of `boxes`. Empty on a side it is not on.
    pub whole: [Rect; 2],
    /// The same without the marks beside them, such as a dot at pin 1, which only its own corner is kept free for.
    pub unmarked: [Rect; 2],
    /// Its pads on each side, with what copper they need round them.
    pub pads: [Vec<Rect>; 2],
    /// What has to be on the board.
    pub on_board: Vec<Rect>,
    /// Where its pins are.
    pub pins: Vec<Point>,
    /// Where the track of each is once it is out of its chip.
    pub ends: Vec<Point>,
}

impl Pose {
    const fn empty() -> Self {
        Self {
            boxes: [Vec::new(), Vec::new()],
            drawn: [Vec::new(), Vec::new()],
            texts: [Vec::new(), Vec::new()],
            yard: Rect::EMPTY,
            whole: [Rect::EMPTY; 2],
            unmarked: [Rect::EMPTY; 2],
            pads: [Vec::new(), Vec::new()],
            on_board: Vec::new(),
            pins: Vec::new(),
            ends: Vec::new(),
        }
    }
}

pub(crate) struct Body {
    /// Its parts and their places to the anchor before any turn.
    pub parts: Vec<(u32, Placement)>,
    /// The places of the same parts in its other shapes.
    others: Vec<Vec<Placement>>,
    pub pins: Vec<Pin>,
    /// The nets of the pads of each pose on each side.
    pub pad_nets: [Vec<NetId>; 2],
    /// Which of its parts each of those pads is on, by its place in `parts`.
    pub pad_parts: [Vec<usize>; 2],
    /// By quarter turns, one shape after the other.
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
        let mut pad_nets = [Vec::new(), Vec::new()];
        let mut pad_parts = [Vec::new(), Vec::new()];
        for (n, &part) in parts.iter().enumerate() {
            add_part(&mut flat, &mut pad_nets, rules, part);
            for (own, nets) in pad_parts.iter_mut().zip(&pad_nets) {
                own.resize(nets.len(), n);
            }
        }
        if flat.boxes.iter().all(Vec::is_empty) {
            flat.yard = Rect::around([anchor]).grown(MARGIN);
            flat.boxes[0].push(flat.yard);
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
                inside: p.size.0.min(p.size.1) / 2,
            })
        });
        let place = |f: &Footprint| Placement {
            at: f.place.at - anchor,
            angle: f.place.angle,
        };
        Self {
            parts: footprints().map(|(n, f)| (n, place(f))).collect(),
            others: Vec::new(),
            pins: pins.collect(),
            pad_nets,
            pad_parts,
            start: Spot { at: anchor, turn: 0 },
            moves,
            area: if size.is_empty() { 0.0 } else { area(&size) },
            poses,
        }
    }

    /// Lets it have another shape as well: that of the same parts elsewhere.
    pub fn or(&mut self, other: Self) {
        self.others
            .push(other.parts.into_iter().map(|(_, place)| place).collect());
        self.poses.extend(other.poses);
    }

    /// Lets its front stick out of the board, where that faces before any turn.
    pub fn hang_over(&mut self, faces: f64, overhang: Nm) {
        for (quarter, pose) in (0..).zip(&mut self.poses) {
            let (way, whole) = (way(faces + 90.0 * f64::from(quarter)), pose.yard);
            for r in &mut pose.on_board {
                *r = cut_front(r, &whole, way, overhang);
            }
            pose.on_board.retain(|r| r.min.x < r.max.x && r.min.y < r.max.y);
        }
    }

    /// Has others keep off a strip along one side of it, on the side of the board that a part of it is on.
    pub fn keep_free(&mut self, board: &Board, part: u32, faces: f64, depth: Nm) {
        let Some((_, place)) = self.parts.iter().find(|(p, _)| *p == part) else {
            return;
        };
        let side = usize::from(board.footprints[part as usize].side == Side::Bottom);
        for (quarter, pose) in (0..).zip(&mut self.poses) {
            let way = way(faces + place.angle + 90.0 * f64::from(quarter));
            let by = Point::new(
                (way.0 * depth as f64).round() as Nm,
                (way.1 * depth as f64).round() as Nm,
            );
            // Only what is beyond its own box, as its own parts have their places.
            let yard = pose.yard;
            let beyond = |by: Nm, min: Nm, max: Nm| match by {
                1.. => (max, max + by),
                0 => (min, max),
                _ => (min + by, min),
            };
            let (x, y) = (
                beyond(by.x, yard.min.x, yard.max.x),
                beyond(by.y, yard.min.y, yard.max.y),
            );
            pose.texts[side].push(Rect::around([Point::new(x.0, y.0), Point::new(x.1, y.1)]));
        }
    }

    /// The angle of its first part after some quarter turns.
    pub fn angle(&self, turn: u8) -> f64 {
        let (quarter, places) = self.shape(turn);
        places.first().map_or(0.0, |(_, place)| place.angle) + 90.0 * f64::from(quarter)
    }

    /// The same shape after some more quarter turns. One that can't be turned stays as it is.
    pub fn turned(&self, turn: u8, quarters: u8) -> u8 {
        let turns = self.turns();
        turn - turn % turns + (turn % turns + quarters) % turns
    }

    pub fn has_shapes(&self) -> bool {
        !self.others.is_empty()
    }

    /// In how many ways each shape can be turned.
    fn turns(&self) -> u8 {
        (self.poses.len() / (1 + self.others.len())) as u8
    }

    /// The quarter turns that a pose stands for, and the places of its parts before them.
    fn shape(&self, turn: u8) -> (u8, Vec<(u32, Placement)>) {
        let turns = self.turns();
        let places = match (turn / turns).checked_sub(1) {
            Some(other) => {
                let parts = self.parts.iter().map(|(part, _)| *part);
                parts.zip(self.others[other as usize].iter().copied()).collect()
            }
            None => self.parts.clone(),
        };
        (turn % turns, places)
    }

    /// Where its parts are when it is at `spot`.
    pub fn places(&self, spot: Spot) -> impl Iterator<Item = (u32, Placement)> + use<> {
        let (quarter, parts) = self.shape(spot.turn);
        let turn = f64::from(quarter) * 90.0;
        parts.into_iter().map(move |(part, place)| {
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

/// A body turned about its anchor, which then is the origin.
fn turned(pose: &Pose, anchor: Point, quarter: u8) -> Pose {
    let point = |p: Point| (p - anchor).rotated(f64::from(quarter) * 90.0);
    let turn = |r: &Rect| Rect::around([point(r.min), point(r.max)]);
    let all = |list: &Vec<Rect>| list.iter().map(turn).collect::<Vec<Rect>>();
    let boxes = [all(&pose.boxes[0]), all(&pose.boxes[1])];
    let round = |list: &Vec<Rect>| list.iter().fold(Rect::EMPTY, |all, r| all.union(*r));
    let whole = [round(&boxes[0]), round(&boxes[1])];
    // Where it has nothing but marks, they are all there is.
    let unmarked = |side: usize| match pose.unmarked[side] {
        r if r.is_empty() => whole[side],
        r => turn(&r),
    };
    Pose {
        drawn: [all(&pose.drawn[0]), all(&pose.drawn[1])],
        texts: [all(&pose.texts[0]), all(&pose.texts[1])],
        yard: if pose.yard.is_empty() {
            pose.yard
        } else {
            turn(&pose.yard)
        },
        unmarked: [unmarked(0), unmarked(1)],
        whole,
        boxes,
        pads: [all(&pose.pads[0]), all(&pose.pads[1])],
        on_board: all(&pose.on_board),
        pins: pose.pins.iter().map(|&p| point(p)).collect(),
        ends: pose.ends.iter().map(|&p| point(p)).collect(),
    }
}
