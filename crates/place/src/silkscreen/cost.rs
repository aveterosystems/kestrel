//! How good a place for a text is by itself, before the others are looked at.

use std::collections::HashSet;

use ecad_check::drc::Silkscreen;
use ecad_model::{Nm, Point, Rect, Text, Via};
use ecad_rules::shape::Outline;
use ecad_rules::{ItemId, Rules};

use super::body::{Body, boxed};
use super::caption::Way;
use super::label::{Label, Look, Spot, shifted};
use super::row::is_readable;
use super::spots::{Choice, beside, inside, way};

/// What a finding costs. Everything else is a share of it.
const FINDING: f64 = 1.0;
/// Under another part, where nobody can read it once that is fitted.
const COVERED: f64 = 0.8;
/// Over its own part.
const OVER_OWN: f64 = 0.4;
/// Wholly beside the board, where nothing is printed.
const OFF_BOARD: f64 = 0.9;
/// Read from neither of the two directions.
const ASKEW: f64 = 0.8;
/// Nearer to another part than to its own.
const ASTRAY: f64 = 0.25;
/// Nearer to another connector than to its own, though it has the name of its own.
const MISTAKEN: f64 = 0.4;
/// Nearer to something than [`ROOM`].
const TIGHT: f64 = 0.1;
/// Each step to smaller letters.
const SMALLER: f64 = 0.15;
/// For each step that the texts of a staggered row are further out on average.
const STAGGERED: f64 = 0.025;
/// Another place than it has, so that texts that are fine stay.
pub(super) const MOVED: f64 = 0.02;

/// Over a via, whose hole breaks up the letters even where solder mask covers it.
const OVER_VIA: f64 = 0.08;
/// Captions get the better places, so what isn't best for them costs this many times as much.
const CAPTION: f64 = 3.0;

/// How far texts keep from things where there is room for it, as the silkscreen is never exactly in place.
const ROOM: Nm = 100_000;
/// The same for the name of the board, which stands by itself.
const TITLE_ROOM: Nm = 700_000;
/// A name further from its part than this is hard to find.
const FAR: Nm = 2_000_000;
/// The same for a caption, which stands beyond those of the pins.
const CAPTION_FAR: Nm = 6_000_000;
/// Makers cut off what is nearer to the edge than this, where they mill the board or score it.
const MILLED_EDGE: Nm = 250_000;
const SCORED_EDGE: Nm = 450_000;

/// The board round the texts.
pub(super) struct Surroundings<'a> {
    silkscreen: &'a Silkscreen<'a>,
    /// By their places in the board's list of parts.
    bodies: &'a [Body],
    /// The rings of its vias.
    vias: Vec<Rect>,
    /// What gets a place or goes away, and is in nobody's way until it has one.
    left_out: HashSet<ItemId>,
}

