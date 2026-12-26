//! What the figures along a line come to: its usual impedance, how much of it is off, and where.

use std::collections::HashMap;

use ecad_model::{LayerId, NetId, Point};
use ecad_sim::{
    Target,
    impedance::{AlongNet, Piece, Return, Stretch, met_by_edge},
};

/// Two places closer than this, in nanometres, on the two tracks of a pair are one.
const SAME_PLACE: f64 = 1e6;

/// Tracks of a pair have to part at pins and vias. Only over more than this, in nanometres, is it worth a word.
const APART: f64 = 1e6;

/// A partial way back counts as this much more off than its impedance is.
const PARTIAL: f64 = 0.1;

/// What is wrong at a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(in crate::simulate) enum Fault {
    /// No copper brings the current back.
    Missing,
    /// Copper above or below covers only a part of the track's width.
    Partial,
    High,
    Low,
    /// One track of a pair runs without the other.
    Apart,
}

/// A stretch of track with one thing wrong with it.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::simulate) struct Place {
    pub fault: Fault,
    pub net: NetId,
    /// The piece that is worst.
    pub piece: Piece,
    /// In nanometres, along the track.
    pub length: f64,
    /// The impedance that is furthest off.
    pub ohms: Option<f64>,
    ends: Vec<[Point; 2]>,
}

impl Place {
    pub(in crate::simulate) fn at(&self) -> Point {
        middle(&self.piece)
    }
}

/// A line held against what is asked of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::simulate) struct Judged {
    /// Half of the length is above it and half below.
    pub usual: Option<f64>,
    /// The lowest and the highest.
    pub range: Option<[f64; 2]>,
    /// The lowest and the highest that an edge of its signal meets. Only with a target.
    pub met: Option<[f64; 2]>,
    /// Nanometres without a way back, and with only a part of one.
    pub missing: f64,
    pub partial: f64,
    /// The worst first.
    pub places: Vec<Place>,
}

impl Judged {
    /// A line has to be made for its target as a whole, and an edge must meet nothing that is far off it.
    pub(in crate::simulate) fn passes(&self, target: &Target) -> bool {
        let met = self.met.is_some_and(|met| met.iter().all(|z| !is_off(*z, target)));
        self.missing == 0. && met && self.usual.is_some_and(|z| !is_off(z, target))
    }
}

/// Whether an impedance is outside the tolerance.
pub(in crate::simulate) fn is_off(ohms: f64, target: &Target) -> bool {
    (ohms / target.ohms - 1.).abs() > target.tolerance
}

/// The impedance of the line at a piece: between both tracks for a pair.
pub(in crate::simulate) fn ohms(piece: &Piece, pair: bool) -> Option<f64> {
    if pair { piece.differential } else { piece.impedance }
}

pub(in crate::simulate) fn length(piece: &Piece) -> f64 {
    piece.from.distance(piece.to)
}

pub(super) fn middle(piece: &Piece) -> Point {
    Point::new(piece.from.x.midpoint(piece.to.x), piece.from.y.midpoint(piece.to.y))
}

/// `along` holds the line's net, and then its partner for a pair. Its signal rises from 10 to 90 % in `edge` seconds,
/// and `delay` says how many seconds a piece takes.
pub(in crate::simulate) fn judge(
    along: &[(NetId, AlongNet)],
    target: Option<&Target>,
    edge: f64,
    delay: impl Fn(&Piece) -> f64,
) -> Judged {
    let pair = along.len() > 1;
    let all = || along.iter().flat_map(|(_, a)| &a.pieces);
    let mut figures: Vec<(f64, f64)> = all().filter_map(|p| Some((ohms(p, pair)?, length(p)))).collect();
    figures.sort_by(|a, b| a.0.total_cmp(&b.0));
    let whole: f64 = figures.iter().map(|f| f.1).sum();
    let mut sum = 0.;
    let usual = figures.iter().find(|f| {
        sum += f.1;
        sum >= whole / 2.
    });
    let usual = usual.map(|f| f.0);
    let of = |path| all().filter(|p| p.path == path).map(length).sum();
    Judged {
        usual,
        range: figures.first().zip(figures.last()).map(|(a, b)| [a.0, b.0]),
        met: target.and_then(|t| met(along, t, edge, delay)),
        missing: of(Return::Missing),
        partial: of(Return::Partial),
        places: places(along, target, usual),
    }
}

/// What an edge of the signal meets on either track.
fn met(along: &[(NetId, AlongNet)], target: &Target, edge: f64, delay: impl Fn(&Piece) -> f64) -> Option<[f64; 2]> {
    let pair = along.len() > 1;
    let met = along.iter().filter_map(|(_, along)| {
        let stretch = |p: &Piece| {
            let ohms = ohms(p, pair);
            Stretch {
                ends: [p.from, p.to],
                // Without a figure it only joins what is on both sides of it.
                delay: ohms.map_or(0., |_| delay(p)),
                ohms: ohms.unwrap_or(target.ohms),
            }
        };
        let line: Vec<Stretch> = along.pieces.iter().map(stretch).collect();
        met_by_edge(&line, target.ohms, edge)
    });
    met.reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])])
}

