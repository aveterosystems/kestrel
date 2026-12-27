//! How good a place for a name is by itself, before the other names are looked at.

use std::collections::HashSet;

use ecad_check::drc::Silkscreen;
use ecad_model::{Board, Nm, Point, Rect};
use ecad_rules::ItemId;
use ecad_rules::shape::Outline;

use super::body::{Body, boxed};
use super::label::{Label, Spot};
use super::spots::{Choice, beside, inside, way};

/// What a finding costs. Everything else is a share of it.
const FINDING: f64 = 1.0;
/// Under another part, where nobody can read it once that is fitted.
const COVERED: f64 = 0.6;
/// Over its own part.
const OVER_OWN: f64 = 0.4;
/// Wholly beside the board, where nothing is printed.
const OFF_BOARD: f64 = 0.9;
/// Read from neither of the two directions.
const ASKEW: f64 = 0.8;
/// Nearer to another part than to its own.
const ASTRAY: f64 = 0.25;
/// Nearer to something than [`ROOM`].
const TIGHT: f64 = 0.1;
/// Each step to smaller letters.
const SMALLER: f64 = 0.15;
/// Another place than it has, so that names that are fine stay.
const MOVED: f64 = 0.02;

/// How far names keep from things where there is room for it, as the silkscreen is never exactly in place.
const ROOM: Nm = 100_000;
/// A name further from its part than this is hard to find.
const FAR: Nm = 2_000_000;

/// The board round the names.
pub(super) struct Surroundings<'a> {
    silkscreen: &'a Silkscreen<'a>,
    board: &'a Board,
    bodies: &'a [Body],
    /// The names that get a place, which are in nobody's way until they have one.
    names: HashSet<ItemId>,
}

impl<'a> Surroundings<'a> {
    pub fn new(silkscreen: &'a Silkscreen, board: &'a Board, bodies: &'a [Body], labels: &[Label]) -> Self {
        Self {
            silkscreen,
            board,
            bodies,
            names: labels.iter().map(|label| label.id).collect(),
        }
    }

    /// Gives a name the place it has and those beside its part.
    pub fn look_beside(&self, label: &mut Label) {
        let near = self.near(label);
        let mut now = self.judge(label, (0, Point::ZERO), 0.0, &near);
        let look = &label.looks[0];
        let is_upright = [0.0, 90.0].contains(&look.angle);
        now.cost += if is_upright { 0.0 } else { ASKEW };
        now.cost += if self.silkscreen.is_on_board(&look.outline) {
            0.0
        } else {
            OFF_BOARD
        };
        label.spots.push(now);
        let around = self.around(label);
        for look in 1..label.looks.len() {
            let choices = |size, is_turned| beside(&around, size, is_turned);
            self.add(label, look, MOVED, &near, choices);
        }
        keep_the_best(&mut label.spots);
    }

    /// Adds smaller letters beside its part, whose looks these are, and places over the part.
    pub fn look_further(&self, label: &mut Label, smaller: std::ops::Range<usize>) {
        let near = self.near(label);
        let around = self.around(label);
        for look in 1..label.looks.len() {
            // Each size has two looks.
            let is_smaller = smaller.contains(&look);
            let step = if is_smaller { 1 + (look - smaller.start) / 2 } else { 0 };
            let cost = MOVED + SMALLER * step as f64;
            if is_smaller {
                self.add(label, look, cost + SMALLER, &near, |size, is_turned| {
                    beside(&around, size, is_turned)
                });
            }
            self.add(label, look, cost, &near, |size, _| inside(&around, size));
        }
        keep_the_best(&mut label.spots);
    }

    fn add(
        &self,
        label: &mut Label,
        look: usize,
        cost: f64,
        near: &[&Body],
        choices: impl Fn(Point, bool) -> Vec<Choice>,
    ) {
        let (at, letters, angle) = {
            let look = &label.looks[look];
            (look.at, look.outline.bounds, look.angle)
        };
        for choice in choices(letters.max - letters.min, angle != 0.0) {
            let by = way(at, &letters, choice.middle);
            if self.silkscreen.is_on_board(&boxed(&shifted(&letters, by))) {
                let spot = self.judge(label, (look, by), cost + choice.cost, near);
                label.spots.push(spot);
            }
        }
    }

    fn judge(&self, label: &Label, (look, by): (usize, Point), mut cost: f64, near: &[&Body]) -> Spot {
        let bounds = shifted(&label.looks[look].outline.bounds, by);
        let mut spot = Spot {
            look,
            by,
            bounds,
            findings: 0,
            is_covered: false,
            cost,
        };
        let (text, outline) = (label.text(&spot), label.outline(&spot));
        let is_left_out = |id: ItemId| self.names.contains(&id);
        let findings = |outline: &Outline| {
            let text = (&text, label.footprint);
            self.silkscreen.findings(label.id, text, outline, &is_left_out)
        };
        let whole = boxed(&bounds);
        // Most places are clear, and a box is far quicker to look at than letters.
        if findings(&whole.grown(ROOM)) > 0 {
            spot.findings = findings(&outline);
            if spot.findings == 0 && findings(&outline.grown(ROOM)) > 0 {
                cost += TIGHT;
            }
        }
        let far = |body: &Body, limit: Nm| whole.nearest(&body.outline, limit as f64).map(|near| near.distance);
        let own = far(&self.bodies[label.part as usize], FAR).unwrap_or(FAR as f64);
        let nearest = near.iter().filter_map(|body| far(body, FAR)).fold(FAR as f64, f64::min);
        spot.is_covered = nearest <= 0.0;
        cost += match (nearest <= 0.0, own <= 0.0) {
            (true, _) => COVERED,
            (_, true) => OVER_OWN,
            _ if nearest < own || own >= FAR as f64 => ASTRAY,
            _ => 0.0,
        };
        spot.cost = cost + FINDING * spot.findings as f64;
        spot
    }

    fn around(&self, label: &Label) -> Rect {
        self.bodies[label.part as usize].outline.bounds
    }

    /// The other parts on the side of a name that it could be under or next to.
    fn near(&self, label: &Label) -> Vec<&'a Body> {
        let side = self.board.layers[label.layer.0 as usize].side;
        let size = |r: &Rect| (r.max.x - r.min.x).max(r.max.y - r.min.y);
        let name = label
            .looks
            .iter()
            .map(|look| size(&look.outline.bounds))
            .max()
            .unwrap_or(0);
        let reach = self
            .around(label)
            .grown(name + 2 * FAR)
            .union(label.looks[0].outline.bounds.grown(FAR));
        let others = self.bodies.iter().enumerate();
        others
            .filter(|(part, body)| {
                *part != label.part as usize && body.side == side && body.outline.bounds.intersects(&reach)
            })
            .map(|(_, body)| body)
            .collect()
    }
}

/// Leaves out the places that are worse than the best one with another name in its way. The first stays, which is where
/// the name is.
fn keep_the_best(spots: &mut Vec<Spot>) {
    let best = spots.iter().map(|spot| spot.cost).fold(f64::INFINITY, f64::min);
    let mut is_first = true;
    spots.retain(|spot| std::mem::take(&mut is_first) || spot.cost <= best + FINDING);
}

fn shifted(r: &Rect, by: Point) -> Rect {
    Rect {
        min: r.min + by,
        max: r.max + by,
    }
}
