//! Crosstalk from tracks of other nets that run along a checked net, on its own layer or on another one with no plane
//! between.
//!
//! Each stretch where two tracks run along each other is cut across, and the cut holds every conductor in it up to the
//! planes: other lines, copper that carries return current, and copper of no net, which floats. The field solver of the
//! simulation gives the matrices of all of them, so a grounded track or area between two lines shields one from the
//! other as far as it really does. From the matrices Bogatin's coefficients, which hold for weak coupling
//! (*Signal and Power Integrity — Simplified*, 3rd ed., 2018, chapter 10), are put together: near-end crosstalk grows
//! with the coupled length until the time along it is half the rise time, and stays there; far-end crosstalk grows with
//! the coupled length over the rise time. Where the lines are coupled strongly the exact answer for the lines in the cut
//! is taken instead ([`ecad_sim::impedance::step_noise`], after Paul, *Analysis of Multiconductor Transmission Lines*,
//! 2nd ed., 2008).

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::{LayerId, NetId, Nm, Point, Track};
use ecad_rules::{Item, ItemId};

use super::super::checks::coupling::{Placed, Stretch, alongside, beside};
use super::super::checks::{Check, Subject};
use super::super::scene::Scene;
use super::cuts::Coupling;
use super::{Finding, Kind, Limit, is_signal, net_name, shared};

pub(in crate::drc) const CROSSTALK: Check = Check {
    kinds: &[Kind::Crosstalk],
    subjects,
    reach,
    run: |scene, subject, out| {
        if let Subject::Net(net) = subject {
            out.extend(crosstalk(scene, net));
        }
    },
};

/// Tracks further apart across the board than this many times the height over the plane are not looked at. Crosstalk
/// falls with about the square of the gap, and there the solver gives under 0.01 % at the near end, and under 0.1 % at
/// the far end of 10 cm of run for an edge of 50 ps, which the tests show.
const CUTOFF: f64 = 80.0;

/// Above this near-end share of one stretch the coefficients for weak coupling are left for the exact answer, and so
/// they are wherever a cut holds more lines than the two. Up to here they are within 1 % of it at the near end and 3 %
/// at the far end of a microstrip, by `ecad_sim`'s `weak_coupling_holds_until_the_lines_are_close`.
const STRONG: f64 = 0.03;

/// A pair of nets whose figure with nothing else in the cut, as for weak coupling, is under this share of the limit is
/// taken to stay under it. Strong coupling is a few per cent more than its weak figure, and copper around can raise
/// it, a floating track by a quarter on the tests' board, but not fourfold.
///
/// shortcut: the screen is a bound found on test boards, not proven, cut every pair in full once the check is fast
/// enough to.
const SCREEN: f64 = 0.25;

/// How many of the stretches of one net along another are cut with all there is around them. When this was written
/// four gave 1876 findings on the Video demo board, and one 1873.
const CUT_IN_FULL: usize = 1;

/// What one other net does to the victim over all the stretches along it.
#[derive(Default)]
struct Sum {
    /// Stretches alike, each with its metres.
    parts: Vec<(Coupling, f64)>,
    /// The stretch that adds most, with its weight, where it is and the layers of the two.
    strongest: Option<(f64, Point, LayerId, LayerId)>,
    /// The tracks of both nets that run along each other, the strongest pair first.
    items: Vec<ItemId>,
}

impl Sum {
    fn add(&mut self, stretch: &Stretch, coupling: Coupling) {
        let metres = stretch.length * 1e-9;
        let weight = coupling.near.abs() * metres;
        let ids = stretch.tracks.map(|(id, _)| id);
        if self.strongest.as_ref().is_none_or(|(most, ..)| weight > *most) {
            let layers = stretch.tracks.map(|(_, t)| t.layer);
            self.strongest = Some((weight, stretch.middle, layers[0], layers[1]));
            self.items.retain(|id| !ids.contains(id));
            self.items.splice(0..0, ids);
        } else {
            for id in ids {
                if !self.items.contains(&id) {
                    self.items.push(id);
                }
            }
        }
        let alike = self.parts.iter_mut().find(|(part, _)| part.is_like(&coupling));
        match alike {
            Some((_, length)) => *length += metres,
            None => self.parts.push((coupling, metres)),
        }
    }

    /// The shares at the near and the far end for an edge of this rise time, as for weakly coupled lines.
    fn weak_shares(&self, rise: f64) -> (f64, f64) {
        let (near, far) = weak(&self.parts, rise);
        (near, far.abs())
    }

    /// The shares at the near and the far end for an edge of this rise time. Where the coupling is strong, or a third
    /// line is in the cut, the stretches alike are worked out as lines; the others are added up as weakly coupled.
    ///
    /// shortcut: stretches alike stand for one run as long as all of them, and the near ends of runs apart are not
    /// added, solve the net as one line of many stretches once boards give findings that need it.
    fn shares(&self, rise: f64) -> (f64, f64) {
        let (strong, weakly): (Vec<_>, Vec<_>) = self.parts.iter().partition(|(part, _)| part.is_strong());
        let (mut near, mut far) = weak(weakly, rise);
        for entry in strong {
            let (part, metres) = entry;
            let exact = part.solved.noise(part.loud, *metres, rise);
            let (strong_near, strong_far) = exact.unwrap_or_else(|| weak([entry], rise));
            near = near.max(strong_near.abs());
            far += strong_far;
        }
        (near, far.abs())
    }
}

