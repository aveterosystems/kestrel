//! Dots where they belong and only there, and one wire where several pieces make a line.
//!
//! Ported from KiCad's `eeschema/schematic.cpp` (CleanUp), `eeschema/sch_line.cpp` (MergeOverlap),
//! `eeschema/sch_screen.cpp` (GetNeededJunctions) and `eeschema/bus-wire-junction.cpp` (DeleteJunction).
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::collections::{BTreeSet, HashSet, VecDeque};

use ecad_model::*;

use super::index::Wiring;
use super::meeting::{is_alike, shortened};
use crate::schematic::contacts::is_on;
use crate::schematic::work::Work;

/// Tidies what stands at some places, and what stands on the wires with one of the numbers in `touched`.
/// The rest of the sheet stays as it is, even where KiCad would tidy it too.
pub(in crate::schematic) fn tidy(work: &mut Work, places: impl IntoIterator<Item = Point>, touched: &HashSet<u32>) {
    let mut wiring = Wiring::on(work);
    let mut places: BTreeSet<Point> = places.into_iter().collect();
    for wire in &wiring.work.wires {
        if wire.src.is_some_and(|src| touched.contains(&src)) {
            places.extend(wiring.contacts.along(wire.start, wire.end));
        }
    }
    tidy_at(&mut wiring, &places);
    wiring.finish();
}

/// Tidies a whole sheet.
pub(in crate::schematic) fn tidy_all(work: &mut Work) {
    let touched = work.wires.iter().filter_map(|w| w.src).collect();
    let marks = work.junctions.iter().map(|j| j.at);
    let places: Vec<Point> = marks.chain(work.crosses.iter().map(|c| c.at)).collect();
    tidy(work, places, &touched);
}

/// Breaks the wires that pass a place in two, as they are where a dot is put.
pub(in crate::schematic) fn break_at(work: &mut Work, place: Point) {
    let mut wiring = Wiring::on(work);
    wiring.break_at(place);
    wiring.finish();
}

/// Takes out dots that nothing needs any more at some places, and joins wires there. It adds no dots.
pub(in crate::schematic) fn clean(work: &mut Work, places: impl IntoIterator<Item = Point>) {
    let mut wiring = Wiring::on(work);
    clean_at(&mut wiring, &places.into_iter().collect());
    wiring.finish();
}

fn tidy_at(wiring: &mut Wiring, places: &BTreeSet<Point>) {
    for &place in places {
        let meeting = wiring.meeting(place, false);
        if meeting.allows_dot() && !meeting.has_dot {
            wiring.add_dot(place);
        }
    }
    clean_at(wiring, places);
}

fn clean_at(wiring: &mut Wiring, places: &BTreeSet<Point>) {
    for &place in places {
        let meeting = wiring.meeting(place, true);
        if meeting.has_dot && !meeting.allows_dot() {
            wiring.remove_dots(place);
        }
    }
    let mut seen = HashSet::new();
    let is_new = |at: Point, seen: &mut HashSet<Point>| !places.contains(&at) || seen.insert(at);
    wiring.work.junctions.retain(|j| is_new(j.at, &mut seen));
    seen.clear();
    wiring.work.crosses.retain(|c| is_new(c.at, &mut seen));
    let near: BTreeSet<usize> = places.iter().flat_map(|&p| wiring.through(p)).collect();
    merge(wiring, near.into_iter().collect(), true);
}

/// Joins each of these wires with those that lie on one line with it, and takes out wires without length.
/// With `keep_forks` two that only meet stay apart where something else meets them.
fn merge(wiring: &mut Wiring, mut near: VecDeque<usize>, keep_forks: bool) {
    while let Some(n) = near.pop_front() {
        if wiring.is_gone(n) {
            continue;
        }
        if wiring.wire(n).start == wiring.wire(n).end {
            wiring.remove_wire(n);
            continue;
        }
        for other in wiring.lines.beside(wiring.wire(n)) {
            if other == n || wiring.is_gone(other) {
                continue;
            }
            let Some((start, end)) = merged(wiring, wiring.wire(n), wiring.wire(other), keep_forks) else {
                continue;
            };
            // The one that was there first stays, and with it all that its file says of it.
            let (stays, goes) = (n.min(other), n.max(other));
            wiring.remove_wire(goes);
            wiring.set_ends(stays, start, end);
            near.push_back(stays);
            break;
        }
    }
}

/// The ends of the one wire that two make, if they do.
fn merged(wiring: &Wiring, a: &Wire, b: &Wire, keep_forks: bool) -> Option<(Point, Point)> {
    let in_line = |p: Point| {
        let (along, to) = (a.end - a.start, p - a.start);
        along.x as i128 * to.y as i128 == along.y as i128 * to.x as i128
    };
    if b.start == b.end || !is_alike(a, b) || !in_line(b.start) || !in_line(b.end) {
        return None;
    }
    let shared = [b.start, b.end].into_iter().filter(|&p| is_on(a.start, a.end, p));
    let shared = shared.chain([a.start, a.end].into_iter().filter(|&p| is_on(b.start, b.end, p)));
    let shared: BTreeSet<Point> = shared.collect();
    let only = (shared.len() == 1).then(|| shared.first().copied()).flatten();
    if shared.is_empty() || only.is_some_and(|p| keep_forks && wiring.meeting(p, false).is_fork) {
        return None;
    }
    let ends = BTreeSet::from([a.start, a.end, b.start, b.end]);
    let (first, last) = (*ends.first()?, *ends.last()?);
    // As it ran before, so that a wire that only grows changes at one end only.
    if shortened(a.end - a.start) == shortened(last - first) {
        Some((first, last))
    } else {
        Some((last, first))
    }
}

/// Takes out dots, and joins the wires that go straight on there.
pub(in crate::schematic) fn remove_dots(work: &mut Work, dots: &[Point]) {
    let mut wiring = Wiring::on(work);
    for &place in dots {
        wiring.remove_dots(place);
        let here = wiring.through(place).into_iter();
        let ending: Vec<usize> = here
            .filter(|&n| [wiring.wire(n).start, wiring.wire(n).end].contains(&place))
            .collect();
        merge_at(&mut wiring, ending);
    }
    wiring.finish();
}

fn merge_at(wiring: &mut Wiring, ending: Vec<usize>) {
    for (k, &a) in ending.iter().enumerate() {
        for &b in &ending[k + 1..] {
            if wiring.is_gone(a) || wiring.is_gone(b) {
                continue;
            }
            if let Some((start, end)) = merged(wiring, wiring.wire(a), wiring.wire(b), false) {
                wiring.remove_wire(b);
                wiring.set_ends(a, start, end);
            }
        }
    }
}
