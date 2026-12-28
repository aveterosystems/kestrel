//! Parts, nets and layers by what people call them. What isn't there gets an answer that says what is.

use std::{cmp::Ordering, collections::BTreeSet, sync::Arc};

use ecad_edit::schematic::SheetItem;
use ecad_model::{Board, LayerId, NetId, Schematic};
use ecad_nets::{Nets, Page, net_short};

use crate::words::listed;

/// A part by its reference.
pub fn part(board: &Board, name: &str) -> Result<usize, String> {
    let parts = &board.footprints;
    let found = parts.iter().position(|part| part.reference() == name);
    found.ok_or_else(|| no_part(name, parts.iter().map(|part| part.reference())))
}

/// Every symbol of a part, by its reference. Units can be on several sheets.
pub fn symbols(schematic: &Schematic, name: &str) -> Result<Vec<SheetItem>, String> {
    let its = all_symbols(schematic).filter(|(reference, _)| *reference == name);
    let its: BTreeSet<SheetItem> = its.map(|(_, item)| item).collect();
    match its.is_empty() {
        true => Err(no_part(name, references(schematic).into_iter())),
        false => Ok(its.into_iter().collect()),
    }
}

/// The references of all parts in the schematic.
pub(crate) fn references(schematic: &Schematic) -> BTreeSet<&str> {
    all_symbols(schematic).map(|(reference, _)| reference).collect()
}

/// Each use of each symbol, with its reference there.
fn all_symbols(schematic: &Schematic) -> impl Iterator<Item = (&str, SheetItem)> {
    let pages = (0..schematic.instances.len()).filter_map(|at| Page::new(schematic, at));
    pages.flat_map(|page| {
        let sheet = schematic.instances[page.instance].sheet as u32;
        let symbols = (0..).zip(page.sheet().symbols.iter());
        symbols.map(move |(at, symbol)| {
            let item = ecad_nets::Item::Symbol(at);
            (page.reference(symbol), SheetItem { sheet, item })
        })
    })
}

/// Names those with the same letters, as C99 on a board with C1 to C12.
fn no_part<'a>(name: &str, all: impl Iterator<Item = &'a str>) -> String {
    let letters = |name: &str| name.trim_end_matches(|c: char| c.is_ascii_digit()).to_uppercase();
    let mut near: Vec<&str> = all
        .filter(|near| !near.is_empty() && letters(near) == letters(name))
        .collect();
    near.sort_by(|a, b| by_name(a, b));
    near.dedup();
    match near.len() {
        0 => format!("There is no part {name}. Use find to look for it."),
        _ => format!("There is no part {name}. There are {}.", listed(near, 30)),
    }
}

/// The names that have the most in common with one that isn't there, the closest first: those that share at least two
/// fifths of their pairs of letters with it.
pub(crate) fn alike<'a>(name: &str, all: impl Iterator<Item = &'a str>, most: usize) -> Vec<&'a str> {
    let pairs = |name: &str| -> BTreeSet<(char, char)> {
        let letters: Vec<char> = name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
        letters.windows(2).map(|pair| (pair[0], pair[1])).collect()
    };
    let wanted = pairs(name);
    let share = |near: &str| {
        let near = pairs(near);
        2.0 * wanted.intersection(&near).count() as f64 / (wanted.len() + near.len()).max(1) as f64
    };
    let mut near: Vec<(f64, &str)> = all
        .map(|near| (share(near), near))
        .filter(|near| near.0 >= 0.4)
        .collect();
    near.sort_by(|a, b| b.0.total_cmp(&a.0));
    near.into_iter().take(most).map(|near| near.1).collect()
}

/// A net by its short name or its whole one. Sheets can each have one of the same short name.
pub fn nets(board: &Board, name: &str) -> Result<Vec<NetId>, String> {
    let all = || {
        (0..board.nets.len())
            .map(|n| NetId(n as _))
            .filter(|net| *net != NetId::NONE)
    };
    if let Some(net) = all().find(|net| *board.nets[net.0 as usize].name == *name) {
        return Ok(vec![net]);
    }
    let found: Vec<NetId> = all()
        .filter(|net| net_name(board, *net).eq_ignore_ascii_case(name))
        .collect();
    match found.is_empty() {
        true => Err(no_net(name, all().map(|net| net_name(board, net)))),
        false => Ok(found),
    }
}

