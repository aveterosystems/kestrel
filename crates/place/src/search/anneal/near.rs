//! What two bodies next to each other cost: too close, close to where tracks have to come out, or out of line.

use ecad_model::{NetId, Nm, Point, Rect, to_mm};

use super::Anneal;
use crate::scene::{Body, ROOM_FOR_NAMES, Scene, Spot, WAY_OUT, moved, overlap, separation};

/// Bodies closer than this look as if they belong in one row.
const ROW: Nm = 1_500_000;
/// The same for bodies of one size.
const ROW_OF_ALIKE: Nm = 2_500_000;
/// Sizes that differ by less are one.
const SAME: Nm = 10_000;
/// Closer to one line than this is in line.
const IN_LINE: Nm = 50_000;
/// From here on two bodies look apart on purpose instead of nearly in line.
const OUT_OF_LINE: Nm = 600_000;

/// What a millimetre of a channel costs even without tracks.
const ALWAYS: f64 = 0.5;

impl Anneal<'_> {
    /// What a body costs with all the others where they are, but for some.
    pub(super) fn near(&self, body: usize, is_left_out: impl Fn(usize) -> bool) -> f64 {
        let mut cost = 0.0;
        for side in 0..2 {
            let own = self.boxes[side][body];
            if own.is_empty() {
                continue;
            }
            self.coarse[side].at(&own.grown(self.reach), |other| {
                let r = &self.boxes[side][other];
                let across = (r.min.x - own.max.x).max(own.min.x - r.max.x);
                let down = (r.min.y - own.max.y).max(own.min.y - r.max.y);
                if across.max(down) < self.reach && other != body && !is_left_out(other) {
                    cost += self.pair(body, other, side, (across, down));
                }
            });
        }
        let others = || (0..self.spots.len()).filter(|other| *other != body && !is_left_out(*other));
        for (chip, side) in self.scene.ways_out.through() {
            let over = |part: usize| self.over_pins(chip, part, side);
            if chip == body {
                cost += others().map(over).sum::<f64>();
            } else if !is_left_out(chip) {
                cost += over(body);
            }
        }
        for &other in &self.scene.drawn_past {
            if other != body && !is_left_out(other) {
                cost += self.weights.drawn * (self.inside(body, other) + self.inside(other, body));
            }
        }
        if !self.scene.pose(body, self.spots[body]).drawn.iter().all(Vec::is_empty) {
            let others = others().filter(|other| !self.scene.drawn_past.contains(other));
            cost += self.weights.drawn * others.map(|other| self.inside(other, body)).sum::<f64>();
        }
        for &other in &self.scene.with_texts {
            if other == body {
                cost += others().map(|other| self.on_texts_of(other, body)).sum::<f64>();
            } else if !is_left_out(other) {
                cost += self.on_texts_of(body, other);
            }
        }
        let parts = self.scene.bodies[body].parts.len() as f64;
        let on_text = parts * self.on(body, &self.scene.ground.texts).min(1.0);
        cost + self.weights.over * self.off_board(body) + self.weights.text * on_text
    }

    fn pair(&self, a: usize, b: usize, side: usize, (across, down): (Nm, Nm)) -> f64 {
        let gap = self.scene.gap(a, b);
        let mut apart = across.max(down);
        if apart < gap.max(self.scene.strict.most) {
            let mut into = if apart < gap { self.into(a, b, side, gap) } else { 0 };
            let spot = |body: usize| (&self.scene.bodies[body], self.spots[body]);
            into = into.max(self.scene.strict.short(spot(a), spot(b), side));
            if into > 0 {
                // The constant has even the slightest overlap cost something.
                return self.weights.over * (to_mm(into) + 0.2);
            }
            apart = apart.max(gap);
        }
        // One beside a mark is as close as it would be without that.
        let unmarked = |body: usize| {
            moved(
                &self.scene.pose(body, self.spots[body]).unmarked[side],
                self.spots[body].at,
            )
        };
        apart = apart.max(separation(&unmarked(a), &unmarked(b)));
        let short = self.scene.spare.between(a, b, side) - (apart - gap);
        let short = to_mm(short.max(0)) / to_mm(ROOM_FOR_NAMES);
        let room = if self.scene.spare.in_one_block(a, b) {
            self.weights.room
        } else {
            self.weights.apart
        };
        self.in_the_way(a, b, apart - gap)
            + self.shut_in(a, b, side)
            + room * short * short
            + self.out_of_row(a, b, side, (across, down))
    }

    /// What it costs that two bodies leave the tracks between them less room than they need.
    fn in_the_way(&self, a: usize, b: usize, apart: Nm) -> f64 {
        let short = |of: Nm| to_mm((of - apart).max(0));
        if self.scene.spare.belong_together(a, b) {
            return 0.0;
        }
        let tracks = f64::from(self.scene.channels.between(a, b));
        (ALWAYS + self.weights.channel * tracks) * short(self.channels[a] + self.channels[b])
    }

    /// What it costs that one stands in front of pins of the other that it doesn't serve.
    fn shut_in(&self, a: usize, b: usize, side: usize) -> f64 {
        let blocked = |chip: usize, part: usize| {
            let part = (&self.scene.bodies[part], self.spots[part]);
            self.scene.ways_out.blocked((chip, self.spots[chip]), part, side)
        };
        self.weights.shut_in * to_mm(blocked(a, b) + blocked(b, a))
    }

    /// What it costs that a part stands where the vias of pins on the other side of the board have to go.
    fn over_pins(&self, chip: usize, part: usize, side: usize) -> f64 {
        let part = (&self.scene.bodies[part], self.spots[part]);
        let blocked = self
            .scene
            .ways_out
            .blocked_through((chip, self.spots[chip]), part, side);
        self.weights.shut_in * to_mm(blocked)
    }

    /// How far a body is in one that is drawn past its courtyard, in millimetres.
    fn inside(&self, body: usize, drawn: usize) -> f64 {
        let spot = self.spots[drawn];
        self.on(body, &placed(&self.scene.pose(drawn, spot).drawn, spot))
    }

    /// What it costs that a body is where texts about another are to go.
    fn on_texts_of(&self, body: usize, other: usize) -> f64 {
        let spot = self.spots[other];
        let on_text = self.on(body, &placed(&self.scene.pose(other, spot).texts, spot));
        self.weights.text * on_text.min(1.0)
    }

    /// People look for order: small parts next to each other are to be in line, and those that are alike side by side.
    fn out_of_row(&self, a: usize, b: usize, side: usize, (across, down): (Nm, Nm)) -> f64 {
        let is_alike = self.sizes[a] == self.sizes[b];
        let is_far = across.max(down) >= if is_alike { ROW_OF_ALIKE } else { ROW };
        // Two that lie corner to corner are in no row.
        if is_far || across.min(down) >= 0 || !(is_alike || self.is_small[a] && self.is_small[b]) {
            return 0.0;
        }
        let (one, other) = (self.boxes[side][a], self.boxes[side][b]);
        let off = |low: Nm, high: Nm, middle: Nm| low.abs().min(high.abs()).min((middle / 2).abs());
        let (low, high) = (one.min - other.min, one.max - other.max);
        let off = if across > down {
            off(low.y, high.y, low.y + high.y)
        } else {
            off(low.x, high.x, low.x + high.x)
        };
        let off = (off - IN_LINE).clamp(0, OUT_OF_LINE);
        let size = one.max - one.min;
        let angle = |body: usize| self.scene.bodies[body].angle(self.spots[body].turn);
        // Half a turn does not show, but in their copper.
        if off == 0 && is_alike && (angle(a) - angle(b)).rem_euclid(180.0) < 0.1 && self.meets(a, b) {
            return -self.weights.row * to_mm(size.x.min(size.y));
        }
        self.weights.tidy * off as f64 / OUT_OF_LINE as f64
    }

    /// Whether the closest pads of two parts with two pads are on one net, unless none are.
    fn meets(&self, a: usize, b: usize) -> bool {
        let pins = |body: usize| {
            let (own, spot) = (&self.scene.bodies[body].pins, self.spots[body]);
            let at = &self.scene.pose(body, spot).pins;
            own.iter().zip(at).map(move |(pin, at)| (pin.net, *at + spot.at))
        };
        if [a, b].iter().any(|&body| self.scene.bodies[body].pins.len() != 2) {
            return true;
        }
        let both = || pins(a).flat_map(|one| pins(b).map(move |other| (one, other)));
        let is_joined = |((one, _), (other, _)): &((NetId, Point), (NetId, Point))| one == other && *one != NetId::NONE;
        let distance = |((_, a), (_, b)): ((NetId, Point), (NetId, Point))| a.distance(b);
        let joined = both().filter(is_joined).map(distance).fold(f64::INFINITY, f64::min);
        let others = both()
            .filter(|two| !is_joined(two))
            .map(distance)
            .fold(f64::INFINITY, f64::min);
        joined.is_infinite() || joined <= others
    }

    /// How far one body would have to go to get off another.
    fn into(&self, a: usize, b: usize, side: usize, gap: Nm) -> Nm {
        let (spot_a, spot_b) = (self.spots[a], self.spots[b]);
        let (one, other) = (self.scene.pose(a, spot_a), self.scene.pose(b, spot_b));
        let mut most = 0;
        for x in &one.boxes[side] {
            let x = moved(x, spot_a.at);
            for y in &other.boxes[side] {
                most = most.max(gap - separation(&x, &moved(y, spot_b.at)));
            }
        }
        most
    }

    /// How far a body is off the board or on what forbids it, in millimetres.
    fn off_board(&self, body: usize) -> f64 {
        let spot = self.spots[body];
        if self.scene.is_on_board(body, spot) {
            return 0.0;
        }
        let bounds = self.scene.ground.bounds;
        let out = self.scene.pose(body, spot).on_board.iter().map(|r| {
            let r = moved(r, spot.at);
            let out = |by: Nm| by.max(0);
            out(bounds.min.x - r.min.x)
                + out(bounds.min.y - r.min.y)
                + out(r.max.x - bounds.max.x)
                + out(r.max.y - bounds.max.y)
        });
        1.0 + to_mm(out.max().unwrap_or(0)) + self.on(body, &self.scene.ground.walls)
    }

    /// How far a body would have to go to get off some boxes, in millimetres.
    fn on(&self, body: usize, taken: &[Vec<Rect>; 2]) -> f64 {
        let spot = self.spots[body];
        let pose = self.scene.pose(body, spot);
        let mut most = 0;
        for side in 0..2 {
            for r in &pose.boxes[side] {
                let r = moved(r, spot.at);
                let under = taken[side].iter().filter(|other| overlap(other, &r));
                most = under.map(|other| -separation(&r, other)).fold(most, Nm::max);
            }
        }
        to_mm(most)
    }
}

