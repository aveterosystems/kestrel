//! Whether the same copper counts as joined.

use std::collections::{BTreeSet, HashMap};

use ecad_connect::{Connectivity, ItemId as Joined};
use ecad_model::*;
use ecad_rules::ItemId;

use super::{Piece, pairs_within, pieces};

/// How far two pieces may be apart, or over each other, for the judge to have no say, in nanometres.
const DOUBT: f64 = 45.0;

/// Which piece belongs with which, as places in a list. The one that stands for a group stands for itself.
struct Groups(Vec<usize>);

impl Groups {
    fn of(&mut self, mut n: usize) -> usize {
        while self.0[n] != n {
            self.0[n] = self.0[self.0[n]];
            n = self.0[n];
        }
        n
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.of(a), self.of(b));
        self.0[a] = b;
    }
}

#[derive(Default)]
pub struct Verdict {
    pub nets: usize,
    /// Nets in more than one piece.
    pub open: usize,
    /// Nets on which copper of another net counts, or that hang on less than the judge can tell.
    pub left_out: usize,
    pub wrong: Vec<String>,
}

/// What is joined for sure among the copper of one net, and what may be.
fn joined(board: &Board, pieces: &[&Piece]) -> [Groups; 2] {
    let mut groups = [0, 1].map(|_| Groups((0..pieces.len()).collect()));
    for (a, b) in (0..pieces.len()).flat_map(|b| (0..b).map(move |a| (a, b))) {
        if is_joined_inside(board, pieces[a].id, pieces[b].id) {
            groups.iter_mut().for_each(|groups| groups.join(a, b));
        }
    }
    for (a, b) in pairs_within(pieces, 1000.0) {
        let Some(gap) = pieces[a].joint(pieces[b]) else {
            continue;
        };
        for (groups, most) in groups.iter_mut().zip([-DOUBT, DOUBT]) {
            if gap < most {
                groups.join(a, b);
            }
        }
    }
    groups
}

/// Whether two pads are joined inside their part.
fn is_joined_inside(board: &Board, a: ItemId, b: ItemId) -> bool {
    let (ItemId::Pad(f, a), ItemId::Pad(g, b)) = (a, b) else {
        return false;
    };
    let part = &board.footprints[f as usize];
    if f != g {
        return false;
    }
    let numbers = [a, b].map(|n| &part.pads[n as usize].number);
    let is_joined = part
        .joined_pads
        .iter()
        .any(|group| numbers.iter().all(|&number| group.contains(number)));
    is_joined || (part.same_numbers_join && numbers[0] == numbers[1])
}

/// In how many pieces a net is to the judge. `None` if it cannot tell for sure, or if copper of another net counts
/// as part of this one.
pub fn pieces_of(board: &Board, connected: &Connectivity, net: NetId) -> Option<usize> {
    let own: Vec<Piece> = pieces(board).into_iter().filter(|p| p.net == net).collect();
    count(board, &own, connected, net)
}

fn count(board: &Board, own: &[Piece], connected: &Connectivity, net: NetId) -> Option<usize> {
    let own: Vec<&Piece> = own.iter().filter(|piece| piece.all_layers().0 != 0).collect();
    let theirs: BTreeSet<_> = connected.clusters(net).flatten().map(in_rules).collect();
    let ours: BTreeSet<_> = own.iter().map(|piece| (piece.id, piece.part)).collect();
    let [most, least] = joined(board, &own).map(|mut groups| {
        let all: BTreeSet<usize> = (0..own.len()).map(|n| groups.of(n)).collect();
        all.len()
    });
    (theirs == ours && most == least).then_some(most)
}

/// Compares in how many pieces each net is.
pub fn judge(board: &Board) -> Verdict {
    let connected = Connectivity::new(board);
    let mut on_net: HashMap<NetId, Vec<Piece>> = HashMap::new();
    for piece in pieces(board) {
        on_net.entry(piece.net).or_default().push(piece);
    }
    let mut verdict = Verdict::default();
    for net in (1..board.nets.len()).map(|n| NetId(n as u32)) {
        verdict.nets += 1;
        let own = on_net.remove(&net).unwrap_or_default();
        let Some(ours) = count(board, &own, &connected, net) else {
            verdict.left_out += 1;
            continue;
        };
        verdict.open += usize::from(ours > 1);
        let theirs = connected.clusters(net).count();
        if theirs != ours {
            let name = &board.nets[net.0 as usize].name;
            verdict
                .wrong
                .push(format!("{name}: {theirs} pieces, and {ours} to the judge"));
        }
    }
    verdict
}

fn in_rules(id: Joined) -> (ItemId, usize) {
    match id {
        Joined::Track(n) => (ItemId::Track(n as u32), 0),
        Joined::Via(n) => (ItemId::Via(n as u32), 0),
        Joined::Shape(n) => (ItemId::Shape(n as u32), 0),
        Joined::Pad { footprint, pad } => (ItemId::Pad(footprint as u32, pad as u32), 0),
        Joined::Drawn { footprint, shape } => (ItemId::FootprintShape(footprint as u32, shape as u32), 0),
        Joined::Fill { zone, fill } => (ItemId::Zone(zone as u32), fill),
    }
}