impl Coupling {
    /// Whether the two are the same cut with the same figures, as stretches at the same gap are.
    fn is_like(&self, other: &Coupling) -> bool {
        Arc::ptr_eq(&self.solved, &other.solved)
            && self.loud == other.loud
            && self.near == other.near
            && self.far == other.far
    }

    /// With a third line in the cut its own coefficients mix what that line passes on when it carries no current
    /// with what it passes on when it is at no voltage, and neither is how it is held.
    fn is_strong(&self) -> bool {
        self.near.abs() > STRONG || self.solved.capacitance.len() > 2
    }
}

/// The near-end share, saturated over all the stretches, and the far-end share, signed, of weakly coupled lines.
fn weak<'a>(parts: impl IntoIterator<Item = &'a (Coupling, f64)>, rise: f64) -> (f64, f64) {
    let (mut near, mut delay, mut far) = (0.0_f64, 0.0, 0.0);
    for (coupling, metres) in parts {
        near = near.max(coupling.near.abs());
        delay += metres * coupling.solved.delay;
        far += metres * coupling.far;
    }
    (near * (2.0 * delay / rise).min(1.0), far / rise)
}

fn subjects(scene: &Scene) -> Vec<Subject> {
    if !scene.rules.signal_checks().crosstalk {
        return vec![];
    }
    let nets = (1..scene.board.nets.len() as u32).map(NetId);
    let checked =
        nets.filter(|&net| is_signal(scene, net) && scene.net(net).any(|(_, item)| matches!(item, Item::Track(_))));
    checked.map(Subject::Net).collect()
}

/// As far as a track of another net is looked for.
pub(in crate::drc) fn reach(scene: &Scene) -> Nm {
    if !scene.rules.signal_checks().crosstalk {
        return 0;
    }
    let planes = &shared(scene).planes;
    let heights = scene.board.copper().filter_map(|layer| planes.height(layer));
    (heights.fold(0.0, f64::max) * CUTOFF).ceil() as Nm
}

fn crosstalk(scene: &Scene, victim: NetId) -> Vec<Finding> {
    let mut by_net: HashMap<NetId, Vec<(Stretch, Coupling)>> = HashMap::new();
    let tracks: Vec<Placed> = scene
        .net(victim)
        .filter_map(|(id, item)| match item {
            Item::Track(track) => Some((id, track)),
            _ => None,
        })
        .collect();
    for track in tracks {
        for (stretch, quick) in stretches(scene, track) {
            by_net
                .entry(stretch.tracks[1].1.net)
                .or_default()
                .push((stretch, quick));
        }
    }
    let checks = scene.rules.signal_checks();
    let mut by_net: Vec<(NetId, Vec<(Stretch, Coupling)>)> = by_net.into_iter().collect();
    by_net.sort_unstable_by_key(|(net, _)| *net);
    let over = by_net.into_iter().filter_map(|(loud, stretches)| {
        let mut quick = Sum::default();
        stretches
            .iter()
            .for_each(|(stretch, coupling)| quick.add(stretch, coupling.clone()));
        let (near, far) = quick.weak_shares(checks.rise_time);
        if near.max(far) < SCREEN * checks.crosstalk_limit {
            return None;
        }
        let sum = in_full(scene, &stretches);
        let (near, far) = sum.shares(checks.rise_time);
        let share = near.max(far);
        let (_, at, layer, other) = sum.strongest.as_ref()?;
        (share > checks.crosstalk_limit).then(|| {
            let shares = Shares {
                near,
                far,
                rise: checks.rise_time,
            };
            let note = note(scene, victim, loud, (*layer != *other).then_some(*other), shares);
            let mut finding = Finding::new(Kind::Crosstalk, sum.items.clone(), *at)
                .on(*layer)
                .noting(note);
            finding.wanted = Some(Limit::AtMost(in_millionths(checks.crosstalk_limit)));
            finding.found = Some(in_millionths(share));
            finding
        })
    });
    over.collect()
}