fn places(along: &[(NetId, AlongNet)], target: Option<&Target>, usual: Option<f64>) -> Vec<Place> {
    let pair = along.len() > 1;
    let mut out: Vec<Place> = vec![];
    for (net, along) in along {
        let wrong = along.pieces.iter().filter_map(|p| Some((fault(p, pair, target)?, p)));
        let found = stretches(&wrong.collect::<Vec<_>>()).into_iter();
        let found = found.map(|(fault, pieces)| place(fault, *net, &pieces, pair, target));
        // What is wrong with one track of a pair is mostly wrong with the other as well.
        let new = |p: &Place| !out.iter().any(|o| o.net != p.net && o.fault == p.fault && close(o, p));
        let found: Vec<Place> = found
            .filter(|p| p.fault != Fault::Apart || p.length > APART)
            .filter(new)
            .collect();
        out.extend(found);
    }
    // How much of an edge a short place sends back goes with how far off it is, times how long it is.
    let weight = |p: &Place| {
        let off = p.ohms.zip(target).map_or(1., |(z, t)| (z / t.ohms - 1.).abs());
        match p.fault {
            Fault::Missing | Fault::Apart => p.length,
            // It also radiates, however well its impedance fits.
            Fault::Partial => p.length * (off + PARTIAL),
            _ => p.length * off,
        }
    };
    if target.is_none() {
        out.extend(ends_of_range(along, usual));
    }
    let first = |p: &Place| match p.fault {
        Fault::Partial | Fault::High | Fault::Low => Fault::High,
        other => other,
    };
    out.sort_by(|a, b| first(a).cmp(&first(b)).then(weight(b).total_cmp(&weight(a))));
    out
}

fn fault(piece: &Piece, pair: bool, target: Option<&Target>) -> Option<Fault> {
    match piece.path {
        Return::Missing => return Some(Fault::Missing),
        Return::Partial => return Some(Fault::Partial),
        Return::Inside => return None,
        Return::Whole | Return::Beside | Return::AtHole => {}
    }
    if pair && piece.apart {
        return (piece.path != Return::AtHole).then_some(Fault::Apart);
    }
    let target = target?;
    match ohms(piece, pair)? / target.ohms - 1. {
        off if off > target.tolerance => Some(Fault::High),
        off if off < -target.tolerance => Some(Fault::Low),
        _ => None,
    }
}

/// Pieces that touch and have the same thing wrong with them.
fn stretches<'a>(wrong: &[(Fault, &'a Piece)]) -> Vec<(Fault, Vec<&'a Piece>)> {
    let mut at: HashMap<(Fault, LayerId, Point), Vec<usize>> = HashMap::new();
    for (i, (fault, p)) in wrong.iter().enumerate() {
        for end in [p.from, p.to] {
            at.entry((*fault, p.layer, end)).or_default().push(i);
        }
    }
    let mut seen = vec![false; wrong.len()];
    let mut out = vec![];
    for start in 0..wrong.len() {
        let mut next = vec![start];
        let mut pieces = vec![];
        while let Some(i) = next.pop() {
            if std::mem::replace(&mut seen[i], true) {
                continue;
            }
            let (fault, p) = wrong[i];
            pieces.push(p);
            next.extend([p.from, p.to].iter().flat_map(|end| &at[&(fault, p.layer, *end)]));
        }
        if !pieces.is_empty() {
            out.push((wrong[start].0, pieces));
        }
    }
    out
}

fn place(fault: Fault, net: NetId, pieces: &[&Piece], pair: bool, target: Option<&Target>) -> Place {
    let off = |p: &Piece| ohms(p, pair).zip(target).map_or(0., |(z, t)| (z / t.ohms - 1.).abs());
    let worst = pieces
        .iter()
        .max_by(|a, b| off(a).total_cmp(&off(b)).then(length(a).total_cmp(&length(b))));
    let worst = worst.unwrap_or(&pieces[0]);
    Place {
        fault,
        net,
        piece: **worst,
        length: pieces.iter().map(|p| length(p)).sum(),
        ohms: ohms(worst, pair),
        ends: pieces.iter().map(|p| [p.from, p.to]).collect(),
    }
}

fn close(a: &Place, b: &Place) -> bool {
    let near = |p: Point| a.ends.iter().flatten().any(|q| p.distance(*q) < SAME_PLACE);
    a.piece.layer == b.piece.layer && (near(b.at()) || b.ends.iter().flatten().any(|p| near(*p)))
}

/// Without a target nothing is too high or too low, but where it is highest and lowest is still worth a look.
fn ends_of_range(along: &[(NetId, AlongNet)], usual: Option<f64>) -> Vec<Place> {
    let pair = along.len() > 1;
    let all = along
        .iter()
        .flat_map(|(net, a)| a.pieces.iter().map(move |p| (*net, p)));
    let mut all: Vec<(NetId, &Piece, f64)> = all.filter_map(|(n, p)| Some((n, p, ohms(p, pair)?))).collect();
    all.sort_by(|a, b| a.2.total_cmp(&b.2));
    let (Some(low), Some(high)) = (all.first(), all.last()) else {
        return vec![];
    };
    // An end that is hardly off what most of the line has says nothing.
    let ends = [(Fault::High, high), (Fault::Low, low)].into_iter();
    let ends = ends.filter(|(_, (_, _, z))| usual.is_some_and(|usual| (z / usual - 1.).abs() > 0.02));
    ends.map(|(fault, (net, p, _))| place(fault, *net, &[p], pair, None))
        .collect()
}
