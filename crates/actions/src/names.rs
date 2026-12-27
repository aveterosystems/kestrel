//! Parts, nets and layers by what people call them. What isn't there gets an answer that says what is.

use std::cmp::Ordering;

use ecad_model::{Board, LayerId, NetId};
use ecad_nets::net_short;

use crate::words::listed;

/// A part by its reference.
pub fn part(board: &Board, name: &str) -> Result<usize, String> {
    let parts = &board.footprints;
    if let Some(part) = parts.iter().position(|part| part.reference() == name) {
        return Ok(part);
    }
    let letters = |name: &str| name.trim_end_matches(|c: char| c.is_ascii_digit()).to_uppercase();
    let mut near: Vec<&str> = parts.iter().map(|part| part.reference()).collect();
    near.retain(|near| !near.is_empty() && letters(near) == letters(name));
    near.sort_by(|a, b| by_name(a, b));
    Err(match near.len() {
        0 => format!("There is no part {name}. Use find to look for it."),
        _ => format!("There is no part {name}. There are {}.", listed(near, 30)),
    })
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
        true => Err(format!("There is no net {name}. Use find to look for it.")),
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
