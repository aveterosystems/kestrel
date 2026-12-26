//! Pins that should not meet, and inputs that nothing drives.
//!
//! Ported from KiCad: ERC_TESTER::TestPinToPin of eeschema/erc/erc.cpp, with the matrix and the
//! weights of eeschema/erc/erc_settings.cpp.
//! Copyright (C) 2011 Wayne Stambaugh <stambaughw@gmail.com>
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::cmp::{Ordering, Reverse};

use ecad_model::*;
use ecad_nets::Net;

use super::Kind;
use super::checker::{Checker, Pin};
use super::names::{kind_name, sentence};

const O: Severity = Severity::Ignore;
const W: Severity = Severity::Warning;
const E: Severity = Severity::Error;

/// In the order of [`PinKind`].
const USUAL: PinMatrix = [
    [O, O, O, O, O, O, W, O, O, O, O, E],
    [O, E, O, W, O, O, W, O, E, E, E, E],
    [O, O, O, O, O, O, W, O, W, O, W, E],
    [O, W, O, O, O, O, W, W, E, W, W, E],
    [O, O, O, O, O, O, W, O, O, O, O, E],
    [O, O, O, O, O, O, O, O, O, O, O, E],
    [W, W, W, W, W, O, W, W, W, W, W, E],
    [O, O, O, W, O, O, W, O, O, O, O, E],
    [O, E, W, E, O, O, W, O, E, E, E, E],
    [O, E, O, W, O, O, W, O, E, O, O, E],
    [O, E, W, W, O, O, W, O, E, O, O, E],
    [E, E, E, E, E, E, E, E, E, E, E, E],
];

pub(super) fn check(c: &mut Checker) {
    if ![Kind::PinToPin, Kind::PowerPinNotDriven, Kind::PinNotDriven]
        .iter()
        .any(|&k| c.wants(k))
    {
        return;
    }
    for net in c.nets.all() {
        let mut pins = vec![];
        let mut marked = false;
        for &g in c.nets.groups_of(net) {
            let group = &c.nets.groups()[g as usize];
            marked |= c.no_connect(group).is_some();
            pins.extend(c.pins_on(group));
        }
        pins.sort_by(|a, b| by_reference(c, a, b));
        check_pairs(c, &pins);
        if !marked {
            check_driven(c, net, &pins);
        }
    }
}

fn by_reference(c: &Checker, a: &Pin, b: &Pin) -> Ordering {
    let reference = |p: &Pin| c.pages[p.instance as usize].reference(p.owner).to_owned();
    natural(&reference(a), &reference(b))
        .then_with(|| natural(&a.pin.number, &b.pin.number))
        .then_with(|| a.spot().cmp(&b.spot()))
}

/// Compares texts with their numbers as numbers, so that R2 comes before R10.
pub(super) fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a, b);
    loop {
        let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
        let (n, m) = (digits(a), digits(b));
        if n > 0 && m > 0 {
            let [x, y] = [&a[..n], &b[..m]].map(|s| s.trim_start_matches('0'));
            let order = x.len().cmp(&y.len()).then(x.cmp(y));
            if order.is_ne() {
                return order;
            }
            (a, b) = (&a[n..], &b[m..]);
            continue;
        }
        let (mut left, mut right) = (a.chars(), b.chars());
        match (left.next(), right.next()) {
            (Some(x), Some(y)) if x == y => (a, b) = (left.as_str(), right.as_str()),
            (x, y) => return x.cmp(&y),
        }
    }
}

