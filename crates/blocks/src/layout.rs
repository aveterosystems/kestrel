//! What of a board belongs to the parts of a block.

use std::collections::HashSet;

use ecad_edit::{Item, around, body};
use ecad_model::*;

/// Parts of a board with the copper, areas and drawings that belong to them: all on the nets that join nothing else,
/// and of the rest what lies between the parts. Tracks that lead away to other parts stay behind.
pub fn with_copper(board: &Board, parts: &[u32]) -> Vec<Item> {
    let nets = |is_own: bool| -> HashSet<NetId> {
        let all = (0..).zip(&*board.footprints);
        let some = all.filter(|(n, _)| parts.contains(n) == is_own);
        some.flat_map(|(_, part)| part.pads.iter().map(|pad| pad.net)).collect()
    };
    let (mut inner, elsewhere) = (nets(true), nets(false));
    inner.retain(|net| *net != NetId::NONE && !elsewhere.contains(net));
    let area = around(parts.iter().map(|&n| body(board, Item::Footprint(n))));
    let is_between = |item: Item| area.union(body(board, item)) == area;
    let is_inner = |item: Item| {
        let net = match item {
            Item::Track(n) => board.tracks[n as usize].net,
            Item::Via(n) => board.vias[n as usize].net,
            Item::Zone(n) => board.zones[n as usize].net,
            _ => NetId::NONE,
        };
        inner.contains(&net)
    };
    let others = everything_on(board).filter(|item| !matches!(item, Item::Footprint(_)));
    let others = others.filter(|item| is_inner(*item) || is_between(*item));
    parts.iter().map(|&n| Item::Footprint(n)).chain(others).collect()
}

/// All things on a board. The texts of parts go with them.
pub(crate) fn everything_on(board: &Board) -> impl Iterator<Item = Item> {
    fn each<T>(list: &[T], item: fn(u32) -> Item) -> impl Iterator<Item = Item> + use<T> {
        (0..list.len() as u32).map(item)
    }
    each(&board.footprints, Item::Footprint)
        .chain(each(&board.tracks, Item::Track))
        .chain(each(&board.vias, Item::Via))
        .chain(each(&board.zones, Item::Zone))
        .chain(each(&board.shapes, Item::Shape))
        .chain(each(&board.texts, Item::Text))
}
