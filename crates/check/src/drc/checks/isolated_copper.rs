//! Pieces of a filled zone that lead to no pad.
//!
//! Ported from `CN_CONNECTIVITY_ALGO::FillIsolatedIslandsMap` in KiCad's
//! `pcbnew/connectivity/connectivity_algo.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_connect::ItemId as Joined;
use ecad_model::NetId;
use ecad_rules::ItemId;

use super::{Check, Finding, Kind, Scene, Subject, never_near};

pub(super) const ISOLATED: Check = Check {
    kinds: &[Kind::IsolatedCopper],
    subjects: |scene| {
        let nets = scene.board.zones.iter().filter(|z| z.keepout.is_none()).map(|z| z.net);
        let mut nets: Vec<Subject> = nets.map(Subject::Net).collect();
        nets.sort_unstable();
        nets.dedup();
        nets
    },
    reach: never_near,
    run: |scene, subject, out| match subject {
        Subject::Net(NetId::NONE) => without_net(scene, out),
        Subject::Net(net) => on_net(scene, net, out),
        _ => {}
    },
};

fn on_net(scene: &Scene, net: NetId, out: &mut Vec<Finding>) {
    for cluster in scene.connected.clusters(net) {
        if cluster.iter().any(|id| matches!(id, Joined::Pad { .. })) {
            continue;
        }
        for id in cluster {
            if let Joined::Fill { zone, fill } = id {
                out.extend(isolated(scene, zone, fill));
            }
        }
    }
}

fn without_net(scene: &Scene, out: &mut Vec<Finding>) {
    let copper = scene.copper();
    let zones = scene.board.zones.iter().enumerate();
    for (n, zone) in zones.filter(|(_, z)| z.net == NetId::NONE && z.keepout.is_none()) {
        let fills = zone.fills.iter().enumerate().filter(|(_, f)| copper.contains(f.layer));
        out.extend(fills.filter_map(|(fill, _)| isolated(scene, n, fill)));
    }
}

fn isolated(scene: &Scene, zone: usize, fill: usize) -> Option<Finding> {
    let piece = scene.board.zones.get(zone).filter(|z| !z.teardrop)?.fills.get(fill)?;
    let at = *piece.outline.first()?;
    Some(Finding::new(Kind::IsolatedCopper, [ItemId::Zone(zone as u32)], at).on(piece.layer))
}
