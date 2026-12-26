//! Crosstalk from tracks of other nets that run beside a checked net.
//!
//! Each stretch where two tracks run side by side is cut across and solved by the field solver of the simulation, so
//! the coefficients are those it shows. They are put together by Bogatin, *Signal and Power Integrity — Simplified*,
//! 3rd ed., 2018, chapter 10: near-end crosstalk grows with the coupled length until the time along it
//! is half the rise time, and stays there; far-end crosstalk grows with the coupled length over the rise time.

use std::collections::HashMap;
use std::sync::Mutex;

use ecad_model::{LayerId, NetId, Nm, Point, Track};
use ecad_rules::{Item, ItemId};
use ecad_sim::impedance::{Section, Stackup, Strip, solve};

use super::super::checks::coupling::{Placed, Stretch, beside};
use super::super::checks::{Check, Subject};
use super::super::scene::Scene;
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

/// Tracks further apart than this many times the height over the plane are not looked at. Crosstalk falls with about
/// the square of the gap, and there the solver gives under 0.01 % at the near end, and under 0.1 % at the far end of
/// 10 cm of run for an edge of 50 ps, which the tests show.
///
/// shortcut: filled areas between two tracks do not hide them from each other, count them once they give false
/// findings.
const CUTOFF: f64 = 80.0;

/// What a cross-section of two tracks gives: the coefficients of the victim for a step on the other, and the delay.
#[derive(Clone, Copy, Debug)]
struct Coupling {
    /// Share of the step at the near end, once saturated.
    near: f64,
    /// Seconds per metre, as [`ecad_sim::impedance::Crosstalk::far`].
    far: f64,
    /// Of the victim, in seconds per metre.
    delay: f64,
}

/// Solves cross-sections, each once in a run.
pub(in crate::drc) struct Solver {
    stack: Option<Stackup>,
    solved: Mutex<HashMap<Section, Option<Coupling>>>,
}

impl Solver {
    pub fn new(scene: &Scene) -> Self {
        let is_on = scene.rules.signal_checks().crosstalk;
        Self {
            stack: is_on.then(|| Stackup::new(scene.board).ok()).flatten(),
            solved: Mutex::default(),
        }
    }

    fn coupling(&self, section: Section) -> Option<Coupling> {
        let stack = self.stack.as_ref()?;
        if let Some(known) = self.solved.lock().ok()?.get(&section) {
            return *known;
        }
        let found = solve(stack, &section).ok().and_then(|answer| {
            let crosstalk = answer.crosstalk(0, 1)?;
            Some(Coupling {
                near: crosstalk.near,
                far: crosstalk.far,
                delay: answer.tracks.first()?.delay,
            })
        });
        self.solved.lock().ok()?.insert(section, found);
        found
    }
}

/// What one other net does to the victim over all the stretches beside it.
#[derive(Default)]
struct Sum {
    /// The largest saturated near-end share of any stretch.
    near: f64,
    /// Seconds along the coupled length.
    delay: f64,
    /// Far-end seconds: coefficient times length, signed.
    far: f64,
    /// The stretch that adds most, with its share of the far end and the near end.
    strongest: Option<(f64, [ItemId; 2], Point, LayerId)>,
}

impl Sum {
    fn add(&mut self, stretch: &Stretch, coupling: Coupling) {
        let metres = stretch.length * 1e-9;
        self.near = self.near.max(coupling.near.abs());
        self.delay += metres * coupling.delay;
        self.far += metres * coupling.far;
        let weight = coupling.near.abs() * metres;
        if self.strongest.is_none_or(|(most, ..)| weight > most) {
            let ids = stretch.tracks.map(|(id, _)| id);
            self.strongest = Some((weight, ids, stretch.middle, stretch.layer));
        }
    }

