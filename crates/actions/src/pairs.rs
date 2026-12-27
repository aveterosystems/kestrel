//! What is said of a differential pair once it is laid: how long each half is from one part to the other, and the
//! impedance the two have where they run together.

use ecad_connect::{Connectivity, ItemId};
use ecad_model::{Board, NetId, Nm};
use ecad_sim::{
    Control,
    impedance::{Follower, Stackup},
};

use crate::words::trimmed;

/// Both halves from one part to another, the furthest apart that both lead to.
#[derive(Clone, Debug, PartialEq)]
pub struct Halves {
    /// The places of the parts on the board.
    pub parts: [usize; 2],
    pub lengths: [Nm; 2],
}

/// The impedance between the halves of a pair, in ohms, over the tracks where they run together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impedance {
    pub least: f64,
    pub most: f64,
    /// Half of the length has more, and half less.
    pub usual: f64,
    /// How much of the length of the first half runs beside the other, from 0 to 1.
    pub together: f64,
}

impl Halves {
    /// Measures the halves. `None` where no two parts have both on them, joined by tracks. What branches off on the way,
    /// such as the second row of a USB-C connector, doesn't count, as it does in the length of a whole net.
    pub fn of(board: &Board, joined: &Connectivity, nets: [NetId; 2]) -> Option<Self> {
        let pads = |part: usize, net: NetId| {
            let pads = board.footprints[part].pads.iter().enumerate();
            let on = pads.filter(move |(_, pad)| pad.net == net);
            on.map(move |(pad, _)| ItemId::Pad { footprint: part, pad })
        };
        let has_both = |part: &usize| nets.iter().all(|&net| pads(*part, net).next().is_some());
        let parts: Vec<usize> = (0..board.footprints.len()).filter(has_both).collect();
        let way = |a: usize, b: usize, net: NetId| {
            let ways = pads(a, net).flat_map(|from| pads(b, net).map(move |to| (from, to)));
            let lengths = ways.filter_map(|(from, to)| joined.length_between(from, to));
            lengths.map(|length| length.total()).min()
        };
        let each = parts.iter().enumerate().flat_map(|(n, &a)| {
            let others = parts[n + 1..].iter();
            others.map(move |&b| [a, b])
        });
        let halves = each.filter_map(|parts @ [a, b]| {
            Some(Self {
                parts,
                lengths: [way(a, b, nets[0])?, way(a, b, nets[1])?],
            })
        });
        halves.max_by_key(|halves| halves.lengths[0] + halves.lengths[1])
    }

    pub fn difference(&self) -> Nm {
        (self.lengths[0] - self.lengths[1]).abs()
    }

    /// Such as "21.4 mm from J1 to U3, the halves 0.03 mm apart".
    pub fn said(&self, board: &Board, length: &dyn Fn(Nm) -> String) -> String {
        let [from, to] = self.parts.map(|part| board.footprints[part].reference());
        let (long, apart) = (self.lengths[0].max(self.lengths[1]), self.difference());
        format!(
            "{} from {from} to {to}, the halves {} apart in length",
            length(long),
            length(apart)
        )
    }
}

impl Impedance {
    /// Such as "90 Ω (86 to 97)".
    pub fn said(&self) -> String {
        let [least, usual, most] = [self.least, self.usual, self.most].map(|ohms| trimmed(ohms, 0));
        match least == most {
            true => format!("{usual} Ω"),
            false => format!("{usual} Ω ({least} to {most})"),
        }
    }
}

/// Solves the cross-section along the first half of a pair, with the copper that is there. An error says what the board
/// lacks for it.
pub fn impedance(board: &Board, nets: [NetId; 2]) -> Result<Impedance, String> {
    let stack = Stackup::new(board).map_err(|why| why.first().map_or(String::new(), |why| why.text.clone()))?;
    let along = Follower::new(stack).along_net(board, nets[0], Some(nets[1]), &Control::default());
    let along = along.map_err(|_| "Its impedance couldn't be worked out.".to_owned())?;
    let long = |piece: &ecad_sim::impedance::Piece| piece.from.distance(piece.to);
    let all: f64 = along.pieces.iter().map(long).sum();
    let beside = along.pieces.iter().filter(|piece| !piece.apart);
    let mut beside: Vec<(f64, f64)> = beside
        .filter_map(|piece| Some((piece.differential?, long(piece))))
        .collect();
    beside.sort_by(|a, b| a.0.total_cmp(&b.0));
    let together: f64 = beside.iter().map(|(_, long)| long).sum();
    let mut so_far = 0.0;
    let usual = beside.iter().find(|(_, long)| {
        so_far += long;
        so_far >= together / 2.0
    });
    match (beside.first(), usual, beside.last()) {
        (Some(least), Some(usual), Some(most)) => Ok(Impedance {
            least: least.0,
            most: most.0,
            usual: usual.0,
            together: together / all.max(1.0),
        }),
        _ => Err("The halves run beside each other nowhere.".to_owned()),
    }
}
