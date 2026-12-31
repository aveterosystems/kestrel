//! Runs the checks on all cores, and again only where something has changed.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use ecad_connect::Connectivity;
use ecad_model::{Board, Nm, Severity, Whose};
use ecad_rules::{Change, Rules};
use rayon::prelude::*;

use super::checks::{self, Subject};
use super::scene::ZoneOutlines;
use super::severities::Severities;
use super::signals::Cuts;
use super::stale::{self, Stale};
use super::{Finding, Kind, Scene};
use crate::{Mark, TOLD_BY, accepted};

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

    pub fn is_stopped(&self) -> bool {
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
    /// As far as any check looked.
    reach: Nm,
    cuts: Arc<Cuts>,
}

/// How many subjects a thread takes at a time.
const BLOCK: usize = 64;

impl Checked {
    /// Checks a whole board. `None` when it was stopped.
    pub fn new(rules: Rules, progress: &Progress) -> Option<Self> {
        let connected = Connectivity::new(rules.board());
        let scene = Scene::new(&rules, &connected, &ZoneOutlines::new());
        let findings = run(&scene, |_| true, |_| true, progress)?;
        let (reach, cuts) = (reach(&scene), scene.cuts.clone());
        let zones = scene.into_zone_outlines();
        Some(Self {
            rules,
            connected,
            findings,
            zones,
            reach,
            cuts,
        })
    }

    /// Goes on to a changed board, and checks only what is near the changes. The findings are then the
    /// same as those of [`Self::new`]. `false` when it was stopped, and then nothing has changed.
    pub fn update(&mut self, board: &Board, progress: &Progress) -> bool {
        let rules = self.rules.after(board);
        let change = Change::between(self.rules.board(), board);
        let change = change.filter(|change| !change.counts_elsewhere(&self.rules, &rules));
        let Some(change) = change else {
            let all = Self::new(rules, progress);
            return all.map(|all| *self = all).is_some();
        };
        let places = stale::places(&self.rules, &rules, &change);
        let nets = self.connected.update(board);
        let mut scene = Scene::new(&rules, &self.connected, &self.zones);
        scene.cuts = self.cuts.clone();
        let reach = reach(&scene);
        let stale = Stale::new(&scene, &change, places, nets, reach.max(self.reach));
        scene.to_check = stale.items(&scene);
        let Some(findings) = run(&scene, |_| true, |subject| stale.has(subject), progress) else {
            self.connected.update(self.rules.board());
            return false;
        };
        self.zones = scene.into_zone_outlines();
        let old = std::mem::replace(&mut self.findings, findings).into_iter();
        let still = old.filter_map(|((check, subject), findings)| {
            let subject = subject.now(&change).filter(|&subject| !stale.has(subject))?;
            let findings = findings.into_iter().filter_map(|finding| finding.now(&change));
            Some(((check, subject), findings.collect()))
        });
        self.findings.extend(still);
        (self.rules, self.reach) = (rules, reach);
        true
    }

    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    /// Everything that is wrong, the worst first. Accepted findings are there too, marked as such.
    pub fn findings(&self) -> Vec<Finding> {
        let mut all: Vec<Finding> = self.findings.values().flatten().cloned().collect();
        mark_accepted(&self.rules, &mut all);
        all.sort_by(in_order);
        all
    }
}

/// The worst first, and then by what they are about.
fn in_order(a: &Finding, b: &Finding) -> std::cmp::Ordering {
    let key = |f: &Finding| (std::cmp::Reverse(f.severity), f.kind);
    key(a)
        .cmp(&key(b))
        .then_with(|| a.items.cmp(&b.items))
        .then_with(|| a.at.cmp(&b.at))
}

/// Runs the checks that find a kind of finding, and no others, on a whole board. `None` when it was stopped.
pub fn find(rules: &Rules, kind: Kind, progress: &Progress) -> Option<Vec<Finding>> {
    let (connected, zones) = (Connectivity::new(rules.board()), ZoneOutlines::new());
    let scene = Scene::new(rules, &connected, &zones);
    let findings = run(&scene, |check| check.kinds.contains(&kind), |_| true, progress)?;
    let mut findings: Vec<Finding> = findings.into_values().flatten().filter(|f| f.kind == kind).collect();
    mark_accepted(rules, &mut findings);
    findings.sort_by(in_order);
    Some(findings)
}

/// Done last and for all, so that accepting something needs no other run.
fn mark_accepted(rules: &Rules, all: &mut [Finding]) {
    let exclusions = &rules.check_settings().exclusions;
    if exclusions.is_empty() {
        return;
    }
    let mark = |finding: &Finding| {
        let told_by = finding.items.iter().take(TOLD_BY);
        let mut items: Vec<Whose> = told_by.filter_map(|id| Some(id.find(rules.board())?.whose())).collect();
        items.sort();
        Mark {
            kind: finding.kind.key(),
            at: finding.at,
            items,
            told: "",
        }
    };
    let marks: Vec<Mark> = all.iter().map(mark).collect();
    let covered = accepted(exclusions, &marks);
    for (finding, covered) in all.iter_mut().zip(covered) {
        if covered.is_some() {
            (finding.severity, finding.accepted) = (Severity::Excluded, covered);
        }
    }
}

fn reach(scene: &Scene) -> Nm {
    let reaches = checks::ALL.iter().map(|check| (check.reach)(scene));
    reaches.max().unwrap_or(0)
}

/// Runs every check of those asked for that is not switched off, on its `wanted` subjects.
fn run(
    scene: &Scene,
    asked: impl Fn(&checks::Check) -> bool + Sync,
    wanted: impl Fn(Subject) -> bool + Sync,
    progress: &Progress,
) -> Option<HashMap<Place, Vec<Finding>>> {
    let severities = Severities::new(scene.rules);
    let is_on = |check: &checks::Check| check.kinds.iter().any(|k| severities.of(*k) != Severity::Ignore);
    let on = checks::ALL.par_iter().enumerate();
    let on = on.filter(|(_, check)| asked(check) && is_on(check));
    let places: Vec<Place> = on
        .flat_map_iter(|(n, check)| (check.subjects)(scene).into_iter().map(move |s| (n, s)))
        .filter(|(_, subject)| wanted(*subject))
        .collect();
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
            findings.retain_mut(|f| severities.judge(f));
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