    /// The shares at the near and the far end for an edge of this rise time.
    fn shares(&self, rise: f64) -> (f64, f64) {
        (self.near * (2.0 * self.delay / rise).min(1.0), (self.far / rise).abs())
    }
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
    let mut sums: HashMap<NetId, Sum> = HashMap::new();
    let tracks: Vec<Placed> = scene
        .net(victim)
        .filter_map(|(id, item)| match item {
            Item::Track(track) => Some((id, track)),
            _ => None,
        })
        .collect();
    for track in tracks {
        for (stretch, coupling) in stretches(scene, track) {
            sums.entry(stretch.tracks[1].1.net).or_default().add(&stretch, coupling);
        }
    }
    let checks = scene.rules.signal_checks();
    let mut sums: Vec<(NetId, Sum)> = sums.into_iter().collect();
    sums.sort_unstable_by_key(|(net, _)| *net);
    let over = sums.into_iter().filter_map(|(loud, sum)| {
        let (near, far) = sum.shares(checks.rise_time);
        let share = near.max(far);
        let (_, items, at, layer) = sum.strongest?;
        (share > checks.crosstalk_limit).then(|| {
            let note = note(scene, victim, loud, near, far, checks.rise_time);
            let mut finding = Finding::new(Kind::Crosstalk, items.to_vec(), at).on(layer).noting(note);
            finding.wanted = Some(Limit::AtMost(in_millionths(checks.crosstalk_limit)));
            finding.found = Some(in_millionths(share));
            finding
        })
    });
    over.collect()
}

/// A share in millionths, which is how findings carry it.
fn in_millionths(share: f64) -> Nm {
    (share * 1e6).round() as Nm
}

/// Every stretch where a track of another net that carries signals runs beside this one, with its coupling.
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
    let others: Vec<Placed> = scene
        .layer(victim.layer)
        .near(&bounds, cutoff.ceil() as Nm)
        .filter_map(|entry| match scene.item(entry.id) {
            Some(Item::Track(other)) if is_aggressor(scene, victim, other, partner) => Some((entry.id, other)),
            _ => None,
        })
        .collect();
    let near = beside(scene, track, &others)
        .into_iter()
        .filter(|s| s.gap <= cutoff && s.length > 0.0);
    let solved = near.filter_map(|stretch| {
        let coupling = common.crosstalk.coupling(section(&stretch, planes))?;
        Some((stretch, coupling))
    });
    solved.collect()
}

fn is_aggressor(scene: &Scene, victim: &Track, other: &Track, partner: Option<NetId>) -> bool {
    other.net != victim.net
        && other.net != NetId::NONE
        && Some(other.net) != partner
        && shared(scene).is_line(scene, other.net)
}

/// The cross-section of a stretch: the victim, then the other track, over the planes.
fn section(stretch: &Stretch, planes: [Option<LayerId>; 2]) -> Section {
    let [(_, victim), (_, other)] = stretch.tracks;
    // To a micrometre, so that stretches that differ by a hair are solved once.
    let gap = ((stretch.gap / 1_000.0).round() as Nm * 1_000).max(1_000);
    let tracks = vec![
        Strip {
            layer: stretch.layer,
            left: 0,
            right: victim.width,
        },
        Strip {
            layer: stretch.layer,
            left: victim.width + gap,
            right: victim.width + gap + other.width,
        },
    ];
    Section {
        tracks,
        returns: planes.into_iter().flatten().map(Strip::plane).collect(),
        masked: true,
    }
}

fn note(scene: &Scene, victim: NetId, loud: NetId, near: f64, far: f64, rise: f64) -> String {
    let share = |v: f64| format!("{:.1} %", v * 100.0);
    format!(
        "{} runs beside {}. A step of {:.0} ps on it puts {} on {} at the near end and {} at the far end, which can \
         be read as a wrong bit. Move the tracks apart, shorten the run side by side, or put a plane closer under them.",
        net_name(scene, loud),
        net_name(scene, victim),
        rise * 1e12,
        share(near),
        net_name(scene, victim),
        share(far)
    )
}
