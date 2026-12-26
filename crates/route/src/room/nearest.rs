//! The nearest place with room.

use std::sync::Arc;

use ecad_model::{Nm, Point};
use ecad_rules::shape::crossing;

use super::{Obstacle, Room};
use crate::shape::nearest_on_ring;

/// How many places are tried, and how many things may be looked at for that.
const MOST_TRIES: usize = 80;
const MOST_WORK: u64 = 1_500;

/// How often the things in the way of the places found so far are looked at too.
const ROUNDS: usize = 4;

/// The place nearest to `p` that every one of `rooms` has room for, if there is one close by.
///
/// It is on the ring round whatever is in the way at `p`, or on that of the next thing.
pub(crate) fn nearest(rooms: &mut [&mut Room], p: Point) -> Option<Point> {
    nearest_where(rooms, p, |_| true)
}

/// The same among the places that `is_right` agrees to.
pub(crate) fn nearest_where(rooms: &mut [&mut Room], p: Point, is_right: impl Fn(Point) -> bool) -> Option<Point> {
    let mut known: Vec<(usize, Obstacle)> = Vec::new();
    let mut rings: Vec<Arc<[Point]>> = Vec::new();
    let (mut places, mut tried) = (vec![p], 0);
    let most = work(rooms) + MOST_WORK;
    for _ in 0..ROUNDS {
        places.sort_by(|a, b| a.distance(p).total_cmp(&b.distance(p)));
        places.dedup();
        let mut next = Vec::new();
        for place in std::mem::take(&mut places) {
            let by = first(rooms, place);
            if by.is_none() && is_right(place) {
                return Some(place);
            }
            tried += 1;
            if tried > MOST_TRIES || work(rooms) > most {
                return None;
            }
            let Some(by) = by.filter(|by| !known.contains(by)) else {
                continue;
            };
            known.push(by);
            let ring = rooms[by.0].ring(by.1, place);
            next.extend(nearest_on_ring(p, &ring));
            next.extend(ring.iter().copied());
            next.extend(rings.iter().flat_map(|other| crossings(&ring, other)));
            rings.push(ring);
        }
        places = next;
    }
    None
}

fn work(rooms: &[&mut Room]) -> u64 {
    rooms.iter().map(|room| room.work()).sum()
}

fn first(rooms: &mut [&mut Room], place: Point) -> Option<(usize, Obstacle)> {
    let mut rooms = rooms.iter_mut().enumerate();
    rooms.find_map(|(n, room)| Some((n, room.first(place, place)?)))
}

/// Where the sides of two rings cross, as there may be room in the corner between two things.
fn crossings(a: &[Point], b: &[Point]) -> Vec<Point> {
    let sides = |ring: &[Point]| -> Vec<(Point, Point)> {
        ring.iter().copied().zip(ring.iter().copied().cycle().skip(1)).collect()
    };
    let (a, b) = (sides(a), sides(b));
    let is_beside = |s: (Nm, Nm), t: (Nm, Nm)| s.0.max(s.1) < t.0.min(t.1) || t.0.max(t.1) < s.0.min(s.1);
    // Rings can be long, and most sides are nowhere near each other.
    let are_apart = |(a, b): (Point, Point), (c, d): (Point, Point)| {
        is_beside((a.x, b.x), (c.x, d.x)) || is_beside((a.y, b.y), (c.y, d.y))
    };
    a.iter()
        .flat_map(|&s| {
            b.iter()
                .filter(move |&&t| !are_apart(s, t))
                .filter_map(move |&t| crossing(s, t))
        })
        .collect()
}
