//! Connectors that could take the place of one whose footprint can't be built. Only connectors, as what a chip comes in
//! isn't a matter of choice.

use std::{collections::BTreeSet, iter::zip, sync::Arc};

use ecad_model::Board;
use ecad_parts::Libraries;
use ecad_rules::Rules;

use super::{joined, of_one};

/// How many are named.
pub(super) const MOST: usize = 4;

/// The names of connectors in the same library that have the same pins and break no limit by themselves, those with the
/// most alike names first.
pub(super) fn that_fit(rules: &Rules, board: &Board, libraries: &Libraries, faulty: &str) -> Vec<String> {
    let index = &libraries.search().index;
    let Some((library, own)) = index.find_footprint(faulty) else {
        return Vec::new();
    };
    if !library.name.starts_with("Connector") {
        return Vec::new();
    }
    let pins = |pads: &str| -> BTreeSet<String> { pads.split_whitespace().map(str::to_owned).collect() };
    // Such as USB, C and Receptacle, before the name of the maker.
    let alike = |name: &str| {
        zip(name.split('_'), own.name.split('_'))
            .take_while(|(a, b)| a == b)
            .count()
    };
    let same = library.footprints.iter().filter(|one| one.name != own.name);
    let same = same.filter(|one| alike(&one.name) > 1 && pins(&one.pads) == pins(&own.pads));
    let mut same: Vec<_> = same.collect();
    same.sort_by_key(|one| std::cmp::Reverse(alike(&one.name)));
    let names: Vec<Arc<str>> = same.into_iter().map(|one| library.id(one).into()).collect();
    let found = libraries.footprints(&board.layers, &names);
    let (board, parts) = joined(board, &found, names.iter().map(|name| (&**name, name.clone())));
    let fit = parts
        .into_iter()
        .filter(|(_, part)| of_one(rules, &board, part.clone()).is_empty());
    fit.map(|(name, _)| name.to_owned()).take(MOST).collect()
}
