//! Matching the items of two versions: by uuid, and what has none by what it is.

use std::collections::HashMap;

/// The items of two versions, matched.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Pairs {
    /// In both: the place in the earlier list, then in the one now.
    pub both: Vec<(usize, usize)>,
    pub removed: Vec<usize>,
    pub added: Vec<usize>,
}

/// Matches by key. A key is the uuid, or for an item without one a description of all it is, so that it is only
/// the same as an item exactly like it. Of several with the same key, they pair in order.
pub(crate) fn pairs(before: Vec<String>, now: Vec<String>) -> Pairs {
    let mut waiting: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, key) in before.into_iter().enumerate().rev() {
        waiting.entry(key).or_default().push(i);
    }
    let mut found = Pairs::default();
    let mut used = vec![false; waiting.values().map(Vec::len).sum()];
    for (j, key) in now.into_iter().enumerate() {
        match waiting.get_mut(&key).and_then(Vec::pop) {
            Some(i) => {
                used[i] = true;
                found.both.push((i, j));
            }
            None => found.added.push(j),
        }
    }
    found.removed = (0..used.len()).filter(|&i| !used[i]).collect();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_pair_by_key_and_the_rest_are_added_or_removed() {
        let keys = |all: &[&str]| all.iter().map(|k| k.to_string()).collect();
        let found = pairs(keys(&["a", "b", "x", "x"]), keys(&["x", "c", "a", "x", "x"]));
        assert_eq!(found.both, [(2, 0), (0, 2), (3, 3)]);
        assert_eq!(found.added, [1, 4]);
        assert_eq!(found.removed, [1]);
    }
}
