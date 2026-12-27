//! A corner between two straight tracks, sharp or with an arc in it.

use ecad_model::{Arc3, Nm, Point, Track, TrackShape};
use ecad_rules::ItemId;

use crate::own::{OwnCopper, other_end};
use crate::route::{ends, only};
use crate::shape::unit;
use crate::tidy::{tangent, turn_at};
use crate::tool::Pen;

/// An arc that turns further than this has its corner too far away to be of use, in degrees.
const MOST_TURN: f64 = 170.0;
/// How far a track may point past the corner and still lead into its arc, in radians.
const OFF: f64 = 0.02;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Corner {
    /// Where the two legs meet, or would without the arc.
    pub at: Point,
    /// The arc in it, by its number and the length it takes of each leg.
    pub arc: Option<(u32, f64)>,
    pub legs: [Leg; 2],
    pub pen: Pen,
}

/// One side of a corner.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Leg {
    /// `None` where the arc begins at something else than a straight track.
    pub track: Option<u32>,
    /// Its end at the corner or arc.
    pub near: Point,
    /// Its other end.
    pub far: Point,
}

impl Corner {
    /// The corner where one end of a straight track meets one other alone.
    pub fn sharp(own: OwnCopper, n: u32, at: Point) -> Option<Self> {
        let m = joined(own, n, at)?;
        let leg = |n: u32| {
            let far = far_end(own.track(n), at)?;
            Some(Leg {
                track: Some(n),
                near: at,
                far,
            })
        };
        Some(Self {
            at,
            arc: None,
            legs: [leg(n)?, leg(m)?],
            pen: pen(own.track(n)),
        })
    }

    /// The corner that an arc rounds.
    pub fn of_arc(own: OwnCopper, n: u32) -> Option<Self> {
        let track = own.track(n);
        let TrackShape::Arc(arc) = track.shape else {
            return None;
        };
        if track.locked {
            return None;
        }
        let round = round_corner(&arc)?;
        let mut legs = [arc.start, arc.end].map(|near| Leg {
            track: None,
            near,
            far: near,
        });
        for leg in &mut legs {
            let straight = joined(own, n, leg.near).and_then(|m| Some((m, far_end(own.track(m), leg.near)?)));
            let straight = straight.filter(|&(_, far)| leads_to(far, leg.near, round));
            if let Some((m, far)) = straight {
                (leg.track, leg.far) = (Some(m), far);
            }
        }
        let at = match legs {
            [one, other] if one.track.is_some() && other.track.is_some() => crossing(one, other).unwrap_or(round),
            _ => round,
        };
        let length = (at.distance(arc.start) + at.distance(arc.end)) / 2.0;
        Some(Self {
            at,
            arc: Some((n, length)),
            legs,
            pen: pen(track),
        })
    }

    /// The arc that takes so much of each leg.
    pub fn arc_of(&self, length: f64) -> Arc3 {
        let [one, other] = self.legs.map(|leg| leg.toward());
        tangent(self.at, one, other, length)
    }

    /// How much an arc of a radius takes of each leg.
    pub fn length_for(&self, radius: f64) -> f64 {
        radius * (self.turn() / 2.0).tan()
    }

    /// How much an arc takes of each leg when its middle is so far from the corner.
    pub fn length_at(&self, depth: f64) -> f64 {
        let half = self.turn() / 2.0;
        self.length_for(depth / (1.0 / half.cos() - 1.0))
    }

    /// How far it turns, in radians.
    pub fn turn(&self) -> f64 {
        let [one, other] = self.legs.map(|leg| leg.toward());
        turn_at(self.at, one, other)
    }
}

impl Leg {
    /// A place on it away from the corner. That of a track says best which way it goes.
    fn toward(&self) -> Point {
        if self.track.is_some() { self.far } else { self.near }
    }
}

/// The straight track that alone meets another track at a place, as wide as that.
fn joined(own: OwnCopper, n: u32, at: Point) -> Option<u32> {
    let track = own.track(n);
    let [ItemId::Track(m)] = own.at(at, only(track.layer), ItemId::Track(n))[..] else {
        return None;
    };
    let other = own.track(m);
    let (start, end) = ends(other);
    let is_line = !other.locked && matches!(other.shape, TrackShape::Line { .. });
    (is_line && other.width == track.width && (start == at || end == at)).then_some(m)
}

fn far_end(track: &Track, near: Point) -> Option<Point> {
    match ends(track) {
        (start, end) if start == near => Some(end),
        (start, end) if end == near => Some(start),
        _ => other_end(track, near),
    }
}

/// Where the lines along an arc at its ends meet.
fn round_corner(arc: &Arc3) -> Option<Point> {
    let sweep = arc.sweep()?;
    if !(1.0..=MOST_TURN).contains(&sweep.by.abs().to_degrees()) {
        return None;
    }
    let half = sweep.by / 2.0;
    let (along, far) = (sweep.from + half, sweep.radius / half.cos());
    Some(Point::new(
        (sweep.cx + far * along.cos()).round() as Nm,
        (sweep.cy + far * along.sin()).round() as Nm,
    ))
}

/// Whether a track goes straight on to a corner behind its end.
fn leads_to(far: Point, near: Point, corner: Point) -> bool {
    far != near && near != corner && turn_at(near, far, corner) < OFF
}

/// Where two legs meet when they go on.
fn crossing(one: Leg, other: Leg) -> Option<Point> {
    let (a, b) = (unit(one.far, one.near), unit(other.far, other.near));
    let cross = a.0 * b.1 - a.1 * b.0;
    let d = other.near - one.near;
    let far = (d.x as f64 * b.1 - d.y as f64 * b.0) / cross;
    let go = |from: Nm, step: f64| from + (step * far).round() as Nm;
    (cross.abs() > 1e-6).then(|| Point::new(go(one.near.x, a.0), go(one.near.y, a.1)))
}

pub(super) fn pen(track: &Track) -> Pen {
    Pen {
        net: track.net,
        width: track.width,
        layer: track.layer,
    }
}
