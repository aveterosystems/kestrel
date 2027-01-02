//! Pairs that go on behind parts in series, such as the coupling capacitors of a video link: the same signal under two
//! names.

use std::collections::HashMap;

use ecad_model::NetId;
use ecad_route::World;

/// A pair before and after the two parts it leads through, one in each half.
pub(in crate::kinds) struct Coupled {
    pub parts: [u32; 2],
    pub before: [NetId; 2],
    pub after: [NetId; 2],
}

/// Every pair of parts with two pads that join one pair to another. What pulls the two halves up or down joins them to
/// no pair.
pub(in crate::kinds) fn coupled(world: &World) -> Vec<Coupled> {
    let rules = world.rules();
    let parts = (0..).zip(world.board().footprints.iter());
    let joins: HashMap<[NetId; 2], u32> = parts
        .filter_map(|(part, f)| match &f.pads[..] {
            [a, b] if a.net != b.net => Some(([a.net, b.net], part)),
            _ => None,
        })
        .flat_map(|([a, b], part)| [([a, b], part), ([b, a], part)])
        .collect();
    let mut found: Vec<Coupled> = joins
        .iter()
        .filter_map(|(&[a, b], &part)| {
            let (from, to) = (rules.pair(a).filter(|pair| pair.is_positive)?, rules.pair(b)?);
            let other = *joins.get(&[from.other, to.other])?;
            (other != part).then_some(Coupled {
                parts: [part, other],
                before: [a, from.other],
                after: [b, to.other],
            })
        })
        .collect();
    found.sort_by_key(|coupled| coupled.parts);
    found
}
