//! Rings that go right round the surface, made into rings that close.

use std::f64::consts::{FRAC_PI_2, TAU};

use glam::DVec2;

use super::unrolling::Loop;
use super::{Corner, Cut, area};
use crate::surface::Surface;

impl Cut<'_> {
    /// Joins rings that go right round the surface in pairs, or to the pole when there is no other.
    /// The outer ring comes first.
    pub(super) fn close(&self, loops: Vec<Loop>) -> Vec<Vec<Corner>> {
        let (mut open, shut): (Vec<Loop>, Vec<Loop>) = loops.into_iter().partition(|l| l.turns != [0, 0]);
        let mut out: Vec<Vec<Corner>> = shut.into_iter().map(|l| l.corners).collect();
        while let Some(a) = open.pop() {
            let way = usize::from(a.turns[0] == 0);
            let other = open.iter().position(|b| b.turns[way] == -a.turns[way]);
            out.push(match other.map(|i| open.swap_remove(i)) {
                Some(b) => self.join_pair(&a, b, way),
                None => self.join_pole(&a, way),
            });
        }
        let largest = (0..out.len()).max_by(|&i, &j| area(&out[i]).abs().total_cmp(&area(&out[j]).abs()));
        if let Some(outer) = largest.map(|i| out.swap_remove(i)) {
            out.iter_mut().for_each(|hole| self.move_into(hole, &outer));
            out.insert(0, outer);
        }
        out
    }

    /// The whole of a surface that closes on itself.
    pub(super) fn bare(&self) -> Option<Vec<Corner>> {
        let (lo, hi) = match self.surface {
            Surface::Sphere(..) => (DVec2::new(0.0, -FRAC_PI_2), DVec2::new(TAU, FRAC_PI_2)),
            Surface::Torus(..) => (DVec2::ZERO, DVec2::splat(TAU)),
            _ => return None,
        };
        let mut ring = vec![(lo, self.surface.at(lo.x, lo.y))];
        for to in [DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y), lo] {
            self.carry_on(&mut ring, to);
            ring.push((to, self.surface.at(to.x, to.y)));
        }
        ring.pop();
        Some(ring)
    }

    /// Carries on the ring almost to `to`, with points on the way as close as the surface asks for.
    fn carry_on(&self, ring: &mut Vec<Corner>, to: DVec2) {
        let Some(&(from, _)) = ring.last() else { return };
        let count = (to - from).abs() / self.surface.steps(from.min(to), from.max(to), self.tolerance);
        let n = count.max_element().ceil().clamp(1.0, 1000.0) as usize;
        ring.extend((1..n).map(|i| {
            let at = from + (to - from) * (i as f64 / n as f64);
            (at, self.surface.at(at.x, at.y))
        }));
    }

    /// The corners of a ring that goes round, with the first again at the end, a turn further on.
    fn whole(&self, ring: &Loop, way: usize) -> Vec<Corner> {
        let mut corners = ring.corners.clone();
        let mut end = corners[0];
        end.0[way] += ring.turns[way] as f64 * self.period[way];
        corners.push(end);
        corners
    }

    /// The strip between two rings that go round opposite ways.
    fn join_pair(&self, a: &Loop, b: Loop, way: usize) -> Vec<Corner> {
        let period = self.period;
        let mut ring = self.whole(a, way);
        let end = ring[ring.len() - 1].0;
        let mut other = self.whole(&self.start_near(b, end, way), way);
        let mut by = DVec2::ZERO;
        by[way] = ((end[way] - other[0].0[way]) / period[way]).round() * period[way];
        other.iter_mut().for_each(|c| c.0 += by);
        // Which side of a ring that goes round is filled only shows once the two are joined.
        let both: Vec<Corner> = ring.iter().chain(&other).copied().collect();
        if area(&both) * self.sign() < 0.0 && period[1 - way] > 0.0 {
            let turned = if way == 0 { 1.0 } else { -1.0 };
            let up = period[1 - way] * self.sign() * a.turns[way].signum() as f64 * turned;
            other.iter_mut().for_each(|c| c.0[1 - way] += up);
        }
        let start = ring[0].0;
        self.carry_on(&mut ring, other[0].0);
        ring.extend(other);
        self.carry_on(&mut ring, start);
        ring
    }

    /// The same ring, from its corner nearest to `end`.
    fn start_near(&self, ring: Loop, end: DVec2, way: usize) -> Loop {
        let period = self.period[way];
        let gap = |c: &Corner| {
            let d = (c.0[way] - end[way]) / period;
            (d - d.round()).abs()
        };
        let old = &ring.corners;
        let first = (0..old.len()).min_by(|&i, &j| gap(&old[i]).total_cmp(&gap(&old[j])));
        let first = first.unwrap_or(0);
        let mut corners = old[first..].to_vec();
        for c in &old[..first] {
            let mut c = *c;
            c.0[way] += ring.turns[way] as f64 * period;
            corners.push(c);
        }
        Loop { corners, ..ring }
    }

    /// The cap between a ring that goes round and the pole on its filled side.
    fn join_pole(&self, a: &Loop, way: usize) -> Vec<Corner> {
        let ring = self.whole(a, way);
        let (start, end) = (ring[0].0, ring[ring.len() - 1].0);
        for v in self.poles() {
            let mut cap = ring.clone();
            let p = self.surface.at(0.0, v);
            self.carry_on(&mut cap, DVec2::new(end.x, v));
            cap.extend([(DVec2::new(end.x, v), p), (DVec2::new(start.x, v), p)]);
            self.carry_on(&mut cap, start);
            if area(&cap) * self.sign() > 0.0 {
                return cap;
            }
        }
        ring
    }

    /// The second coordinate of every place the surface comes together in.
    fn poles(&self) -> Vec<f64> {
        match self.surface {
            Surface::Sphere(..) => vec![-FRAC_PI_2, FRAC_PI_2],
            Surface::Cone(_, r, grow) if *grow != 0.0 => vec![-r / grow],
            Surface::Revolution(curve, _) => curve.range().map_or(vec![], |(a, b)| vec![a, b]),
            _ => vec![],
        }
    }

    /// A hole can be a turn away from the ring it lies in.
    fn move_into(&self, hole: &mut [Corner], outer: &[Corner]) {
        let ways = self.period.map(|p| if p > 0.0 { 2 } else { 0 });
        let tries = (-ways[0]..=ways[0]).flat_map(|i| (-ways[1]..=ways[1]).map(move |j| (i, j)));
        let by = tries
            .map(|(i, j)| DVec2::new(i as f64 * self.period[0], j as f64 * self.period[1]))
            .filter(|by| hole.first().is_some_and(|c| inside(c.0 + *by, outer)))
            .min_by(|a, b| a.length().total_cmp(&b.length()));
        if let Some(by) = by {
            hole.iter_mut().for_each(|c| c.0 += by);
        }
    }
}

fn inside(p: DVec2, ring: &[Corner]) -> bool {
    let next = ring.iter().cycle().skip(1);
    ring.iter()
        .zip(next)
        .filter(|(a, b)| (a.0.y > p.y) != (b.0.y > p.y))
        .fold(false, |odd, (a, b)| {
            odd ^ (p.x < (b.0.x - a.0.x) * (p.y - a.0.y) / (b.0.y - a.0.y) + a.0.x)
        })
}
