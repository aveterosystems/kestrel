//! Something that is asked for by the names of parts and pins, once it is checked against the board.

use std::{collections::BTreeSet, sync::Arc};

use ecad_model::{Board, Footprint, NetId, Nm, Pad, Rect};
use ecad_needs::{Ask, Key, PinName, Spot, part_id};
use ecad_nets::is_ground;
use ecad_text::plain;

use crate::{names, words::listed};

/// The sorts of [`Ask`], as the assistant names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Near,
    Loop,
    Order,
    Together,
    Edge,
    Apart,
    SameSide,
    Within,
}

impl Sort {
    /// All of them, by those names.
    pub const ALL: [(&str, Self); 8] = [
        ("near", Self::Near),
        ("loop", Self::Loop),
        ("order", Self::Order),
        ("together", Self::Together),
        ("edge", Self::Edge),
        ("apart", Self::Apart),
        ("same_side", Self::SameSide),
        ("within", Self::Within),
    ];
}

/// What is asked of the parts or pins in `of`. `length` is the most there may be between two that are to be near, and
/// the least between two that are to be apart. An error says what can be asked for instead.
pub fn ask(board: &Board, sort: Sort, of: &[&str], length: Option<Nm>) -> Result<Ask, String> {
    if length.is_some() && !matches!(sort, Sort::Near | Sort::Apart) {
        return Err("Only near and apart take mm.".into());
    }
    let parts = || -> Result<Vec<Arc<str>>, String> { of.iter().map(|name| Ok(part_id(part(board, name)?))).collect() };
    Ok(match (sort, of) {
        (Sort::Near, [what, to]) => {
            let shared = shared_pin(board, what, to)?;
            let to = shared.as_deref().unwrap_or(to);
            joined(board, what, to)?;
            Ask::Near {
                what: spot(board, what)?,
                to: pin(board, to)?,
                limit: length,
                weight: 1.0,
            }
        }
        (Sort::Near, _) => return Err("near takes two names: a part or pin, and the pin it belongs at.".into()),
        (Sort::Loop, [_, _, _, ..]) => {
            closed(board, of)?;
            Ask::Loop { pads: pins(board, of)? }
        }
        (Sort::Loop, _) => return Err("A loop takes three pins or more, in the order of the current.".into()),
        (Sort::Order, [_, _, ..]) => Ask::Order { pads: pins(board, of)? },
        (Sort::Together, [_, _, ..]) => Ask::Together {
            parts: different(of, parts()?)?,
        },
        (Sort::SameSide, [_, _, ..]) => Ask::SameSide {
            parts: different(of, parts()?)?,
        },
        (Sort::Order | Sort::Together | Sort::SameSide, _) => return Err("It takes two names or more.".into()),
        (Sort::Edge, [part]) => Ask::Edge {
            part: part_id(self::part(board, part)?),
        },
        (Sort::Edge, _) => return Err("edge takes one part.".into()),
        (Sort::Apart, [_] | [_, _]) => {
            let mut parts = different(of, parts()?)?.into_iter();
            Ask::Apart {
                part: parts.next().ok_or("apart takes a part.")?,
                from: parts.next(),
                least: length.ok_or("apart needs mm, the least there has to be between them.")?,
            }
        }
        (Sort::Apart, _) => return Err("apart takes one part, or two.".into()),
        (Sort::Within, _) => return Err("within needs area, two corners of it across from each other.".into()),
    })
}

/// Parts in an area of the board that is theirs. When it isn't firm they go there if they can.
pub fn within(board: &Board, of: &[&str], area: Rect, firm: bool) -> Result<Ask, String> {
    if of.is_empty() {
        return Err("within takes one part or more.".into());
    }
    let parts: Result<_, String> = of.iter().map(|name| Ok(part_id(part(board, name)?))).collect();
    let mut parts = different(of, parts?)?;
    // It is known by its first part, so the same parts have to come out as the same room however they are named.
    parts.sort();
    Ok(Ask::Within { parts, area, firm })
}