/// A number for each size of a body, whichever way round it is.
pub(super) fn sizes(scene: &Scene) -> Vec<usize> {
    let mut known: Vec<[Nm; 2]> = Vec::new();
    let mut number = |body: &Body| {
        let whole = &body.poses[0].whole;
        let r = whole[0].union(whole[1]);
        let mut size = [r.max.x - r.min.x, r.max.y - r.min.y];
        size.sort_unstable();
        let is_same = |other: &[Nm; 2]| (0..2).all(|n| (other[n] - size[n]).abs() <= SAME);
        known.iter().position(is_same).unwrap_or_else(|| {
            known.push(size);
            known.len() - 1
        })
    };
    scene.bodies.iter().map(&mut number).collect()
}

/// Bodies further apart than this cost each other nothing.
pub(super) fn reach(scene: &Scene, channels: &[Nm]) -> Nm {
    let channel = channels.iter().copied().max().unwrap_or(0);
    ROW_OF_ALIKE
        .max(scene.strict.most)
        .max(scene.largest_gap() + (2 * channel).max(scene.spare.most()).max(WAY_OUT))
}

pub(super) fn channels(scene: &Scene, factor: f64) -> Vec<Nm> {
    let wide = |body| scene.channels.beside(body) * factor;
    (0..scene.bodies.len()).map(|body| wide(body) as Nm).collect()
}

fn placed(boxes: &[Vec<Rect>; 2], spot: Spot) -> [Vec<Rect>; 2] {
    [0, 1].map(|side| boxes[side].iter().map(|r| moved(r, spot.at)).collect())
}
