//! The copper that a cut meets beside its track, on the same layer.

use ecad_model::NetId;

use super::copper::{Beside, BoardCopper, Span, within};
use super::cut::Cut;
use super::layers::endless;
use crate::impedance::section::Strip;

pub(super) struct Level {
    /// Copper that carries return current.
    pub grounds: Vec<Strip>,
    /// The nearest signal on each side, if no ground lies before it and it is not the mate.
    pub signals: Vec<(NetId, Strip)>,
}

/// The nearest track of a pair's other net.
pub(super) fn mate(cut: &Cut, signals: &[(NetId, Span)], partner: NetId) -> Option<Span> {
    let mates = signals.iter().filter(|(net, s)| *net == partner && is_off(cut, s));
    nearest(cut, mates.copied()).map(|(_, s)| s)
}

/// Looks as far as `shade` from the tracks. A plane keeps the field from what lies further off.
pub(super) fn level(cut: &Cut, copper: &BoardCopper, tracks: Beside, shade: f64) -> Level {
    let edge = cut.wide() + shade;
    let areas = copper.areas(&cut.ruler, cut.layer, edge, false, cut.net);
    let grounds = endless(within([tracks.grounds, areas].concat(), edge), edge);
    let clear = |s: &Span| {
        let free = |other: &Span| other[1] < s[0] || other[0] > s[1];
        is_off(cut, s) && grounds.iter().chain(&cut.mate).all(free)
    };
    let screen = cut.mate.filter(|_| !cut.behind);
    let reach = if cut.behind { cut.wide() } else { cut.half } + shade;
    let others = [true, false].map(|left| {
        let mine = |s: &Span| (s[1] < 0.0) == left;
        let way = |s: &Span| s[0].max(-s[1]);
        let before = |s: &Span| grounds.iter().chain(&screen).any(|g| mine(g) && way(g) < way(s));
        let near = |s: &Span| mine(s) && clear(s) && way(s) < reach && !before(s);
        nearest(cut, tracks.signals.iter().copied().filter(|(_, s)| near(s)))
    });
    // An opening with a track in it stays open.
    let (left, right) = grounds.into_iter().partition(|s| s[1] < 0.0);
    let grounds = [left, right].map(|side| cut.simplified(side, 0.0, f64::INFINITY));
    let strip = |s: &Span| cut.strip(cut.layer, *s, 0.0, f64::INFINITY);
    Level {
        grounds: grounds.iter().flatten().map(strip).collect(),
        signals: others
            .into_iter()
            .flatten()
            .map(|(net, s)| (net, cut.track(s)))
            .collect(),
    }
}

fn is_off(cut: &Cut, span: &Span) -> bool {
    span[0] > cut.half || span[1] < -cut.half
}

fn nearest(cut: &Cut, tracks: impl Iterator<Item = (NetId, Span)>) -> Option<(NetId, Span)> {
    let gap = |s: &Span| s[0].max(-s[1]) - cut.half;
    tracks.min_by(|a, b| gap(&a.1).total_cmp(&gap(&b.1)))
}
