//! Parts of one kind in straight lines, all turned the same way. A board with many like that is read, checked and soldered
//! at a glance, and what joins them runs straight from one to the next.

use ecad_model::{Nm, Point};

use super::{Body, Spot};

/// How much it counts that a part is turned another way than most, as if it stood so far from its line, and less for one
/// that is turned right round, whose pads are in line all the same: what it leads to may well be on the other side.
const TURNED: Nm = 5_000_000;
const ROUND: Nm = 2_000_000;
/// One that is further than this from any line looks to be apart on purpose.
const FAR: Nm = 3_000_000;
/// With so many others it ought to be in line, across or down. With only one, a board falls apart into pairs.
const MATES: usize = 2;

/// Where such a part is in its body, for each way that can be turned, and by which quarter it is turned then.
struct Member {
    body: u32,
    poses: Vec<(Point, usize)>,
}

pub(crate) struct Ranks(Vec<Member>);

impl Ranks {
    /// `None` where there are no two of them.
    pub fn of(parts: &[u32], bodies: &[Body]) -> Option<Self> {
        let member = |part: &u32| {
            let body = bodies
                .iter()
                .position(|body| body.parts.iter().any(|(n, _)| n == part))?;
            let pose = |turn: u8| {
                let spot = Spot { at: Point::ZERO, turn };
                let (_, place) = bodies[body].places(spot).find(|(n, _)| n == part)?;
                Some((place.at, (place.angle / 90.0).round() as usize % 4))
            };
            let poses = (0..bodies[body].poses.len() as u8).filter_map(pose).collect();
            Some(Member {
                body: body as u32,
                poses,
            })
        };
        let members: Vec<Member> = parts.iter().filter_map(member).collect();
        (members.len() > 1).then_some(Self(members))
    }

    pub fn bodies(&self) -> impl Iterator<Item = u32> + '_ {
        self.0.iter().map(|member| member.body)
    }

    /// How far all of them are out of line together, in nanometres.
    pub fn off(&self, spots: &[Spot]) -> f64 {
        let now = |member: &Member| {
            let spot = spots[member.body as usize];
            let (at, quarter) = member.poses[spot.turn as usize];
            (at + spot.at, quarter)
        };
        let places: Vec<(Point, usize)> = self.0.iter().map(now).collect();
        let mut turned = [0; 4];
        places.iter().for_each(|(_, quarter)| turned[*quarter] += 1);
        let most = (0..4).max_by_key(|&quarter| turned[quarter]).unwrap_or(0);
        let round = turned[(most + 2) % 4];
        let aside = places.len() - turned[most] - round;
        let from_line = |n: usize| {
            let mut gaps = [FAR; MATES];
            for (_, (other, _)) in places.iter().enumerate().filter(|(m, _)| *m != n) {
                let by = *other - places[n].0;
                let gap = by.x.abs().min(by.y.abs());
                if gap < gaps[MATES - 1] {
                    gaps[MATES - 1] = gap;
                    gaps.sort_unstable();
                }
            }
            gaps[..MATES.min(places.len() - 1)].iter().sum::<Nm>()
        };
        let from_line: Nm = (0..places.len()).map(from_line).sum();
        (from_line + TURNED * aside as Nm + ROUND * round as Nm) as f64
    }

    /// Where a body has its part in line with that of the `nth` other, across or down, and turned the same way.
    pub fn in_line(&self, body: usize, nth: usize, is_across: bool, spots: &[Spot]) -> Option<Spot> {
        let is_own = |member: &&Member| member.body as usize == body;
        let own = self.0.iter().find(is_own)?;
        let others: Vec<&Member> = self.0.iter().filter(|member| !is_own(member)).collect();
        let other = others.get(nth % others.len().max(1))?;
        let there = spots[other.body as usize];
        let (at, quarter) = other.poses[there.turn as usize];
        let turn = own.poses.iter().position(|(_, own)| *own == quarter)?;
        let now = spots[body];
        let from = own.poses[now.turn as usize].0 + now.at;
        let to = match is_across {
            true => Point::new(from.x, at.y + there.at.y),
            false => Point::new(at.x + there.at.x, from.y),
        };
        Some(Spot {
            at: to - own.poses[turn].0,
            turn: turn as u8,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranks(count: usize) -> Ranks {
        let poses = || (0..4).map(|quarter| (Point::ZERO, quarter)).collect();
        Ranks((0..count as u32).map(|body| Member { body, poses: poses() }).collect())
    }

    fn at(x: f64, y: f64, turn: u8) -> Spot {
        Spot {
            at: Point::mm(x, y),
            turn,
        }
    }

    #[test]
    fn a_grid_of_parts_that_face_one_way_is_as_asked() {
        let grid = [(0., 0.), (0., 9.), (0., 20.), (15., 0.), (15., 9.), (15., 20.)].map(|(x, y)| at(x, y, 1));
        assert_eq!(ranks(6).off(&grid), 0.0);
        let mut turned = grid;
        turned[2].turn = 3;
        assert_eq!(ranks(6).off(&turned), ROUND as f64);
        turned[2].turn = 2;
        assert_eq!(ranks(6).off(&turned), TURNED as f64);
        // It is half a millimetre from the lines of both of its mates, and they still have each other.
        let mut moved = grid;
        moved[1] = at(0.5, 9.0, 1);
        let off = ranks(6).off(&moved);
        assert!((500_000.0..=2_500_000.0).contains(&off), "{off}");
    }

    #[test]
    fn a_body_goes_in_line_with_another_and_turns_like_it() {
        let spots = [at(0., 0., 2), at(7., 5., 0)];
        assert_eq!(ranks(2).in_line(1, 0, true, &spots), Some(at(7., 0., 2)));
        assert_eq!(ranks(2).in_line(1, 0, false, &spots), Some(at(0., 5., 2)));
    }
}