/// Reports each pin that should not meet others once, against the nearest of them, starting with
/// the kinds that are most often the ones at fault.
fn check_pairs(c: &mut Checker, pins: &[Pin]) {
    if !c.wants(Kind::PinToPin) {
        return;
    }
    let matrix = c.settings.pins.as_deref().unwrap_or(&USUAL);
    let clash = |a: usize, b: usize| {
        let (a, b) = (&pins[a.min(b)], &pins[a.max(b)]);
        let same = a.instance == b.instance && a.is_stacked(b);
        let severity = matrix[a.pin.kind as usize][b.pin.kind as usize];
        (!same && severity != Severity::Ignore).then_some(severity)
    };
    let kinds = |p: &Pin| {
        pins.iter()
            .any(|o| matrix[p.pin.kind as usize][o.pin.kind as usize] != O)
    };
    if !pins.iter().any(kinds) {
        return;
    }
    let mut order: Vec<usize> = (0..pins.len()).collect();
    order.sort_by_key(|&p| Reverse(weight(pins[p].pin.kind)));
    let mut done = vec![false; pins.len()];
    let mut found = vec![];
    for p in order {
        done[p] = true;
        let others = (0..pins.len()).filter(|&o| !done[o]);
        let others: Vec<_> = others.filter_map(|o| Some((o, clash(p, o)?))).collect();
        if let Some((other, severity)) = nearest(pins, p, &others) {
            found.push((p, other, severity));
        }
    }
    for (p, other, severity) in found {
        let (a, b) = (&pins[p], &pins[other]);
        let [a_kind, b_kind] = [a, b].map(|p| kind_name(p.pin.kind));
        let names = [a, b].map(|p| c.name(p.spot()));
        let text = format!(
            "{} ({a_kind}) shouldn't be connected to {} ({b_kind}).",
            sentence(&names[0]),
            names[1]
        );
        c.report_as(severity, Kind::PinToPin, vec![a.spot(), b.spot()], a.at, text);
    }
}

/// The nearest on the same sheet, or the last if they are all on others.
fn nearest(pins: &[Pin], p: usize, others: &[(usize, Severity)]) -> Option<(usize, Severity)> {
    let here = |o: &&(usize, Severity)| pins[o.0].instance == pins[p].instance;
    let far = |o: &&(usize, Severity)| {
        let d = pins[o.0].at - pins[p].at;
        i128::from(d.x) * i128::from(d.x) + i128::from(d.y) * i128::from(d.y)
    };
    others.iter().filter(here).min_by_key(far).or(others.last()).copied()
}

/// How likely a pin of this kind is the one that is wrong.
fn weight(kind: PinKind) -> u32 {
    match kind {
        PinKind::Free => 11,
        PinKind::Unspecified => 10,
        PinKind::Passive => 9,
        PinKind::OpenCollector => 8,
        PinKind::OpenEmitter => 7,
        PinKind::Input => 6,
        PinKind::TriState => 5,
        PinKind::Bidirectional => 4,
        PinKind::Output => 3,
        PinKind::PowerIn => 2,
        PinKind::PowerOut => 1,
        PinKind::NoConnect => 0,
    }
}

/// Reports a net whose inputs get nothing: power inputs want a power output, and other inputs
/// anything that can drive them.
fn check_driven(c: &mut Checker, net: Net, pins: &[Pin]) {
    let is = |p: &Pin, kinds: &[PinKind]| kinds.contains(&p.pin.kind);
    let power = pins.iter().any(|p| is(p, &[PinKind::PowerIn]));
    let drivers: &[PinKind] = if power {
        &[PinKind::PowerOut]
    } else {
        &[
            PinKind::Output,
            PinKind::PowerOut,
            PinKind::Passive,
            PinKind::TriState,
            PinKind::Bidirectional,
        ]
    };
    if pins.iter().any(|p| is(p, drivers)) {
        return;
    }
    let mut inputs = pins.iter().filter(|p| is(p, &[PinKind::Input, PinKind::PowerIn]));
    let first = if power {
        inputs.find(|p| is(p, &[PinKind::PowerIn]))
    } else {
        // Something that can be seen, if there is anything.
        inputs.clone().find(|p| p.pin.visible).or(inputs.next())
    };
    let Some(first) = first else { return };
    let (kind, what) = if power {
        (Kind::PowerPinNotDriven, "no power output is on")
    } else {
        (Kind::PinNotDriven, "nothing drives")
    };
    let name = ecad_nets::unescape(c.nets.name(net));
    let text = format!("{} is an input, but {what} {name}.", sentence(&c.name(first.spot())));
    c.report(kind, vec![first.spot()], text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_in_texts_count_as_numbers() {
        let mut all = ["R10", "R2", "R", "A1B10", "A1B9", "R02X"];
        all.sort_by(|a, b| natural(a, b));
        assert_eq!(all, ["A1B9", "A1B10", "R", "R2", "R02X", "R10"]);
    }

    #[test]
    fn the_usual_matrix_reads_the_same_both_ways() {
        for (a, row) in USUAL.iter().enumerate() {
            for (b, severity) in row.iter().enumerate() {
                assert_eq!(*severity, USUAL[b][a], "{a} {b}");
            }
        }
    }
}