/// What a need of the list is known by, from the names it begins with.
pub(crate) fn key(board: &Board, sort: Sort, of: &[&str]) -> Result<Key, String> {
    let first = of.first().ok_or("of has to name parts or pins.")?;
    let first_part = || {
        let (name, _) = split(board, first)?;
        Ok::<_, String>(part_id(part(board, name)?))
    };
    Ok(match sort {
        Sort::Near => Key::Near(spot(board, first)?),
        Sort::Loop => Key::Loop(first_part()?),
        Sort::Order => Key::Order(pin(board, first)?),
        Sort::Together => Key::Together(first_part()?),
        Sort::Edge => Key::Edge(first_part()?),
        Sort::Apart => {
            let other = of.get(1).map(|name| part(board, name).map(part_id));
            Key::Apart(first_part()?, other.transpose()?)
        }
        Sort::SameSide => Key::SameSide(first_part()?),
        Sort::Within => {
            let parts: Result<Vec<_>, String> = of.iter().map(|name| Ok(part_id(part(board, name)?))).collect();
            Key::Within(parts?.into_iter().min().ok_or("within takes one part or more.")?)
        }
    })
}

fn part<'a>(board: &'a Board, name: &str) -> Result<&'a Footprint, String> {
    names::part(board, name).map(|at| &*board.footprints[at])
}

/// "U1" and "U1.6". A reference may have a dot in it itself.
fn split<'a>(board: &Board, name: &'a str) -> Result<(&'a str, Option<&'a str>), String> {
    if names::part(board, name).is_ok() {
        return Ok((name, None));
    }
    match name.rsplit_once('.') {
        Some((part, pin)) => Ok((part, Some(pin))),
        None => names::part(board, name).map(|_| (name, None)),
    }
}

fn spot(board: &Board, name: &str) -> Result<Spot, String> {
    match split(board, name)? {
        (name, None) => Ok(Spot::Part(part_id(part(board, name)?))),
        _ => pin(board, name).map(Spot::Pin),
    }
}

fn pins(board: &Board, names: &[&str]) -> Result<Vec<PinName>, String> {
    names.iter().map(|name| pin(board, name)).collect()
}

fn pin(board: &Board, name: &str) -> Result<PinName, String> {
    let (part, pad) = pad(board, name)?;
    Ok(PinName {
        part: part_id(part),
        number: pad.number.clone(),
    })
}

/// A pin by its number, or by its name where only one pin has that.
fn pad<'a>(board: &'a Board, name: &str) -> Result<(&'a Footprint, &'a Pad), String> {
    let (reference, number) = split(board, name)?;
    let part = part(board, reference)?;
    let number = number.ok_or_else(|| format!("{reference} is a whole part. Name the pin, such as {reference}.1."))?;
    let pads = || part.pads.iter().filter(|pad| !pad.number.is_empty());
    let is_it = |name: &str| name == number || plain(name) == number;
    let called = |pad: &&Pad| pad.function.as_deref().is_some_and(is_it);
    let mut by_name = pads().filter(called);
    let found = pads().find(|pad| *pad.number == *number);
    let found = found.or_else(|| by_name.next().filter(|_| by_name.next().is_none()));
    found.map(|pad| (part, pad)).ok_or_else(|| {
        let all: BTreeSet<Arc<str>> = pads().map(|pad| pad.number.clone()).collect();
        let mut all: Vec<_> = all.into_iter().collect();
        all.sort_by(|a, b| names::by_name(a, b));
        format!("{reference} has no pin {number}. It has {}.", listed(all, 40))
    })
}

