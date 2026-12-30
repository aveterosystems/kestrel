//! What hangs together on necks, and which two places on one are the farthest apart.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

/// Nodes with links between them, each so long in whatever unit. A neck goes up to the nodes that are ends, and not on
/// from there.
#[derive(Clone, Debug, Default)]
pub(in crate::many) struct Web {
    links: Vec<Vec<(usize, u32)>>,
    is_end: Vec<bool>,
}

/// How far each node is from one, and which came before it on the way there.
pub(in crate::many) type Reached = BTreeMap<usize, (u32, usize)>;

impl Web {
    pub fn add(&mut self) -> usize {
        self.links.push(Vec::new());
        self.is_end.push(false);
        self.links.len() - 1
    }

    pub fn end(&mut self, n: usize) {
        self.is_end[n] = true;
    }

    pub fn is_end(&self, n: usize) -> bool {
        self.is_end[n]
    }

    pub fn link(&mut self, a: usize, b: usize, long: u32) {
        if a != b {
            self.links[a].push((b, long));
            self.links[b].push((a, long));
        }
    }

    pub fn beside(&self, n: usize) -> impl Iterator<Item = usize> + '_ {
        self.links[n].iter().map(|(other, _)| *other)
    }

    /// All of the neck that a node is on, seen from both of the two places that are the farthest apart. The farthest
    /// from any place is always one of these, as long as nothing goes round in a loop.
    pub fn neck_of(&self, n: usize) -> [Reached; 2] {
        let all = self.reached(n, |_| true);
        let one = self.reached(farthest(&all), |n| all.contains_key(&n));
        let other = self.reached(farthest(&one), |n| all.contains_key(&n));
        [one, other]
    }

    fn reached(&self, start: usize, is_on: impl Fn(usize) -> bool) -> Reached {
        let mut found = Reached::from([(start, (0, start))]);
        let mut next = vec![(start, 0_u32)];
        while let Some((n, long)) = next.pop() {
            if n != start && self.is_end[n] {
                continue;
            }
            for &(to, more) in self.links[n].iter().filter(|(to, _)| is_on(*to)) {
                if let Entry::Vacant(new) = found.entry(to) {
                    let long = long.saturating_add(more);
                    new.insert((long, n));
                    next.push((to, long));
                }
            }
        }
        found
    }
}

pub(in crate::many) fn farthest(reached: &Reached) -> usize {
    let most = reached.iter().max_by_key(|(_, (long, _))| *long);
    most.map_or(0, |(n, _)| *n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_neck_is_as_long_as_its_longest_way_and_goes_not_past_an_end() {
        let mut web = Web::default();
        let [a, b, c, d, end, behind] = [(); 6].map(|()| web.add());
        // A branch at `b`, whose shorter arm counts for nothing, and one that ends in wide copper.
        let links = [(a, b, 3), (b, c, 2), (b, d, 5), (d, end, 4), (end, behind, 100)];
        links.into_iter().for_each(|(a, b, long)| web.link(a, b, long));
        web.end(end);
        let long = |n: usize| {
            let from = web.neck_of(n);
            from.iter().filter_map(|reached| Some(reached.get(&n)?.0)).max()
        };
        assert_eq!([a, b, c, d].map(long), [Some(12), Some(9), Some(11), Some(8)]);
        assert_eq!(long(behind), Some(100));
    }
}
