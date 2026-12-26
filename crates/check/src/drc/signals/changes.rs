//! Signals that change layer between two planes with no way for their return current to follow.
//!
//! When a signal goes through a via from one plane to another, its return current has to cross between the planes
//! as well. Planes of one net are crossed by a via of that net, and planes of two nets by a capacitor between them.
//! Without one close by the current spreads between the planes as noise (Bogatin, *Signal and Power Integrity —
//! Simplified*, 3rd ed., 2018, on return paths that switch reference planes). Texas Instruments asks for stitching
//! vias within 200 mil of the signal via (High-Speed Interface Layout Guidelines, SPRAAR7J, section 2.4), which is the
//! usual distance.

use ecad_model::{LayerId, NetId, Nm, Point, Rect, TrackShape, Via, ViaSpan};
use ecad_rules::{Item, ItemId};

use super::super::checks::{Check, Subject, items};
use super::super::scene::Scene;
use super::planes::copper_near;
use super::{Finding, Kind, Limit, is_signal, net_name, shared};

pub(in crate::drc) const CHANGES: Check = Check {
    kinds: &[Kind::ReferenceChange],
    subjects: |scene| items(scene, is_checked),
    reach: |scene| scene.rules.signal_checks().return_distance,
    run: |scene, subject, out| {
        if let Subject::Item(id) = subject
            && let Some(Item::Via(via)) = scene.item(id)
        {
            out.extend(change(scene, id, via));
        }
    },
};

/// A plane a signal takes its return from, and the net of its copper there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Reference {
    layer: LayerId,
    net: NetId,
}

/// How many times the return distance is looked for a return, so that a finding can say how far the nearest is.
/// A finding with nothing found has none within that.
pub const RETURN_LOOK: Nm = 4;

fn is_checked(scene: &Scene, item: Item) -> bool {
    let Item::Via(via) = item else { return false };
    scene.rules.signal_checks().changes && is_signal(scene, via.net)
}

fn change(scene: &Scene, id: ItemId, via: &Via) -> Option<Finding> {
    let layers = joined_layers(scene, via);
    let distance = scene.rules.signal_checks().return_distance;
    let mut worst: Option<(Reference, Reference, Option<f64>)> = None;
    for (n, &first) in layers.iter().enumerate() {
        for &second in &layers[n + 1..] {
            let [a, b] = [first, second].map(|layer| references(scene, via, layer));
            if a.is_empty() || b.is_empty() || a.iter().any(|r| b.contains(r)) {
                continue;
            }
            let pairs = a.iter().flat_map(|&ra| b.iter().map(move |&rb| (ra, rb)));
            let nearest = pairs.map(|(ra, rb)| (ra, rb, nearest_return(scene, via, ra, rb, distance * RETURN_LOOK)));
            let best = nearest.min_by(|x, y| x.2.unwrap_or(f64::MAX).total_cmp(&y.2.unwrap_or(f64::MAX)))?;
            if best.2.is_none_or(|d| d > distance as f64) {
                worst = Some(best);
            }
        }
    }
    let (from, to, found) = worst?;
    let mut finding = Finding::new(Kind::ReferenceChange, vec![id], via.at).noting(note(scene, via.net, from, to));
    finding.wanted = Some(Limit::AtMost(distance));
    finding.found = found.map(|d| d.round() as Nm);
    Some(finding)
}

/// The copper layers where tracks of the via's net end on it.
fn joined_layers(scene: &Scene, via: &Via) -> Vec<LayerId> {
    let radius = via.size as f64 / 2.0;
    let mut layers: Vec<LayerId> = scene
        .net(via.net)
        .filter_map(|(_, item)| match item {
            Item::Track(track) => {
                let (start, end) = match track.shape {
                    TrackShape::Line { start, end } => (start, end),
                    TrackShape::Arc(arc) => (arc.start, arc.end),
                };
                let ends_here = start.distance(via.at) <= radius || end.distance(via.at) <= radius;
                ends_here.then_some(track.layer)
            }
            _ => None,
        })
        .collect();
    layers.sort_unstable();
    layers.dedup();
    layers
}

/// The planes a track on a layer takes its return from, at the via. The plane is open round the via, so the copper
/// nearest to it counts.
fn references(scene: &Scene, via: &Via, layer: LayerId) -> Vec<Reference> {
    let reach = via.size + scene.rules.signal_checks().return_distance;
    let planes = shared(scene).planes.references(layer);
    let found = planes.into_iter().filter_map(|plane| {
        let net = copper_near(scene, plane, via.at, via.net, reach)?;
        Some(Reference { layer: plane, net })
    });
    found.collect()
}

/// How far the nearest way is for the return current from one plane to the other: a via or plated hole of their net
/// when both are of one net, and a capacitor between the two nets when they are not.
fn nearest_return(scene: &Scene, via: &Via, a: Reference, b: Reference, reach: Nm) -> Option<f64> {
    let near = |at: Point| at.distance(via.at);
    if a.net == b.net {
        let ways = scene.net(a.net).filter_map(|(_, item)| match item {
            Item::Via(other) if ViaSpan::of(other).joins(a.layer, b.layer) => Some(near(other.at)),
            Item::Pad(footprint, pad) if pad.drill.is_some() => Some(near(footprint.place.apply(pad.at))),
            _ => None,
        });
        return ways.filter(|&d| d <= reach as f64).reduce(f64::min);
    }
    let area = Rect::around([via.at]).grown(reach);
    let capacitors = scene.board.footprints.iter().filter(|f| is_capacitor(f.reference()));
    let between = capacitors.filter_map(|footprint| {
        let pads = footprint
            .pads
            .iter()
            .map(|pad| (pad.net, footprint.place.apply(pad.at)));
        let pads: Vec<(NetId, Point)> = pads.filter(|(_, at)| area.contains(*at)).collect();
        let has = |net: NetId| pads.iter().any(|(n, _)| *n == net);
        (has(a.net) && has(b.net)).then(|| pads.iter().map(|(_, at)| near(*at)).fold(f64::MAX, f64::min))
    });
    between.filter(|&d| d <= reach as f64).reduce(f64::min)
}

/// Capacitors are called C and a number, by IEEE 315 and IEC 81346-2.
fn is_capacitor(reference: &str) -> bool {
    let mut letters = reference.chars();
    letters.next() == Some('C') && letters.next().is_some_and(|c| c.is_ascii_digit())
}

fn note(scene: &Scene, net: NetId, from: Reference, to: Reference) -> String {
    let layer = |r: Reference| {
        scene
            .board
            .layers
            .get(r.layer.0 as usize)
            .map_or("", |l| &l.name)
            .to_owned()
    };
    let plane = |r: Reference| format!("{} on {}", net_name(scene, r.net), layer(r));
    let mend = if from.net == to.net {
        format!("Add a via of {} beside it.", net_name(scene, from.net))
    } else {
        format!(
            "Add a capacitor between {} and {} beside it.",
            net_name(scene, from.net),
            net_name(scene, to.net)
        )
    };
    format!(
        "{} goes from over {} to over {}. Its return current has no near way between the two and spreads as noise. \
         {mend}",
        net_name(scene, net),
        plane(from),
        plane(to)
    )
}
