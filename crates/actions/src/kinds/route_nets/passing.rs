//! Which nets pass their protection before they go on.

use ecad_model::{Board, NetId, Schematic};
use ecad_needs::{Ask, Kind, Need, PinName, judge, part_with};
use ecad_route::Passing;
use ecad_rules::ItemId;

use crate::needs::{is_missed, needs_of};

/// The lines that come in at a connector and whose protector lies on the way. Where it lies further away than what it
/// protects, tracks can't mend that.
pub(super) fn passing(board: &Board, schematic: &Schematic) -> Vec<Passing> {
    let mut needs = needs_of(board, schematic);
    needs.retain(|need| need.kind == Kind::Protection && matches!(need.ask, Ask::Order { .. }));
    let judged = judge(board, &needs);
    let in_order = needs.iter().zip(&judged).filter(|(_, judged)| !is_missed(judged));
    in_order.filter_map(|(need, _)| passed(board, need)).collect()
}

fn passed(board: &Board, need: &Need) -> Option<Passing> {
    let Ask::Order { pads } = &need.ask else { return None };
    let [from, through, ..] = &pads[..] else { return None };
    let ((from, came), (through, net)) = (pin(board, from)?, pin(board, through)?);
    // A fuse or a resistor may be between the connector and the net.
    let leads_in = |part: usize| match came == net {
        true => part == from,
        false => part != through && board.footprints[part].pads.iter().any(|pad| pad.net == came),
    };
    let parts = 0..board.footprints.len();
    let found = Passing {
        net,
        from: parts
            .filter(|&part| leads_in(part))
            .flat_map(|part| on_net(board, part, net))
            .collect(),
        through: on_net(board, through, net).collect(),
    };
    (!found.from.is_empty()).then_some(found)
}

fn pin(board: &Board, name: &PinName) -> Option<(usize, NetId)> {
    let part = part_with(board, &name.part)?;
    let pad = board.footprints[part]
        .pads
        .iter()
        .find(|pad| pad.number == name.number)?;
    Some((part, pad.net))
}

fn on_net(board: &Board, part: usize, net: NetId) -> impl Iterator<Item = ItemId> {
    let pads = board.footprints[part].pads.iter().enumerate();
    let own = pads.filter(move |(_, pad)| pad.net == net);
    own.map(move |(pad, _)| ItemId::Pad(part as u32, pad as u32))
}