/// The pin that is meant by a whole part that something is to be near: the one that they share a net at, but for ground.
/// `None` if a pin was named.
fn shared_pin(board: &Board, what: &str, to: &str) -> Result<Option<String>, String> {
    let (reference, None) = split(board, to)? else {
        return Ok(None);
    };
    let (own, own_pin) = split(board, what)?;
    let own: BTreeSet<NetId> = match own_pin {
        Some(_) => [pad(board, what)?.1.net].into(),
        None => nets_of(part(board, own)?).collect(),
    };
    let is_shared = |pad: &&Pad| own.contains(&pad.net) && !is_ground(&names::net_name(board, pad.net));
    let to = part(board, reference)?;
    let shared: Vec<&Pad> = to.pads.iter().filter(is_shared).collect();
    let nets: BTreeSet<NetId> = shared.iter().map(|pad| pad.net).collect();
    match (nets.len(), shared.first()) {
        (1, Some(pad)) => Ok(Some(format!("{reference}.{}", pad.number))),
        (0, _) => Err(format!(
            "{reference} is a whole part. Name the pin, such as {reference}.1."
        )),
        _ => {
            let all = shared.iter().map(|pad| format!("{reference}.{}", pad.number));
            Err(format!(
                "{reference} is a whole part, joined at several nets. Name the pin: {}.",
                listed(all, 12)
            ))
        }
    }
}

/// Close to a pin belongs what is joined to it, if only through a part with two pins, as in a snubber.
fn joined(board: &Board, what: &str, to: &str) -> Result<(), String> {
    let (reference, own_pin) = split(board, what)?;
    let one = part(board, reference)?;
    let (other, at) = pad(board, to)?;
    if part_id(one) == part_id(other) {
        return Err(format!("{what} and {to} are on one part."));
    }
    let mut own: BTreeSet<NetId> = match own_pin {
        Some(_) => [pad(board, what)?.1.net].into(),
        None => nets_of(one).collect(),
    };
    let is_loose = |net: NetId| net == NetId::NONE || board.is_unconnected(net);
    own.retain(|net| !is_loose(*net));
    for (name, joins_nothing) in [(what, own.is_empty()), (to, is_loose(at.net))] {
        if joins_nothing {
            return Err(format!("{name} isn't connected to anything."));
        }
    }
    let is_between = |part: &Arc<Footprint>| {
        let nets: Vec<NetId> = nets_of(part).collect();
        nets.len() == 2 && nets.contains(&at.net) && nets.iter().any(|net| *net != at.net && own.contains(net))
    };
    if own.contains(&at.net) || board.footprints.iter().any(is_between) {
        return Ok(());
    }
    let net = |net: NetId| names::net_name(board, net);
    let theirs: BTreeSet<&str> = other
        .pads
        .iter()
        .filter(|pad| own.contains(&pad.net))
        .map(|pad| &*pad.number)
        .collect();
    let instead = match theirs.is_empty() {
        true => String::new(),
        false => format!(" Pins of {} on its nets: {}.", other.reference(), listed(theirs, 12)),
    };
    Err(format!(
        "{what} isn't joined to {to}, which is on {}. It is on {}.{instead}",
        net(at.net),
        listed(own.into_iter().map(net), 8)
    ))
}

fn nets_of(part: &Footprint) -> impl Iterator<Item = NetId> {
    let nets: BTreeSet<NetId> = part.pads.iter().map(|pad| pad.net).collect();
    nets.into_iter().filter(|net| *net != NetId::NONE)
}

/// A current goes from pin to pin by a net or through a part.
fn closed(board: &Board, of: &[&str]) -> Result<(), String> {
    let pads: Vec<_> = of.iter().map(|name| pad(board, name)).collect::<Result<_, _>>()?;
    for (n, (part, one)) in pads.iter().enumerate() {
        let next = (n + 1) % pads.len();
        let (other_part, other) = &pads[next];
        let is_joined = one.net == other.net && one.net != NetId::NONE;
        if !is_joined && !std::ptr::eq(*part, *other_part) {
            return Err(format!(
                "The loop is open between {} and {}: they are on {} and {}. Name both pins of each part it goes through.",
                of[n],
                of[next],
                names::net_name(board, one.net),
                names::net_name(board, other.net)
            ));
        }
    }
    Ok(())
}

fn different(names: &[&str], ids: Vec<Arc<str>>) -> Result<Vec<Arc<str>>, String> {
    let once: BTreeSet<&Arc<str>> = ids.iter().collect();
    match once.len() == ids.len() {
        true => Ok(ids),
        false => Err(format!("A part is named twice in {}.", names.join(", "))),
    }
}
