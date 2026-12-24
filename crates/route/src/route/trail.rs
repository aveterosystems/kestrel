//! Which way a route should start, going by where the pointer went.
//!
//! The thresholds are from KiCad's `pcbnew/router/pns_mouse_trail_tracer.cpp`.
//! Copyright (C) 2013-2020 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::{Nm, Point};

use crate::search::Posture;
use crate::shape::{Corners, Heading, Way, on_leg};

/// The way of the pointer since the last corner that was fixed.
pub(super) struct Trail {
    places: Vec<Point>,
    /// The width of the track, which all distances here go by.
    width: Nm,
    posture: Posture,
    /// Whether the user has chosen, or the route has become so long that a change would only disturb.
    is_settled: bool,
    is_chosen: bool,
}

/// How much closer the pointer has to have been to one way than to the other.
const CLEARLY: f64 = 1.55;

/// In widths: nearer than this the pointer has not said anything yet, and further away it has.
const TOO_NEAR: f64 = 6.0;
const FAR: f64 = 30.0;
/// Coming back this near starts afresh.
const BACK: f64 = 10.0;

/// The way of the pointer is thinned out past this many places.
const MOST_PLACES: usize = 128;

impl Trail {
    /// `heading` is the direction of the track that is gone on from, which the next leg keeps if it can.
    pub fn new(start: Point, width: Nm, heading: Option<Heading>) -> Self {
        let is_slanted = heading.is_some_and(Heading::is_diagonal);
        Self {
            places: vec![start],
            width: width.max(1),
            posture: if is_slanted {
                Posture::Slanted
            } else {
                Posture::Straight
            },
            is_settled: false,
            is_chosen: false,
        }
    }

    pub fn posture(&self) -> Posture {
        self.posture
    }

    pub fn is_chosen(&self) -> bool {
        self.is_chosen
    }

    pub fn switch(&mut self) {
        self.posture = self.posture.other();
        self.is_chosen = true;
    }

    pub fn add(&mut self, p: Point, corners: Corners) {
        let start = self.places[0];
        let away = start.distance(p) / self.width as f64;
        if away < BACK && self.is_settled {
            self.is_settled = false;
            self.places.truncate(1);
        }
        self.come_back(p);
        if self.places.last() != Some(&p) {
            self.places.push(p);
        }
        if self.places.len() > MOST_PLACES {
            let mut n = 0;
            self.places.retain(|_| {
                n += 1;
                n % 2 == 1
            });
        }
        if self.is_chosen || self.is_settled || away < TOO_NEAR {
            return;
        }
        if let [Some(straight), Some(slanted)] = corners.ways(start, p) {
            let (straight, slanted) = (self.off(straight), self.off(slanted));
            let least = self.width as f64 / 2.0;
            if straight > slanted * CLEARLY + least {
                self.posture = Posture::Slanted;
            } else if slanted > straight * CLEARLY + least {
                self.posture = Posture::Straight;
            }
        }
        self.is_settled = away > FAR;
    }

    /// Drops what lies after a place that the pointer has come back to.
    fn come_back(&mut self, p: Point) {
        let near = self.width as f64;
        let recent = self.places.len().saturating_sub(3);
        let crossed = self.places[..recent]
            .windows(2)
            .position(|leg| on_leg(p, leg[0], leg[1]).distance(p) <= near);
        if let Some(n) = crossed {
            self.places.truncate(n + 1);
        }
    }

    /// How far the pointer was from a way, on average.
    fn off(&self, way: Way) -> f64 {
        let to_way = |p: Point| {
            let legs = way.legs().map(|(a, b)| on_leg(p, a, b).distance(p));
            legs.fold(f64::INFINITY, f64::min)
        };
        self.places.iter().map(|&p| to_way(p)).sum::<f64>() / self.places.len() as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn posture_after(places: &[(i64, i64)]) -> Posture {
        let mut trail = Trail::new(Point::ZERO, 100, None);
        for &(x, y) in places {
            trail.add(Point::new(x, y), Corners::FortyFive);
        }
        trail.posture()
    }

    #[test]
    fn the_route_starts_the_way_the_pointer_went() {
        assert_eq!(posture_after(&[(400, 0), (800, 20), (1500, 700)]), Posture::Straight);
        assert_eq!(posture_after(&[(300, 300), (700, 690), (1500, 700)]), Posture::Slanted);
        // A straight way says nothing, so the first posture stays.
        assert_eq!(
            posture_after(&[(500, 210), (1000, 415), (1500, 620)]),
            Posture::Straight
        );
    }

    #[test]
    fn a_choice_stays() {
        let mut trail = Trail::new(Point::ZERO, 100, None);
        trail.switch();
        for x in 1..40 {
            trail.add(Point::new(x * 100, (x - 20).max(0) * 100), Corners::FortyFive);
        }
        assert_eq!(trail.posture(), Posture::Slanted);
    }
}
