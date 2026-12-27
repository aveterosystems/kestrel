//! Short wires that join two names of one net, for a net with more names than its first one. Every part then goes by
//! the first name, and the others are still on the sheet.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::circuit::{Circuit, Piece};
use crate::patch::Patch;
use crate::plain::best_way;
use crate::squares::{Area, Cell, STEP, Way};
use crate::symbols::{Flag, Mark, Says};

/// How long the wire is between two names that stand at its ends.
const SHORT: i32 = 4;
/// The rows between one wire and the next.
const APART: i32 = 2;

/// One wire below another for each section of the sheet that has such a net.
pub(crate) fn patches(circuit: &Circuit) -> BTreeMap<usize, Patch> {
    let mut all: BTreeMap<usize, Patch> = BTreeMap::new();
    for (net, one) in circuit
        .nets
        .iter()
        .enumerate()
        .filter(|(_, net)| !net.others.is_empty())
    {
        let on = |piece: &&Piece| piece.pins.iter().any(|pin| pin.net == Some(net));
        let whole = all
            .entry(circuit.pieces.iter().find(on).map_or(0, |piece| piece.section))
            .or_default();
        for other in 0..one.others.len() {
            let tie = tie(circuit, net, other);
            let by = if whole.wires.is_empty() {
                Cell::default()
            } else {
                Cell::new(0, whole.area().max.y + APART + 1 - tie.area().min.y)
            };
            whole.add(tie.moved(by));
        }
    }
    all
}

fn tie(circuit: &Circuit, net: usize, other: usize) -> Patch {
    let one = &circuit.nets[net];
    let mut patch = Patch::default();
    let mut end = Cell::default();
    let names = [
        (&one.name, &one.flag, Says::Name, Way::Left),
        (
            &one.others[other].0,
            &one.others[other].1,
            Says::Other(other),
            Way::Right,
        ),
    ];
    for (name, flag, says, way) in names {
        let is_first = matches!(says, Says::Name);
        let way = if flag.is_on_its_wire() {
            Way::Right
        } else {
            best_way(flag, way)
        };
        let rooms = flag.rooms(name, end.point(), way);
        patch.solid.extend(rooms.iter().copied().map(Area::under));
        patch.marks.push(Mark {
            net,
            at: end.point(),
            way,
            says,
        });
        if flag.is_on_its_wire() {
            let long = rooms.iter().map(|room| room.max.x - end.point().x).max().unwrap_or(0);
            end.x += (long / STEP) as i32 + 2;
        } else if is_first {
            end.x += SHORT;
        }
    }
    patch.wires.push(vec![Cell::default(), end]);
    patch
}

/// What a mark on the sheet shows.
pub(crate) fn shown<'a>(circuit: &'a Circuit, mark: &Mark) -> (&'a Arc<str>, &'a Flag) {
    let net = &circuit.nets[mark.net];
    match mark.says {
        Says::Name => (&net.name, &net.flag),
        Says::NameOnLabel => (&net.name, &crate::symbols::SUPPLY_LABEL),
        Says::Other(n) => (&net.others[n].0, &net.others[n].1),
    }
}
