//! Signals that run through parts in series: nets joined by a resistor, capacitor, coil or bead with two
//! ends, as Altium's xSignals, so that a signal can be looked at and measured end to end.

use ecad_model::{Board, NetId};

/// Nets joined by parts in series, and those parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signal {
    /// In the order of their numbers.
    pub nets: Vec<NetId>,
    /// The parts in series, as places in the board's list of footprints.
    pub parts: Vec<usize>,
}

/// The letters of the references of parts that pass a signal on.
const IN_SERIES: [&str; 4] = ["R", "C", "L", "FB"];

/// Every signal of more than one net. A part that touches a net for which `stops` is true joins nothing,
/// so that pull-ups, pull-downs and decoupling stay out.
pub fn signals(board: &Board, stops: impl Fn(NetId) -> bool) -> Vec<Signal> {
    let mut leader: Vec<usize> = (0..board.nets.len()).collect();
    let mut joins = vec![];
    for (part, footprint) in board.footprints.iter().enumerate() {
        let letters = footprint
            .reference()
            .trim_end_matches(|c: char| !c.is_ascii_alphabetic());
        if !IN_SERIES.contains(&letters) {
            continue;
        }
        let mut nets: Vec<NetId> = footprint.pads.iter().map(|p| p.net).collect();
        nets.sort_unstable();
        nets.dedup();
        if let [a, b] = nets[..]
            && a != NetId::NONE
            && !stops(a)
            && !stops(b)
            && (b.0 as usize) < leader.len()
        {
            let (a, b) = (root(&mut leader, a.0 as usize), root(&mut leader, b.0 as usize));
            leader[a.max(b)] = a.min(b);
            joins.push(part);
        }
    }
    let tops: Vec<usize> = (0..leader.len()).map(|n| root(&mut leader, n)).collect();
    let mut size = vec![0; tops.len()];
    tops.iter().for_each(|&top| size[top] += 1);
    let mut out: Vec<Signal> = vec![];
    let mut at = vec![usize::MAX; tops.len()];
    for (net, &top) in tops.iter().enumerate().filter(|(_, top)| size[**top] > 1) {
        if at[top] == usize::MAX {
            at[top] = out.len();
            out.push(Signal {
                nets: vec![],
                parts: vec![],
            });
        }
        out[at[top]].nets.push(NetId(net as u32));
    }
    for part in joins {
        let net = board.footprints[part]
            .pads
            .iter()
            .map(|p| p.net.0 as usize)
            .max()
            .unwrap_or(0);
        out[at[tops[net]]].parts.push(part);
    }
    out
}

/// The first net of the group a net is in.
fn root(leader: &mut [usize], mut n: usize) -> usize {
    while leader[n] != n {
        leader[n] = leader[leader[n]];
        n = leader[n];
    }
    n
}