/// The stretches of one net again, the strongest cut with all there is around it. Where a cut cannot be solved, as
/// where copper overlaps, the stretch keeps its figure with nothing else in the cut.
///
/// shortcut: only the strongest stretches are cut in full and the others take on how much that changed them, cut each
/// once boards where what lies around a long run changes along it give findings that need it.
fn in_full(scene: &Scene, stretches: &[(Stretch, Coupling)]) -> Sum {
    let common = shared(scene);
    let weight = |(stretch, quick): &&(Stretch, Coupling)| quick.near.abs() * stretch.length;
    let mut order: Vec<&(Stretch, Coupling)> = stretches.iter().collect();
    order.sort_by(|a, b| weight(b).total_cmp(&weight(a)));
    let (cut, rest) = order.split_at(order.len().min(CUT_IN_FULL));
    let mut sum = Sum::default();
    let (mut was, mut is) = ([0.0; 2], [0.0; 2]);
    for (stretch, quick) in cut {
        let victim = stretch.tracks[0].1.layer;
        let (planes, height) = (
            common.planes.around(victim),
            common.planes.height(victim).unwrap_or(0.0),
        );
        let full = common
            .crosstalk
            .coupling(stretch, planes, height)
            .unwrap_or_else(|| quick.clone());
        let metres = stretch.length * 1e-9;
        was = [was[0] + quick.near * metres, was[1] + quick.far * metres];
        is = [is[0] + full.near * metres, is[1] + full.far * metres];
        sum.add(stretch, full);
    }
    let ratio = |k: usize| if was[k] != 0.0 { is[k] / was[k] } else { 1.0 };
    for (stretch, quick) in rest {
        let scaled = Coupling {
            near: quick.near * ratio(0),
            far: quick.far * ratio(1),
            ..quick.clone()
        };
        sum.add(stretch, scaled);
    }
    sum
}

/// A share in millionths, which is how findings carry it.
fn in_millionths(share: f64) -> Nm {
    (share * 1e6).round() as Nm
}

/// Every stretch where a track of another net that carries signals runs along this one, on its layer or another with
/// no plane between, with its coupling.
fn stretches<'a>(scene: &Scene<'a>, track: Placed<'a>) -> Vec<(Stretch<'a>, Coupling)> {
    let (id, victim) = track;
    let common = shared(scene);
    let planes = common.planes.around(victim.layer);
    let Some(height) = common.planes.height(victim.layer) else {
        return vec![];
    };
    let cutoff = height * CUTOFF;
    let Some(bounds) = scene.layer(victim.layer).of(id).map(|outline| outline.bounds) else {
        return vec![];
    };
    let partner = scene.rules.pair(victim.net).map(|pair| pair.other);
    let others: Vec<Placed> = open_layers(scene, victim.layer, planes)
        .into_iter()
        .flat_map(|layer| scene.layer(layer).near(&bounds, cutoff.ceil() as Nm))
        .filter_map(|entry| match scene.item(entry.id) {
            Some(Item::Track(other)) if is_aggressor(scene, victim, other, partner) => Some((entry.id, other)),
            _ => None,
        })
        .collect();
    // On its own layer a track that lies between screens what is beyond, which the field solver would find too but
    // at the cost of a cut for each; on the others no plane does.
    let mut near = beside(scene, track, &others);
    near.extend(alongside(track, &others));
    let near = near.into_iter().filter(|s| s.gap <= cutoff && s.length > 0.0);
    let solved = near.filter_map(|stretch| {
        let coupling = common.crosstalk.pair(&stretch, planes)?;
        Some((stretch, coupling))
    });
    solved.collect()
}

/// The copper layers that no plane parts from this one, itself first.
fn open_layers(scene: &Scene, layer: LayerId, planes: [Option<LayerId>; 2]) -> Vec<LayerId> {
    let copper: Vec<LayerId> = scene.board.copper().collect();
    let place = |id: LayerId| copper.iter().position(|&l| l == id);
    let Some(own) = place(layer) else { return vec![layer] };
    let first = planes[0].and_then(place).map_or(0, |p| p + 1);
    let last = planes[1].and_then(place).unwrap_or(copper.len());
    let between = copper[first.min(own)..last.max(own + 1)].iter().copied();
    let is_plane = |l: &LayerId| shared(scene).planes.is_plane(*l);
    std::iter::once(layer)
        .chain(between.filter(|l| *l != layer && !is_plane(l)))
        .collect()
}

fn is_aggressor(scene: &Scene, victim: &Track, other: &Track, partner: Option<NetId>) -> bool {
    other.net != victim.net
        && other.net != NetId::NONE
        && Some(other.net) != partner
        && shared(scene).is_line(scene, other.net)
}

/// The shares of a step at both ends, and the rise time of its edge.
struct Shares {
    near: f64,
    far: f64,
    rise: f64,
}

fn note(scene: &Scene, victim: NetId, loud: NetId, layer: Option<LayerId>, shares: Shares) -> String {
    let share = |v: f64| format!("{:.1} %", v * 100.0);
    let (beside, cure) = match layer {
        None => (
            format!("{} runs next to {}", net_name(scene, loud), net_name(scene, victim)),
            "",
        ),
        Some(layer) => (
            format!(
                "{} runs over {} on {}",
                net_name(scene, loud),
                net_name(scene, victim),
                scene.board.layers[layer.0 as usize].name
            ),
            ", or put a plane between the layers",
        ),
    };
    format!(
        "{beside}. A {:.0} ps edge couples {} into {} at the near end and {} at the far end. Increase the spacing, \
            shorten the parallel run, or use a closer reference plane{cure}.",
        shares.rise * 1e12,
        share(shares.near),
        net_name(scene, victim),
        share(shares.far)
    )
}
