//! The gap between the two tracks of a differential pair, and how far they run apart.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_diff_pair_coupling.cpp`.
//! Copyright (C) CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::collections::BTreeMap;

use ecad_model::{NetId, Track, TrackShape};
use ecad_rules::{Answer, Constraint, Item, ItemId, Reason};

use super::coupling::{Placed, Stretch, beside};
use super::track_size::middle;
use super::{Check, Finding, Kind, Limit, Scene, Subject, TOLERANCE};

/// The subject is the positive net of a pair. Copper of other nets counts where it lies between the
/// two, so the reach is as far as tracks of a pair can sensibly be apart.
pub(super) const PAIRS: Check = Check {
    kinds: &[Kind::PairGap, Kind::PairUncoupled],
    subjects: |scene| {
        let nets = (0..scene.board.nets.len()).map(|n| NetId(n as u32));
        let positive = nets.filter(|&net| scene.rules.pair(net).is_some_and(|pair| pair.is_positive));
        positive.map(Subject::Net).collect()
    },
    reach: |scene| scene.rules.largest(Constraint::PairGap),
    run: |scene, subject, out| {
        let Subject::Net(positive) = subject else { return };
        let Some(pair) = scene.rules.pair(positive) else { return };
        let halves = [positive, pair.other].map(|net| tracks(scene, net));
        if halves.iter().all(Vec::is_empty) {
            return;
        }
        let stretches: Vec<Stretch> = halves[0].iter().flat_map(|&t| beside(scene, t, &halves[1])).collect();
        let fitting = check_gaps(scene, &stretches, out);
        check_uncoupled(scene, &halves, &fitting, out);
    },
};

/// Tracks that are bent to be longer are apart on purpose: those the file says are, and those tuned since.
fn tracks<'a>(scene: &Scene<'a>, net: NetId) -> Vec<Placed<'a>> {
    let tuned = &scene.rules.settings().tuned;
    let generated = scene.board.groups.iter().filter(|group| group.generated.is_some());
    let tuned_since: Vec<u32> = generated.flat_map(|group| group.members.iter().copied()).collect();
    let is_tuned = |src: u32| tuned.contains(&src) || tuned_since.contains(&src);
    let tracks = scene.net(net).filter_map(|(id, item)| match item {
        Item::Track(track) if !track.src.is_some_and(is_tuned) => Some((id, track)),
        _ => None,
    });
    tracks.collect()
}

/// Gives the stretches whose gap is right.
fn check_gaps<'s, 'a>(scene: &Scene, stretches: &'s [Stretch<'a>], out: &mut Vec<Finding>) -> Vec<&'s Stretch<'a>> {
    let mut fitting = Vec::new();
    for stretch in stretches {
        let [(a, track), (b, other)] = stretch.tracks;
        let (first, second) = (Item::Track(track), Some(Item::Track(other)));
        let asked = scene.rules.ask(Constraint::PairGap, first, second, Some(stretch.layer));
        let too_small = asked.min.filter(|&min| stretch.gap < (min - TOLERANCE) as f64);
        let too_large = asked.max.filter(|&max| stretch.gap > (max + TOLERANCE) as f64);
        let limit = too_small.map(Limit::AtLeast).or(too_large.map(Limit::AtMost));
        let Some(limit) = limit else {
            fitting.push(stretch);
            continue;
        };
        let finding = Finding::new(Kind::PairGap, [a, b], middle(track)).on(stretch.layer);
        out.push(finding.because(&asked).measured(limit, stretch.gap));
    }
    fitting
}

/// The tracks that one rule is about, and how long those of each half are together.
struct Group {
    asked: Answer,
    items: Vec<ItemId>,
    lengths: [f64; 2],
}

fn check_uncoupled(scene: &Scene, halves: &[Vec<Placed>; 2], fitting: &[&Stretch], out: &mut Vec<Finding>) {
    let mut groups: BTreeMap<u32, Group> = BTreeMap::new();
    let mut group_of = BTreeMap::new();
    for (half, tracks) in halves.iter().enumerate() {
        for &(id, track) in tracks {
            let asked = scene
                .rules
                .ask(Constraint::PairUncoupled, Item::Track(track), None, Some(track.layer));
            let (Some(_), Reason::Rule(rule)) = (asked.max, asked.reason) else {
                continue;
            };
            let group = groups.entry(rule).or_insert_with(|| Group {
                asked,
                items: Vec::new(),
                lengths: [0.0; 2],
            });
            group.items.push(id);
            group.lengths[half] += length(track);
            group_of.insert(id, rule);
        }
    }
    for (rule, group) in groups {
        let is_in = |stretch: &&&Stretch| stretch.tracks.iter().all(|(id, _)| group_of.get(id) == Some(&rule));
        let coupled: f64 = fitting.iter().filter(is_in).map(|stretch| stretch.length).sum();
        let uncoupled = group.lengths[0].max(group.lengths[1]) - coupled;
        let (Some(max), Some(&first)) = (group.asked.max, group.items.first()) else {
            continue;
        };
        if uncoupled > max as f64 {
            let at = scene.item(first).map(super::position).unwrap_or_default();
            let finding = Finding::new(Kind::PairUncoupled, group.items, at).because(&group.asked);
            out.push(finding.measured(Limit::AtMost(max), uncoupled));
        }
    }
}

fn length(track: &Track) -> f64 {
    match track.shape {
        TrackShape::Line { start, end } => start.distance(end),
        TrackShape::Arc(arc) => arc.length(),
    }
}