/// Names the nets that are called much the same as one that isn't there.
fn no_net(name: &str, all: impl Iterator<Item = String>) -> String {
    let names: BTreeSet<String> = all.collect();
    match &alike(name, names.iter().map(|name| &**name), 5)[..] {
        [] => format!("There is no net {name}. Use find to look for it."),
        near => format!("There is no net {name}. Close: {}.", near.join(", ")),
    }
}

/// The whole names of all nets, whether the board has them yet or only the schematic.
pub(crate) fn all_nets(board: &Board, schematic: &Schematic) -> BTreeSet<Arc<str>> {
    let drawn = Nets::build(schematic);
    let on_sheets = drawn.all().map(|net| Arc::from(drawn.name(net)));
    let all = on_sheets.chain(board.nets.iter().map(|net| net.name.clone()));
    all.filter(|name| !name.is_empty()).collect()
}

/// Those of them that go by a name, short or whole, as [`nets`] finds them on a board.
pub(crate) fn whole_names(all: &BTreeSet<Arc<str>>, name: &str) -> Result<Vec<Arc<str>>, String> {
    if let Some(whole) = all.get(name) {
        return Ok(vec![whole.clone()]);
    }
    let is_called = |whole: &&Arc<str>| net_short(whole).eq_ignore_ascii_case(name);
    let found: Vec<Arc<str>> = all.iter().filter(is_called).cloned().collect();
    match found.is_empty() {
        true => Err(no_net(name, all.iter().map(|whole| net_short(whole)))),
        false => Ok(found),
    }
}

/// The one net of a name.
pub fn net(board: &Board, name: &str) -> Result<NetId, String> {
    match nets(board, name)?[..] {
        [net] => Ok(net),
        ref several => {
            let whole = several.iter().map(|net| &*board.nets[net.0 as usize].name);
            Err(format!("Several nets are called {name}: {}.", listed(whole, 20)))
        }
    }
}

/// A copper layer by its name.
pub fn copper(board: &Board, name: &str) -> Result<LayerId, String> {
    let name_of = |layer: LayerId| &*board.layers[layer.0 as usize].name;
    let found = board.copper().find(|layer| name_of(*layer).eq_ignore_ascii_case(name));
    found.ok_or_else(|| {
        let all = board.copper().map(name_of);
        format!("There is no copper layer {name}. There are {}.", listed(all, 40))
    })
}

/// What people call a net of the board.
pub fn net_name(board: &Board, net: NetId) -> String {
    let found = board.nets.get(net.0 as usize).filter(|_| net != NetId::NONE);
    found.map_or_else(|| "No net".to_owned(), |net| net_short(&net.name))
}

/// " of GND and SDA", to go after what was done to them. Nothing for many nets, or for all of them.
pub(crate) fn of_nets(board: &Board, nets: &[NetId]) -> String {
    match nets {
        [] | [_, _, _, _, ..] => String::new(),
        [first @ .., last] => {
            let first: Vec<String> = first.iter().map(|net| net_name(board, *net)).collect();
            let and = if first.is_empty() { "" } else { " and " };
            format!(" of {}{and}{}", first.join(", "), net_name(board, *last))
        }
    }
}

/// Orders names the way people do, with C2 before C10.
pub fn by_name(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a, b);
    loop {
        let (Some(c), Some(d)) = (x.chars().next(), y.chars().next()) else {
            return x.len().cmp(&y.len()).then_with(|| a.cmp(b));
        };
        if c.is_ascii_digit() && d.is_ascii_digit() {
            let run = |s: &str| s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
            let ((p, x2), (q, y2)) = (x.split_at(run(x)), y.split_at(run(y)));
            let (p, q) = (p.trim_start_matches('0'), q.trim_start_matches('0'));
            let order = p.len().cmp(&q.len()).then_with(|| p.cmp(q));
            if order.is_ne() {
                return order;
            }
            (x, y) = (x2, y2);
        } else {
            let order = c.to_lowercase().cmp(d.to_lowercase());
            if order.is_ne() {
                return order;
            }
            (x, y) = (&x[c.len_utf8()..], &y[d.len_utf8()..]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::alike;

    #[test]
    fn a_name_that_isnt_there_gets_those_like_it() {
        let nets = ["GND", "SW", "BUCK_OUT", "SW_BUCK", "+5V"];
        assert_eq!(alike("BUCK_SW", nets.into_iter(), 5), ["SW_BUCK", "BUCK_OUT"]);
        assert!(alike("SDA", nets.into_iter(), 5).is_empty());
    }
}
