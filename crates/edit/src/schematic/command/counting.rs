//! Which number each part gets.
//!
//! Ported from KiCad's `eeschema/sch_reference_list.cpp` (Annotate) and `eeschema/refdes_tracker.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use ecad_model::Point;

/// Which part on a sheet comes first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    /// From left to right, and from the top down where parts are above each other.
    #[default]
    Across,
    /// From the top down, and from left to right where parts are side by side.
    Down,
}

/// Where the numbers of each kind of part start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    /// With the first number that is free, from this one on.
    From(u32),
    /// Page 2 starts with 201.
    HundredForEachPage,
    /// Page 2 starts with 2001.
    ThousandForEachPage,
}

impl Default for Count {
    fn default() -> Self {
        Self::From(1)
    }
}

/// One use of a symbol.
#[derive(Clone, Debug)]
pub(super) struct Part {
    /// The letters of its reference.
    pub letters: String,
    pub number: Option<u32>,
    pub unit: u32,
    /// Whether the part has several units, which share one number.
    pub has_units: bool,
    pub value: Arc<str>,
    /// Its name in the library.
    pub kind: Arc<str>,
    pub page: u32,
    pub at: Point,
    pub uuid: Arc<str>,
    /// Whether its number may change at all.
    pub is_chosen: bool,
    /// Whether it needs a number. It becomes false once it has one.
    pub is_new: bool,
}

impl Part {
    fn compare(&self, other: &Self, order: Order) -> Ordering {
        let place = |p: &Self| match order {
            Order::Across => (p.at.x, p.at.y),
            Order::Down => (p.at.y, p.at.x),
        };
        let key = |p: &Self| (p.page, place(p));
        let same = self
            .letters
            .cmp(&other.letters)
            .then_with(|| key(self).cmp(&key(other)));
        same.then_with(|| self.uuid.cmp(&other.uuid))
    }

    fn is_alike(&self, other: &Self) -> bool {
        self.value == other.value && self.kind == other.kind
    }
}

/// How numbers are given.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Rules {
    pub order: Order,
    pub count: Count,
    /// Whether a part looks for a free number from its own one on, as pasted parts do.
    pub from_own: bool,
    /// Whether parts that have the number of another part get a new one.
    pub split_repeated: bool,
}

/// Gives numbers to the chosen parts that need one. `groups` are units that had one reference and are to keep
/// having one, as places in `parts`.
pub(super) fn count(parts: &mut [Part], rules: Rules, groups: &[Vec<usize>]) {
    let mut order: Vec<usize> = (0..parts.len()).filter(|&n| parts[n].is_chosen).collect();
    order.sort_by(|&a, &b| parts[a].compare(&parts[b], rules.order));
    let mut used = Used::default();
    let others: Vec<usize> = (0..parts.len()).filter(|&n| !parts[n].is_chosen).collect();
    for n in others.into_iter().chain(order.iter().copied()) {
        let repeats =
            rules.split_repeated && parts[n].is_chosen && !used.fits(parts, n, parts[n].number, &[parts[n].unit]);
        if parts[n].number.is_some() && !parts[n].is_new && repeats {
            parts[n].is_new = true;
        }
        used.add(parts, n);
    }
    let of_group = groups
        .iter()
        .enumerate()
        .flat_map(|(g, all)| all.iter().map(move |&n| (n, g)));
    let of_group: HashMap<usize, usize> = of_group.collect();
    let mut done = HashSet::new();
    let (mut first, mut least) = (None, 1);
    for &n in &order {
        let own = (parts[n].letters.clone(), parts[n].page);
        let by_page = !matches!(rules.count, Count::From(_));
        let is_next = first
            .as_ref()
            .is_none_or(|(letters, page)| *letters != own.0 || (by_page && *page != own.1));
        if is_next {
            least = match rules.count {
                Count::From(number) => number,
                Count::HundredForEachPage => own.1.saturating_mul(100).saturating_add(1),
                Count::ThousandForEachPage => own.1.saturating_mul(1000).saturating_add(1),
            };
            first = Some(own);
        }
        if done.contains(&n) {
            continue;
        }
        if rules.from_own && !by_page {
            least = parts[n].number.filter(|&number| number > 0).unwrap_or(least);
        }
        let group = of_group.get(&n).map_or(&[][..], |&g| &groups[g]);
        count_one(parts, n, least, group, &mut used, &mut done);
    }
}

/// Gives a part its number, and the units of its group that are still to come the same.
fn count_one(parts: &mut [Part], n: usize, least: u32, group: &[usize], used: &mut Used, done: &mut HashSet<usize>) {
    let mates = |parts: &[Part]| -> Vec<usize> {
        let mut units = BTreeSet::from([parts[n].unit]);
        let free = group
            .iter()
            .copied()
            .filter(|&m| m != n && !done.contains(&m) && parts[m].is_new);
        free.filter(|&m| parts[m].is_alike(&parts[n]) && units.insert(parts[m].unit))
            .collect()
    };
    if parts[n].is_new {
        let mates = if parts[n].has_units { mates(parts) } else { Vec::new() };
        let units: Vec<u32> = [n].iter().chain(&mates).map(|&m| parts[m].unit).collect();
        let units = if parts[n].has_units { &units[..] } else { &[] };
        let number = (least.max(1)..).find(|&number| used.fits(parts, n, Some(number), units));
        for m in [n].into_iter().chain(mates) {
            parts[m].number = number;
            parts[m].is_new = false;
            used.add(parts, m);
            done.insert(m);
        }
    }
    done.insert(n);
}

