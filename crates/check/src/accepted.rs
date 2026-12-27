//! Which findings the project accepts.

use std::collections::HashMap;

use ecad_model::{Exclusion, Point, Whose};

/// How many of the things that a finding is about tell it from others. KiCad's files have room for no more.
pub const TOLD_BY: usize = 2;

/// What tells a finding from others: its kind in KiCad's words, where it is, and the first [`TOLD_BY`] things it is
/// about, in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark<'a> {
    pub kind: &'a str,
    pub at: Point,
    pub items: Vec<Whose>,
    /// As in [`Exclusion::told`].
    pub told: &'a str,
}

impl<'a> Mark<'a> {
    /// That of a finding which the project would have like this.
    pub fn of(exclusion: &'a Exclusion) -> Self {
        let mut items = exclusion.items.clone();
        items.sort();
        Self {
            kind: &exclusion.kind,
            at: exclusion.at,
            items,
            told: &exclusion.told,
        }
    }
}

/// The exclusion that covers each finding, by its place in the list.
///
/// KiCad measures some places in another way than we do, so an exclusion covers the nearest finding of its kind about
/// the same things, and those at the same spot, as KiCad gives them all one name. Others about the same things are not
/// covered.
pub fn accepted(exclusions: &[Exclusion], found: &[Mark]) -> Vec<Option<usize>> {
    let mut covered = vec![None; found.len()];
    if exclusions.is_empty() {
        return covered;
    }
    let mut alike: HashMap<(&str, &[Whose]), Vec<usize>> = HashMap::new();
    for (n, mark) in found.iter().enumerate() {
        alike.entry((mark.kind, &mark.items)).or_default().push(n);
    }
    let mut pairs = Vec::new();
    for (n, exclusion) in exclusions.iter().enumerate() {
        // Something that is not there can be nothing that was found.
        if exclusion.items.iter().any(|item| item.src.is_none()) {
            continue;
        }
        let mark = Mark::of(exclusion);
        let near = alike.get(&(mark.kind, &*mark.items)).into_iter().flatten();
        let near = near.filter(|&&at| mark.told.is_empty() || mark.told == found[at].told);
        pairs.extend(near.map(|&at| (found[at].at.distance(exclusion.at), n, at)));
    }
    pairs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut spot: Vec<Option<Point>> = vec![None; exclusions.len()];
    for (_, exclusion, at) in pairs {
        let place = found[at].at;
        if covered[at].is_none() && spot[exclusion].is_none_or(|spot| spot == place) {
            covered[at] = Some(exclusion);
            spot[exclusion] = Some(place);
        }
    }
    covered
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(src: u32) -> Whose {
        Whose {
            src: Some(src),
            ..Whose::default()
        }
    }

    fn exclusion(kind: &str, x: i64, items: &[Whose]) -> Exclusion {
        Exclusion {
            kind: kind.into(),
            at: Point::new(x, 0),
            layer: None,
            items: items.to_vec(),
            told: "".into(),
            comment: "".into(),
            written: None,
        }
    }

    fn mark(kind: &str, x: i64, items: Vec<Whose>) -> Mark<'_> {
        Mark {
            kind,
            at: Point::new(x, 0),
            items,
            told: "",
        }
    }

    #[test]
    fn an_exclusion_covers_the_nearest_of_those_about_the_same_things() {
        let both = || vec![item(1), item(2)];
        let found = [
            mark("clearance", 0, both()),
            mark("clearance", 100, both()),
            mark("clearance", 100, both()),
            mark("clearance", 0, vec![item(1), item(3)]),
            mark("silk_overlap", 0, both()),
        ];
        let one = [exclusion("clearance", 90, &[item(2), item(1)])];
        assert_eq!(accepted(&one, &found), [None, Some(0), Some(0), None, None]);
        let two = [one[0].clone(), exclusion("clearance", 95, &both())];
        assert_eq!(accepted(&two, &found), [Some(0), Some(1), Some(1), None, None]);
    }

    #[test]
    fn what_is_not_on_the_board_covers_nothing() {
        let gone = [exclusion("clearance", 0, &[item(1), Whose::default()])];
        let found = [mark("clearance", 0, vec![Whose::default(), item(1)])];
        assert_eq!(accepted(&gone, &found), [None]);
    }

    #[test]
    fn a_use_of_a_sheet_is_not_another() {
        let on = |told| Mark {
            told,
            ..mark("wire_dangling", 0, vec![item(1)])
        };
        let found = [on("/a||"), on("/b||")];
        let mut one = exclusion("wire_dangling", 0, &[item(1)]);
        // Older projects do not say which.
        assert_eq!(accepted(&[one.clone()], &found), [Some(0), Some(0)]);
        one.told = "/b||".into();
        assert_eq!(accepted(&[one], &found), [None, Some(0)]);
    }

    #[test]
    fn pads_of_copies_are_told_apart() {
        let pad = |part| Whose {
            part: Some(part),
            src: Some(9),
            ..Whose::default()
        };
        let found = [mark("clearance", 0, vec![pad(1)]), mark("clearance", 5, vec![pad(2)])];
        assert_eq!(
            accepted(&[exclusion("clearance", 0, &[pad(2)])], &found),
            [None, Some(0)]
        );
    }
}
