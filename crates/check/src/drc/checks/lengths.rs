//! Nets that are too short, too long, too unlike the others they go with, or have too many vias. A limit in time
//! is held against how long a signal takes, by the delays that the router uses too.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_matched_length.cpp`.
//! Copyright (C) CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::collections::{BTreeMap, HashSet};

use ecad_connect::ItemId as Joined;
use ecad_model::{NetId, Nm};
use ecad_rules::{Answer, Constraint, ItemId, Reason};
use rayon::prelude::*;

use super::{Check, Finding, Kind, Limit, Measured, Scene, Subject, never_near, out_of_range, position};

/// Nets are compared with each other, so all of them are looked at together.
pub(super) const LENGTHS: Check = Check {
    kinds: &[Kind::Length, Kind::Skew, Kind::ViaCount],
    subjects: |scene| {
        let is_asked = CONSTRAINTS
            .iter()
            .any(|&(constraint, _)| scene.rules.has_custom(constraint));
        is_asked.then_some(Subject::Board).into_iter().collect()
    },
    reach: never_near,
    run: |scene, _, out| {
        let nets: Vec<NetId> = (1..scene.board.nets.len()).map(|n| NetId(n as u32)).collect();
        for (constraint, kind) in CONSTRAINTS {
            if !scene.rules.has_custom(constraint) {
                continue;
            }
            let routes = nets.par_iter().flat_map_iter(|&net| routes(scene, net, constraint));
            let mut by_rule: BTreeMap<u32, (Answer, Vec<Route>)> = BTreeMap::new();
            for (rule, asked, route) in routes.collect::<Vec<_>>() {
                by_rule.entry(rule).or_insert((asked, Vec::new())).1.push(route);
            }
            for (asked, routes) in by_rule.values() {
                match kind {
                    Kind::Skew => check_skews(scene, asked, routes, out),
                    _ => routes
                        .iter()
                        .for_each(|route| out.extend(route.check(scene, kind, asked))),
                }
            }
        }
    },
};

const CONSTRAINTS: [(Constraint, Kind); 3] = [
    (Constraint::Length, Kind::Length),
    (Constraint::Skew, Kind::Skew),
    (Constraint::ViaCount, Kind::ViaCount),
];

/// The tracks, vias and pads of one net that a rule is about.
struct Route {
    net: NetId,
    items: Vec<ItemId>,
    /// In attoseconds when the rule is in time.
    length: Nm,
    vias: usize,
}

/// A net has one route for each rule that is about some of it.
fn routes(scene: &Scene, net: NetId, constraint: Constraint) -> Vec<(u32, Answer, Route)> {
    let mut by_rule: BTreeMap<u32, (Answer, HashSet<ItemId>)> = BTreeMap::new();
    for (id, item) in scene.net(net) {
        let layer = item.layers(scene.board).iter().next();
        let asked = scene.rules.ask(constraint, item, None, layer);
        if let Reason::Rule(rule) = asked.reason {
            by_rule.entry(rule).or_insert((asked, HashSet::new())).1.insert(id);
        }
    }
    let routes = by_rule.into_iter().map(|(rule, (asked, own))| {
        let items = scene.net(net).filter(|&(id, item)| {
            let layer = item.layers(scene.board).iter().next();
            own.contains(&id) || scene.rules.is_on_way_of(rule, item, layer)
        });
        let items: Vec<ItemId> = items.map(|(id, _)| id).collect();
        let length = length(scene, net, &items);
        let route = Route {
            net,
            length: if asked.in_time {
                delay(scene, net, length)
            } else {
                length
            },
            vias: items.iter().filter(|id| matches!(id, ItemId::Via(_))).count(),
            items,
        };
        (rule, asked, route)
    });
    routes.collect()
}

/// How long these parts of a net are. When they are the way from one pad to another, it is measured
/// as one, and so is a whole net.
fn length(scene: &Scene, net: NetId, items: &[ItemId]) -> Nm {
    if items.len() == scene.net(net).count() {
        return scene.connected.length_of(net).total();
    }
    let pads = items.iter().filter_map(|id| match id {
        ItemId::Pad(footprint, pad) => Some(Joined::Pad {
            footprint: *footprint as usize,
            pad: *pad as usize,
        }),
        _ => None,
    });
    let pads: Vec<Joined> = pads.collect();
    if let [from, to] = pads[..]
        && let Some(length) = scene.connected.length_between(from, to)
    {
        return length.total();
    }
    scene.length_of(items).total()
}

/// How long a signal takes along part of a net that is this long, in attoseconds.
// shortcut: part of a net is given the mean delay of the whole net, which is exact while the net keeps to one layer
// and one width; measure the part itself once a rule in time on part of a net is met
fn delay(scene: &Scene, net: NetId, length: Nm) -> Nm {
    let rules = scene.rules;
    let whole = scene.connected.length_of(net).total();
    let track = |track: &ecad_model::Track| rules.track_delay(net, track.layer, track.width);
    let delay = scene.connected.delay_of(net, track, rules.via_delay(net));
    (delay * length as f64 / whole.max(1) as f64).round() as Nm
}

impl Route {
    fn finding(&self, scene: &Scene, kind: Kind) -> Finding {
        let first = self.items.first().and_then(|&id| scene.item(id));
        Finding::new(kind, self.items.clone(), first.map(position).unwrap_or_default())
    }

    fn check(&self, scene: &Scene, kind: Kind, asked: &Answer) -> Option<Finding> {
        let found = match kind {
            Kind::ViaCount => self.vias as Nm,
            _ => self.length,
        };
        let at = self.finding(scene, kind).at;
        out_of_range(kind, self.items.clone(), at, asked, Measured::one(found as f64))
    }
}

fn check_skews(scene: &Scene, asked: &Answer, routes: &[Route], out: &mut Vec<Finding>) {
    if !asked.within_pairs {
        check_group(scene, asked, &routes.iter().collect::<Vec<_>>(), out);
        return;
    }
    for route in routes {
        let Some(pair) = scene.rules.pair(route.net).filter(|pair| pair.is_positive) else {
            continue;
        };
        if let Some(other) = routes.iter().find(|other| other.net == pair.other) {
            check_group(scene, asked, &[route, other], out);
        }
    }
}

/// Every net is compared with the longest.
fn check_group(scene: &Scene, asked: &Answer, routes: &[&Route], out: &mut Vec<Finding>) {
    let longest = routes
        .iter()
        .enumerate()
        .max_by_key(|(n, route)| (route.length, std::cmp::Reverse(*n)));
    let Some((reference, longest)) = longest else { return };
    for (n, route) in routes.iter().enumerate() {
        let skew = longest.length - route.length;
        let limit = match (asked.min, asked.max) {
            (_, Some(max)) if skew > max => Limit::AtMost(max),
            (Some(min), _) if skew < min && n != reference => Limit::AtLeast(min),
            _ => continue,
        };
        let finding = route
            .finding(scene, Kind::Skew)
            .because(asked)
            .measured(limit, skew as f64);
        out.push(finding.noting(format!("compared with {}", scene.net_name(longest.net))));
    }
}
