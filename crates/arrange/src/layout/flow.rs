//! What feeds what among the pieces of a drawing, and with that their order from left to right.
//!
//! The order is a layered one after K. Sugiyama, S. Tagawa and M. Toda, "Methods for visual understanding of
//! hierarchical system structures" (IEEE Transactions on Systems, Man, and Cybernetics 11, 1981). Where things feed
//! each other in a circle, it is cut after P. Eades, X. Lin and W. F. Smyth, "A fast and effective heuristic for the
//! feedback arc set problem" (Information Processing Letters 47, 1993). What counts as feeding is our own choice.

use ecad_model::PinKind;

use crate::circuit::{Circuit, NetKind, Piece};
use crate::patch::Patch;

/// One patch that feeds another, by their places, and how much that says.
#[derive(Clone, Copy, Debug)]
pub(super) struct Link {
    pub from: usize,
    pub to: usize,
    pub weight: f64,
}

/// A supply says more about the order than a signal does, and a signal between equals says least.
const SUPPLY: f64 = 3.0;
const SIGNAL: f64 = 1.0;
const BETWEEN_EQUALS: f64 = 0.5;

/// Every net that two patches or more share, from the one that it begins in to each of the others.
pub(super) fn links(circuit: &Circuit, patches: &[Patch]) -> Vec<Link> {
    let mut links = Vec::new();
    for (net, _) in circuit
        .nets
        .iter()
        .enumerate()
        .filter(|(_, net)| net.kind != NetKind::Ground)
    {
        let drives = patches.iter().enumerate().filter_map(|(n, patch)| {
            let pieces: Vec<&Piece> = patch.symbols.iter().map(|s| &circuit.pieces[s.piece]).collect();
            Some((n, drives(&pieces, net)?))
        });
        let drives: Vec<(usize, i32)> = drives.collect();
        let is_supply = circuit.is_supply(net);
        let from = if is_supply {
            let origin = circuit.origins.of[net].filter(|_| circuit.origins.known.contains(&net));
            patches
                .iter()
                .position(|patch| patch.symbols.iter().any(|s| Some(s.piece) == origin))
        } else {
            let most = drives.iter().max_by_key(|(n, drive)| (*drive, std::cmp::Reverse(*n)));
            most.map(|most| most.0)
        };
        let Some(from) = from else { continue };
        let most = drives.iter().find(|one| one.0 == from).map_or(0, |one| one.1);
        links.extend(drives.iter().filter(|other| other.0 != from).map(|&(to, drive)| Link {
            from,
            to,
            weight: match () {
                () if is_supply => SUPPLY,
                () if drive < most => SIGNAL,
                () => BETWEEN_EQUALS,
            },
        }));
    }
    links
}

/// The pins of some parts on a net, without those of KiCad's own symbols.
fn pins_on<'a>(pieces: &[&'a Piece], net: usize) -> impl Iterator<Item = (&'a Piece, PinKind)> {
    let real = pieces.iter().filter(|piece| !piece.is_sign()).copied();
    let pins = real.flat_map(|piece| std::iter::zip(&piece.pins, piece.pin_defs()).map(move |pin| (piece, pin)));
    pins.filter(move |(_, pin)| pin.0.net == Some(net))
        .map(|(piece, pin)| (piece, pin.1.kind))
}

/// How far a signal comes from some parts: from an output, from anything that may be one, or from a connector, which
/// mostly passes on. `None` if they aren't on it at all.
fn drives(pieces: &[&Piece], net: usize) -> Option<i32> {
    let drive = |(piece, kind): (&Piece, PinKind)| match kind {
        PinKind::Output | PinKind::PowerOut | PinKind::OpenCollector | PinKind::OpenEmitter => 4,
        PinKind::Bidirectional | PinKind::TriState => 3,
        PinKind::Input => 0,
        _ if piece.is_connector() => 1,
        _ => 2,
    };
    pins_on(pieces, net).map(drive).max()
}

/// The column of each of `count` things, so that as much as possible leads from left to right. What has no links
/// comes last.
pub(super) fn ranks(count: usize, links: &[Link]) -> Vec<usize> {
    let order = untangled(count, links);
    let place = |n: usize| order.iter().position(|&other| other == n);
    let mut ranks = vec![0; count];
    for &n in &order {
        let feeding = links.iter().filter(|link| link.to == n && place(link.from) < place(n));
        ranks[n] = feeding.map(|link| ranks[link.from] + 1).max().unwrap_or(0);
    }
    let last = ranks.iter().copied().max().unwrap_or(0);
    for (n, rank) in ranks.iter_mut().enumerate() {
        if !links.iter().any(|link| link.from == n || link.to == n) {
            *rank = last;
        }
    }
    ranks
}

/// An order in which little leads back: ends go last and beginnings first, and when there is neither, the one that
/// gives the most more than it takes.
fn untangled(count: usize, links: &[Link]) -> Vec<usize> {
    let mut left: Vec<usize> = (0..count).collect();
    let (mut first, mut last) = (Vec::new(), Vec::new());
    while !left.is_empty() {
        let sum = |n: usize, is_from: bool| -> f64 {
            let here = links
                .iter()
                .filter(|link| left.contains(&link.from) && left.contains(&link.to));
            let own = here.filter(|link| if is_from { link.from == n } else { link.to == n });
            own.map(|link| link.weight).sum()
        };
        let end = left.iter().rposition(|&n| sum(n, true) == 0.0 && sum(n, false) > 0.0);
        if let Some(end) = end {
            last.push(left.remove(end));
            continue;
        }
        let more = |n: usize| sum(n, true) - sum(n, false);
        let start = left.iter().position(|&n| sum(n, false) == 0.0);
        let start = start.or_else(|| {
            (0..left.len())
                .rev()
                .max_by(|&a, &b| more(left[a]).total_cmp(&more(left[b])))
        });
        first.push(left.remove(start.unwrap_or(0)));
    }
    first.extend(last.into_iter().rev());
    first
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(from: usize, to: usize, weight: f64) -> Link {
        Link { from, to, weight }
    }

    #[test]
    fn what_feeds_stands_before_what_it_feeds() {
        // A supply (2) feeds a controller (0) and a driver (1), and the driver answers the controller with less.
        let links = [link(2, 0, 3.0), link(2, 1, 3.0), link(0, 1, 4.0), link(1, 0, 1.0)];
        assert_eq!(ranks(4, &links), [1, 2, 0, 2]);
    }

    #[test]
    fn nothing_is_lost_in_a_circle() {
        let links = [link(0, 1, 1.0), link(1, 2, 1.0), link(2, 0, 1.0)];
        let mut order = untangled(3, &links);
        order.sort_unstable();
        assert_eq!(order, [0, 1, 2]);
        assert_eq!(ranks(3, &links).iter().max(), Some(&2));
    }
}
