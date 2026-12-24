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
    pub signals: Vec<Strip>,
}

/// The nearest track of a pair's other net.
pub(super) fn mate(cut: &Cut, signals: &[(NetId, Span)], partner: NetId) -> Option<Span> {
    let mates = signals.iter().filter(|(net, s)| *net == partner && is_off(cut, s));
    nearest(cut, mates.map(|(_, s)| *s))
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
    let others = [true, false].map(|left| {
        let mine = |s: &Span| (s[1] < 0.0) == left;
        let way = |s: &Span| s[0].max(-s[1]);
        let before = |s: &Span| grounds.iter().chain(&cut.mate).any(|g| mine(g) && way(g) < way(s));
        let kept = tracks.signals.iter().map(|(_, s)| *s);
        nearest(
            cut,
            kept.filter(|s| mine(s) && clear(s) && way(s) < cut.half + shade && !before(s)),
        )
    });
    // An opening with a track in it stays open.
    let (left, right) = grounds.into_iter().partition(|s| s[1] < 0.0);
    let grounds = [left, right].map(|side| cut.simplified(side, 0.0, f64::INFINITY));
    let strip = |s: &Span| cut.strip(cut.layer, *s, 0.0, f64::INFINITY);
    Level {
        grounds: grounds.iter().flatten().map(strip).collect(),
        signals: others.into_iter().flatten().map(|s| cut.track(s)).collect(),
    }
}

fn is_off(cut: &Cut, span: &Span) -> bool {
    span[0] > cut.half || span[1] < -cut.half
}

fn nearest(cut: &Cut, spans: impl Iterator<Item = Span>) -> Option<Span> {
    spans.min_by(|a, b| (a[0].max(-a[1]) - cut.half).total_cmp(&(b[0].max(-b[1]) - cut.half)))
}