/// The parts that have each reference, as places in the list of parts.
#[derive(Default)]
struct Used(HashMap<String, HashMap<u32, Vec<usize>>>);

impl Used {
    fn add(&mut self, parts: &[Part], n: usize) {
        if let (Some(number), false) = (parts[n].number, parts[n].is_new) {
            let numbers = self.0.entry(parts[n].letters.clone()).or_default();
            numbers.entry(number).or_default().push(n);
        }
    }

    /// Whether a part may have a number, with these of its units. Without units nothing else may have it.
    fn fits(&self, parts: &[Part], n: usize, number: Option<u32>, units: &[u32]) -> bool {
        let having = number.and_then(|number| self.0.get(&parts[n].letters)?.get(&number));
        let Some(having) = having else {
            return true;
        };
        let shares = |&m: &usize| {
            parts[n].has_units && !units.is_empty() && parts[m].is_alike(&parts[n]) && !units.contains(&parts[m].unit)
        };
        having.iter().all(shares)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(reference: &str, x: i64, y: i64) -> Part {
        let letters = reference.trim_end_matches(|c: char| c.is_ascii_digit() || c == '?');
        let number = reference[letters.len()..].parse().ok();
        Part {
            letters: letters.into(),
            number,
            unit: 1,
            has_units: false,
            value: "".into(),
            kind: "".into(),
            page: 1,
            at: Point::new(x, y),
            uuid: format!("{x}/{y}").into(),
            is_chosen: true,
            is_new: number.is_none(),
        }
    }

    fn unit(reference: &str, unit: u32, x: i64) -> Part {
        Part {
            unit,
            has_units: true,
            ..part(reference, x, 0)
        }
    }

    fn numbers(mut parts: Vec<Part>, rules: Rules, groups: &[Vec<usize>]) -> Vec<u32> {
        count(&mut parts, rules, groups);
        parts.iter().map(|p| p.number.unwrap()).collect()
    }

    #[test]
    fn numbers_fill_the_gaps_in_order() {
        let parts = vec![part("R?", 9, 1), part("R2", 0, 0), part("R?", 5, 7), part("C?", 0, 0)];
        assert_eq!(numbers(parts.clone(), Rules::default(), &[]), [3, 2, 1, 1]);
        let down = Rules {
            order: Order::Down,
            ..Rules::default()
        };
        assert_eq!(numbers(parts.clone(), down, &[]), [1, 2, 3, 1]);
        let far = Rules {
            count: Count::From(10),
            ..Rules::default()
        };
        assert_eq!(numbers(parts, far, &[]), [11, 2, 10, 10]);
    }

    #[test]
    fn pages_have_numbers_of_their_own() {
        let mut parts = vec![part("R?", 0, 0), part("R?", 1, 0), part("R?", 2, 0)];
        parts[2].page = 3;
        let rules = Rules {
            count: Count::HundredForEachPage,
            ..Rules::default()
        };
        assert_eq!(numbers(parts, rules, &[]), [101, 102, 301]);
    }

    #[test]
    fn units_share_a_number_until_the_part_is_full() {
        let parts = vec![unit("U?", 1, 0), unit("U?", 2, 1), unit("U?", 1, 2), unit("U?", 2, 3)];
        assert_eq!(numbers(parts.clone(), Rules::default(), &[]), [1, 1, 2, 2]);
        // Units that belonged together go on doing so, whatever lies between them.
        assert_eq!(
            numbers(parts, Rules::default(), &[vec![0, 3], vec![1, 2]]),
            [1, 2, 2, 1]
        );
    }

    #[test]
    fn units_of_other_values_are_other_parts() {
        let mut parts = vec![unit("U?", 1, 0), unit("U?", 2, 1)];
        parts[1].value = "other".into();
        assert_eq!(numbers(parts, Rules::default(), &[]), [1, 2]);
    }

    #[test]
    fn repeated_references_are_split_only_when_asked() {
        let parts = vec![part("R1", 0, 0), part("R1", 1, 0), part("R2", 2, 0)];
        assert_eq!(numbers(parts.clone(), Rules::default(), &[]), [1, 1, 2]);
        let split = Rules {
            split_repeated: true,
            ..Rules::default()
        };
        assert_eq!(numbers(parts, split, &[]), [1, 3, 2]);
        // Two whole parts of two units each, both called U1.
        let parts = vec![unit("U1", 1, 0), unit("U1", 1, 1), unit("U1", 2, 2), unit("U1", 2, 3)];
        assert_eq!(numbers(parts, split, &[vec![0, 1, 2, 3]]), [1, 2, 1, 2]);
    }

    #[test]
    fn what_is_not_chosen_keeps_its_number() {
        let mut parts = vec![part("R1", 0, 0), part("R5", 1, 0), part("R5", 2, 0)];
        parts[1].is_chosen = false;
        parts[2].is_new = true;
        let rules = Rules {
            from_own: true,
            ..Rules::default()
        };
        assert_eq!(numbers(parts, rules, &[]), [1, 5, 6]);
    }
}