impl<'a> Surroundings<'a> {
    pub fn new(silkscreen: &'a Silkscreen, rules: &Rules, bodies: &'a [Body], left_out: HashSet<ItemId>) -> Self {
        let ring = |via: &Via| Rect::around([via.at]).grown(via.size / 2);
        Self {
            silkscreen,
            bodies,
            vias: rules.board().vias.iter().map(ring).collect(),
            left_out,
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
            let choices = |size, is_turned| beside(&around, size, is_turned, false);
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
                    beside(&around, size, is_turned, false)
                });
            }
            self.add(label, look, cost, &near, |size, _| inside(&around, size));
        }
        keep_the_best(&mut label.spots);
    }

    /// Gives a caption those of some places that it can have.
    pub fn look_for(&self, label: &mut Label, ways: Vec<Way>, cost_of_all: f64) {
        for (look, places) in ways {
            label.looks.push(look);
            let look = label.looks.len() - 1;
            let near = self.near(label);
            for (by, cost) in places {
                if let Some(mut spot) = self.free(label, (look, by), cost, &near) {
                    spot.cost = spot.cost * CAPTION + cost_of_all;
                    label.spots.push(spot);
                }
            }
        }
    }

    /// Gives a row of pins places where each text is as near to its pin as it can be. `pins` has the texts of each pin
    /// at growing distances.
    pub fn look_for_staggered(&self, rules: &Rules, label: &mut Label, pins: Vec<Vec<Text>>, cost: f64) {
        let near = self.near(label);
        let mut steps = 0;
        let mut texts = Vec::new();
        for pin in &pins {
            let is_free = |text: &Text| {
                let Some(look) = Look::of(rules, None, vec![text.clone()], None) else {
                    return false;
                };
                label.looks.push(look);
                let spot = self.free(label, (label.looks.len() - 1, Point::ZERO), 0.0, &near);
                label.looks.pop();
                spot.is_some()
            };
            let Some(step) = pin.iter().position(is_free) else {
                return;
            };
            steps += step;
            texts.push(pin[step].clone());
        }
        let look = Look::of(rules, None, texts, None).filter(|look| is_readable(&look.boxes));
        let cost = cost + STAGGERED * steps as f64 / pins.len().max(1) as f64;
        let ways = look.map(|look| (look, vec![(Point::ZERO, cost)]));
        self.look_for(label, ways.into_iter().collect(), MOVED);
    }

    /// A spot for a caption, unless it is on a pad, over a part or at the edge of the board.
    fn free(&self, label: &Label, (look, by): (usize, Point), cost: f64, near: &[&Body]) -> Option<Spot> {
        let bounds = boxed(&shifted(&label.looks[look].outline.bounds, by));
        if !self.silkscreen.is_on_board(&bounds) || self.silkscreen.is_near_edge(&bounds, MILLED_EDGE) {
            return None;
        }
        let spot = self.judge(label, (look, by), cost, near);
        let is_free = spot.findings == 0 && !spot.is_covered && !self.is_over_own(label, &spot);
        is_free.then_some(spot)
    }

    fn is_over_own(&self, label: &Label, spot: &Spot) -> bool {
        let look = &label.looks[spot.look];
        let own = label.part.map(|part| &self.bodies[part as usize]);
        own.filter(|own| own.side == look.side).is_some_and(|own| {
            let is_over = |r: &Rect| own.outline.touches(&boxed(&shifted(r, spot.by)));
            look.boxes.iter().any(is_over)
        })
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
        let look_of = &label.looks[look];
        let mut spot = Spot {
            look,
            by,
            bounds: shifted(&look_of.outline.bounds, by),
            findings: 0,
            is_covered: false,
            cost: 0.0,
        };
        let boxes: Vec<Rect> = look_of.boxes.iter().map(|r| shifted(r, by)).collect();
        let whole = Outline::new(boxes.iter().flat_map(|r| boxed(r).parts).collect());
        let (findings, is_tight) = self.findings(label, &spot, &whole);
        spot.findings = findings;
        cost += if is_tight { TIGHT } else { 0.0 };
        cost += OVER_VIA * self.vias_under(&boxes) as f64;

        let reach = if label.is_name() { FAR } else { CAPTION_FAR };
        let around = spot.bounds.grown(reach);
        let far = |body: &Body| {
            let is_near = body.outline.bounds.intersects(&around);
            let near = is_near.then(|| whole.nearest(&body.outline, reach as f64)).flatten();
            near.map_or(reach as f64, |near| near.distance)
        };
        let nearest = |which: &dyn Fn(&&&Body) -> bool| {
            let on_its_side = near.iter().filter(|body| body.side == look_of.side);
            on_its_side
                .filter(which)
                .map(|body| far(body))
                .fold(reach as f64, f64::min)
        };
        let own = label.part.map(|part| far(&self.bodies[part as usize]));
        let is_mistaken = !label.is_name() && own.is_some_and(|own| nearest(&|body| body.has_caption) < own);
        let nearest = nearest(&|_| true);
        spot.is_covered = nearest <= 0.0 || is_mistaken && !look_of.is_titled;
        cost += if is_mistaken { MISTAKEN } else { 0.0 };
        cost += match own {
            _ if spot.is_covered => COVERED,
            Some(own) if own <= 0.0 => OVER_OWN,
            Some(own) if nearest < own || own >= reach as f64 => ASTRAY,
            _ => 0.0,
        };
        spot.cost = cost + FINDING * spot.findings as f64;
        spot
    }

    /// How many findings there are about it at a spot, and whether it is nearer to something than need be. `whole` is
    /// the boxes round its texts there.
    fn findings(&self, label: &Label, spot: &Spot, whole: &Outline) -> (usize, bool) {
        let Some(text) = label.text(spot) else {
            return (0, false);
        };
        let is_left_out = |id: ItemId| self.left_out.contains(&id);
        let findings = |outline: &Outline| {
            let text = (&text, label.footprint);
            self.silkscreen.findings(label.id, text, outline, &is_left_out)
        };
        let is_at_edge = !label.is_name() && self.silkscreen.is_near_edge(whole, SCORED_EDGE);
        let room = if label.part.is_some() { ROOM } else { TITLE_ROOM };
        // Most places are clear, and a box is far quicker to look at than letters.
        if findings(&whole.grown(room)) == 0 {
            return (0, is_at_edge);
        }
        let outline = label.outline(spot);
        match findings(&outline) {
            0 => (0, is_at_edge || findings(&outline.grown(room)) > 0),
            some => (some, false),
        }
    }

    fn vias_under(&self, boxes: &[Rect]) -> usize {
        let is_under = |via: &&Rect| boxes.iter().any(|r| r.intersects(via));
        self.vias.iter().filter(is_under).count()
    }

    fn around(&self, label: &Label) -> Rect {
        label
            .part
            .map_or(Rect::EMPTY, |part| self.bodies[part as usize].outline.bounds)
    }

    /// The other parts that it could be under or next to, on both sides.
    fn near(&self, label: &Label) -> Vec<&'a Body> {
        let size = |r: &Rect| (r.max.x - r.min.x).max(r.max.y - r.min.y);
        let boxes = label.looks.iter().map(|look| look.outline.bounds);
        let largest = boxes.filter(|r| !r.is_empty()).map(|r| size(&r)).max().unwrap_or(0);
        let far = if label.is_name() { FAR } else { CAPTION_FAR };
        // Where a name is now can be anywhere.
        let now = label.looks[0].outline.bounds.grown(FAR);
        let reach = self.around(label).grown(largest + 2 * far).union(now);
        let others = self.bodies.iter().enumerate().filter(|(n, body)| {
            let is_own = label.part == Some(*n as u32);
            !is_own && (label.part.is_none() || body.outline.bounds.intersects(&reach))
        });
        others.map(|(_, body)| body).collect()
    }
}

/// Leaves out the places that are worse than the best one with another name in its way. The first stays, which is where it is.
fn keep_the_best(spots: &mut Vec<Spot>) {
    let best = spots.iter().map(|spot| spot.cost).fold(f64::INFINITY, f64::min);
    let mut is_first = true;
    spots.retain(|spot| std::mem::take(&mut is_first) || spot.cost <= best + FINDING);
}
