//! Places that would lie over each other from afar, told as one with how many there are.

use std::collections::HashMap;

use ecad_model::*;

/// Interface pixels within which places are told as one, and how many marks a drawing has room for before places
/// further apart are as well.
const NEAR: f64 = 30.0;
const MOST: usize = 60;

/// Some places near each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Group {
    /// In the middle of them.
    pub at: Point,
    pub count: usize,
    pub has_error: bool,
}

/// How far apart places have to be to be told apart, with `pixel` nanometres in an interface pixel. It goes in steps, so
/// that groups stay as they are for a while as the view zooms.
pub(super) fn reach(pixel: f64) -> f64 {
    let steps = (NEAR * pixel).max(1.0).log2() * 2.0;
    2f64.powf(steps.ceil() / 2.0)
}

/// Puts places in groups. Each says whether it is an error.
pub(super) fn group(places: &[(Point, bool)], reach: f64) -> Vec<Group> {
    let mut reach = reach;
    loop {
        let groups = gather(places, reach);
        // Places cannot be further apart than a drawing is wide, so this comes to an end.
        if groups.len() <= MOST || reach > 1e10 {
            return groups;
        }
        reach *= 1.5;
    }
}

/// Takes each place to the first group that began near it.
fn gather(places: &[(Point, bool)], reach: f64) -> Vec<Group> {
    struct Gathered {
        first: Point,
        sum: [f64; 2],
        count: usize,
        has_error: bool,
    }
    let cell = |at: Point| [at.x, at.y].map(|v| (v as f64 / reach).floor() as i64);
    let mut cells: HashMap<[i64; 2], Vec<usize>> = HashMap::new();
    let mut all: Vec<Gathered> = vec![];
    for &(at, is_error) in places {
        let [x, y] = cell(at);
        let around = (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| [x, y]));
        let near = around
            .filter_map(|cell| cells.get(&cell))
            .flatten()
            .find(|&&n| all[n].first.distance(at) < reach)
            .copied();
        let n = near.unwrap_or_else(|| {
            cells.entry([x, y]).or_default().push(all.len());
            all.push(Gathered {
                first: at,
                sum: [0.0; 2],
                count: 0,
                has_error: false,
            });
            all.len() - 1
        });
        let group = &mut all[n];
        group.sum = [group.sum[0] + at.x as f64, group.sum[1] + at.y as f64];
        group.count += 1;
        group.has_error |= is_error;
    }
    let done = all.into_iter().map(|g| Group {
        at: Point::new((g.sum[0] / g.count as f64) as Nm, (g.sum[1] / g.count as f64) as Nm),
        count: g.count,
        has_error: g.has_error,
    });
    done.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_near_each_other_are_one_with_their_number() {
        let places = [
            (Point::mm(0.0, 0.0), false),
            (Point::mm(1.0, 0.0), true),
            (Point::mm(20.0, 0.0), false),
        ];
        let groups = group(&places, 2e6);
        let both = Group {
            at: Point::mm(0.5, 0.0),
            count: 2,
            has_error: true,
        };
        assert_eq!(groups[0], both);
        assert_eq!((groups.len(), groups[1].count, groups[1].has_error), (2, 1, false));
        // Close up each is by itself.
        assert_eq!(group(&places, 0.5e6).len(), 3);
    }

    #[test]
    fn thousands_become_few_and_none_is_lost() {
        let places: Vec<_> = (0..20_000)
            .map(|n| (Point::mm(f64::from(n % 200), f64::from(n / 200)), n % 7 == 0))
            .collect();
        let groups = group(&places, 1e6);
        assert!(groups.len() <= MOST, "{}", groups.len());
        assert_eq!(groups.iter().map(|g| g.count).sum::<usize>(), places.len());
    }

    #[test]
    fn the_reach_goes_in_steps_and_is_never_less_than_asked() {
        let steps: std::collections::BTreeSet<u64> = (0..100)
            .map(|n| 1e4 * (1.0 + f64::from(n) / 100.0))
            .inspect(|&pixel| assert!(reach(pixel) >= NEAR * pixel - 1.0))
            .map(|pixel| reach(pixel) as u64)
            .collect();
        assert!(steps.len() <= 3, "{steps:?}");
    }
}
