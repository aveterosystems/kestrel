//! What is still there when a list has changed.

use std::collections::HashMap;
use std::hash::Hash;

/// For each item of `new`, the place in `old` of the same one, or `None` for items that were added
/// or changed. The places only ever go up.
///
/// `same` decides. `key` is a quick stand-in that is equal for any two that are the same.
pub(crate) fn kept<T, K: Hash + Eq>(
    old: &[T],
    new: &[T],
    same: impl Fn(&T, &T) -> bool,
    key: impl Fn(&T) -> K,
) -> Vec<Option<usize>> {
    let start = old.iter().zip(new).take_while(|(a, b)| same(a, b)).count();
    let (old_rest, new_rest) = (&old[start..], &new[start..]);
    let backwards = old_rest.iter().rev().zip(new_rest.iter().rev());
    let end = backwards.take_while(|(a, b)| same(a, b)).count();
    let old_middle = &old_rest[..old_rest.len() - end];
    let new_middle = &new_rest[..new_rest.len() - end];

    let mut places: Vec<Option<usize>> = (0..start).map(Some).collect();
    let middle = in_place(old_middle, new_middle, &same).unwrap_or_else(|| moved(old_middle, new_middle, same, key));
    places.extend(middle.into_iter().map(|place| place.map(|p| p + start)));
    places.extend((old.len() - end..old.len()).map(Some));
    places
}

/// The usual case while something is dragged: every item stays where it was in the list.
fn in_place<T>(old: &[T], new: &[T], same: impl Fn(&T, &T) -> bool) -> Option<Vec<Option<usize>>> {
    if old.len() != new.len() {
        return None;
    }
    let places: Vec<_> = (0..new.len()).map(|i| same(&old[i], &new[i]).then_some(i)).collect();
    let equal = places.iter().flatten().count();
    (equal * 2 >= new.len()).then_some(places)
}

fn moved<T, K: Hash + Eq>(
    old: &[T],
    new: &[T],
    same: impl Fn(&T, &T) -> bool,
    key: impl Fn(&T) -> K,
) -> Vec<Option<usize>> {
    let by_key: HashMap<K, usize> = old.iter().enumerate().map(|(i, item)| (key(item), i)).collect();
    let found = new
        .iter()
        .map(|item| by_key.get(&key(item)).copied().filter(|&i| same(&old[i], item)));
    longest_rise(&found.collect::<Vec<_>>())
}

/// Leaves the longest run of places that go up, which need not be next to each other.
fn longest_rise(places: &[Option<usize>]) -> Vec<Option<usize>> {
    // For each length, the end of the run of that length that ends lowest.
    let mut ends: Vec<(usize, usize)> = Vec::new();
    let mut before = vec![None; places.len()];
    for (i, place) in places.iter().enumerate() {
        let Some(place) = *place else { continue };
        let length = ends.partition_point(|&(_, p)| p < place);
        before[i] = length.checked_sub(1).map(|l| ends[l].0);
        ends.truncate(ends.len().max(length));
        match ends.get_mut(length) {
            Some(end) => *end = (i, place),
            None => ends.push((i, place)),
        }
    }
    let mut out = vec![None; places.len()];
    let mut at = ends.last().map(|e| e.0);
    while let Some(i) = at {
        out[i] = places[i];
        at = before[i];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(old: &str, new: &str) -> String {
        let (old, new): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
        let show = |p: Option<usize>| p.map_or('-', |p| char::from_digit(p as u32, 10).unwrap());
        kept(&old, &new, |a, b| a == b, |c| *c).into_iter().map(show).collect()
    }

    #[test]
    fn finds_what_stayed() {
        assert_eq!(places("abcdef", "abcdef"), "012345");
        assert_eq!(places("abcdef", "abXdYf"), "01-3-5");
        // Two gone and one new.
        assert_eq!(places("abcdef", "aceX"), "024-");
        assert_eq!(places("", "ab"), "--");
        assert_eq!(places("ab", ""), "");
        // The last one takes the place of the second, as `swap_remove` does.
        assert_eq!(places("abcdef", "afcde"), "0-234");
        // One of two that are the same went away.
        assert_eq!(places("aab", "ab"), "02");
    }
}
