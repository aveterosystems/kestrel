//! Runs the checks on all cores, and again only where something has changed.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use ecad_connect::Connectivity;
use ecad_model::Severity;
use ecad_rules::Rules;
use rayon::prelude::*;

use super::checks::{self, Subject};
use super::scene::ZoneOutlines;
use super::{Finding, Kind, Scene};

/// How far a run is, and the way to stop it. Share it with the thread that shows it.
#[derive(Debug, Default)]
pub struct Progress {
    stopped: AtomicBool,
    done: AtomicUsize,
    all: AtomicUsize,
}

impl Progress {
    /// Makes the run end soon, with no result.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    /// From 0 to 1.
    pub fn fraction(&self) -> f32 {
        let all = self.all.load(Ordering::Relaxed).max(1);
        self.done.load(Ordering::Relaxed) as f32 / all as f32
    }

    fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }
}

/// Which check found something, and about what.
type Place = (usize, Subject);

/// A board that has been checked.
pub struct Checked {
    rules: Rules,
    connected: Connectivity,
    findings: HashMap<Place, Vec<Finding>>,
    zones: ZoneOutlines,
}

/// How many subjects a thread takes at a time.
const BLOCK: usize = 64;

impl Checked {
    /// Checks a whole board. `None` when it was stopped.
    pub fn new(rules: Rules, progress: &Progress) -> Option<Self> {
        let connected = Connectivity::new(rules.board());
        let scene = Scene::new(&rules, &connected, &ZoneOutlines::new());
        let severities = Severities::new(&rules);
        let wanted = |check: &checks::Check| check.kinds.iter().any(|k| severities.of(*k) != Severity::Ignore);
        let on = checks::ALL.iter().enumerate().filter(|(_, check)| wanted(check));
        let places: Vec<Place> = on
            .flat_map(|(n, check)| (check.subjects)(&scene).into_iter().map(move |s| (n, s)))
            .collect();
        let findings = run(&scene, &severities, &places, progress)?;
        let zones = scene.into_zone_outlines();
        Some(Self {
            rules,
            connected,
            findings,
            zones,
        })
    }

    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    /// Everything that is wrong, the worst first. Accepted findings are there too, marked as such.
    pub fn findings(&self) -> Vec<Finding> {
        let mut all: Vec<Finding> = self.findings.values().flatten().cloned().collect();
        all.sort_by(|a, b| {
            let key = |f: &Finding| (std::cmp::Reverse(f.severity), f.kind);
            key(a)
                .cmp(&key(b))
                .then_with(|| a.items.cmp(&b.items))
                .then_with(|| a.at.cmp(&b.at))
        });
        all
    }
}

fn run(
    scene: &Scene,
    severities: &Severities,
    places: &[Place],
    progress: &Progress,
) -> Option<HashMap<Place, Vec<Finding>>> {
    progress.done.store(0, Ordering::Relaxed);
    progress.all.store(places.len(), Ordering::Relaxed);
    let found = places.par_chunks(BLOCK).flat_map_iter(|block| {
        let mut found = Vec::new();
        for &(check, subject) in block {
            if progress.is_stopped() {
                break;
            }
            let mut findings = Vec::new();
            (checks::ALL[check].run)(scene, subject, &mut findings);
            findings.retain_mut(|f| severities.judge(f, scene));
            if !findings.is_empty() {
                found.push(((check, subject), findings));
            }
        }
        progress.done.fetch_add(block.len(), Ordering::Relaxed);
        found
    });
    let found = found.collect();
    (!progress.is_stopped()).then_some(found)
}

/// How bad each kind of finding is in this project, and what it accepts.
struct Severities {
    by_kind: HashMap<Kind, Severity>,
}

impl Severities {
    fn new(rules: &Rules) -> Self {
        let settings = rules.settings();
        let of = |kind: Kind| {
            settings
                .severities
                .get(kind.key())
                .copied()
                .unwrap_or(kind.usual_severity())
        };
        Self {
            by_kind: Kind::ALL.iter().map(|&k| (k, of(k))).collect(),
        }
    }

    fn of(&self, kind: Kind) -> Severity {
        self.by_kind.get(&kind).copied().unwrap_or(Severity::Error)
    }

    /// Settles how bad a finding is, and whether it counts at all.
    fn judge(&self, finding: &mut Finding, scene: &Scene) -> bool {
        // A kind that is switched off stays off whatever a rule says.
        if self.of(finding.kind) == Severity::Ignore {
            return false;
        }
        finding.severity = finding.from_rule.unwrap_or(self.of(finding.kind));
        if finding.severity != Severity::Ignore && is_accepted(finding, scene) {
            finding.severity = Severity::Excluded;
        }
        finding.severity != Severity::Ignore
    }
}

fn is_accepted(finding: &Finding, scene: &Scene) -> bool {
    let accepted = &scene.rules.settings().exclusions;
    if accepted.is_empty() {
        return false;
    }
    let mut items: Vec<_> = finding
        .items
        .iter()
        .filter_map(|&id| scene.item(id))
        .map(|i| i.source())
        .collect();
    items.sort();
    accepted.iter().any(|exclusion| {
        let mut wanted = exclusion.items.clone();
        wanted.sort();
        // An item the file does not have can be nothing that was found.
        *exclusion.kind == *finding.kind.key() && wanted == items && !wanted.contains(&None)
    })
}
