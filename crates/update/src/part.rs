//! What becomes of one part.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use ecad_check::parity::{Change, Difference, Mark, Part, PartPin, can_join};
use ecad_edit::{PadUpdate, PartUpdate};
use ecad_model::{Board, Footprint, LibraryFootprint, LibraryFootprints, NetId, PinKind};

use crate::nets::NetNumbers;

/// A new part with all that the schematic says of it. `None` when its footprint was not found.
pub(crate) fn new_part(
    part: &Part,
    board: &Board,
    footprints: &LibraryFootprints,
    nets: &mut NetNumbers,
) -> Option<PartUpdate> {
    let (name, footprint) = found(&part.footprint, footprints)?;
    let own = [
        ("Reference", &*part.reference),
        ("Value", &part.value),
        ("Sheetname", &part.sheet),
        ("Sheetfile", &part.sheet_file),
    ];
    let others = part.fields.iter().map(|(name, value)| (&**name, &**value));
    let fields = own
        .into_iter()
        .chain(others)
        .map(|(name, value)| (name.into(), value.into()));
    Some(PartUpdate {
        link: part.links.first().map(|l| l.as_str().into()),
        fields: fields.collect(),
        do_not_fit: Some(part.do_not_fit),
        not_in_bom: Some(part.not_in_bom),
        not_in_positions: Some(part.not_in_positions),
        pads: new_pads(part, &footprint, None, board, nets),
        footprint: Some((name, footprint)),
    })
}

/// The accepted changes of one part on the board, and the nets that pads of the footprint it has now go to.
pub(crate) fn changed_part(
    accepted: &[&Difference],
    old: &Footprint,
    board: &Board,
    footprints: &LibraryFootprints,
    nets: &mut NetNumbers,
) -> (PartUpdate, Vec<(usize, NetId)>) {
    let mut to = PartUpdate::default();
    for difference in accepted {
        match &difference.change {
            Change::Rename(name) => to.fields.push(("Reference".into(), name.as_str().into())),
            Change::SetValue(value) => to.fields.push(("Value".into(), value.as_str().into())),
            Change::SetField { name, value } => to.fields.push((name.as_str().into(), value.as_str().into())),
            Change::Link(link) => to.link = Some(link.as_str().into()),
            Change::SetMark(Mark::DoNotFit, on) => to.do_not_fit = Some(*on),
            Change::SetMark(Mark::NotInBom, on) => to.not_in_bom = Some(*on),
            Change::SetMark(Mark::NotInPositions, on) => to.not_in_positions = Some(*on),
            Change::Replace(name) => to.footprint = found(name, footprints),
            Change::MoveToNet { .. }
            | Change::Add
            | Change::Remove
            | Change::RemoveRepeated(_)
            | Change::MissingPad { .. }
            | Change::OddFootprint(_) => {}
        }
    }
    let Some(part) = accepted.iter().find_map(|d| d.part.as_deref()) else {
        return (to, vec![]);
    };
    let moves = moved_pads(accepted, part, old, board, nets);
    let moved = moves.iter().map(|m| (m.pad, m.net)).collect();
    to.pads = match &to.footprint {
        Some((_, new)) => new_pads(part, new, Some((old, &moves)), board, nets),
        None => moves,
    };
    (to, moved)
}

fn found(name: &str, footprints: &LibraryFootprints) -> Option<(Arc<str>, Arc<LibraryFootprint>)> {
    let (name, footprint) = footprints.by_name.get_key_value(name)?;
    Some((name.clone(), footprint.as_ref().ok()?.clone()))
}

/// The pads that go to another net, with the footprint as it is.
fn moved_pads(
    accepted: &[&Difference],
    part: &Part,
    old: &Footprint,
    board: &Board,
    nets: &mut NetNumbers,
) -> Vec<PadUpdate> {
    let moves: Vec<(usize, bool)> = accepted
        .iter()
        .filter_map(|d| match &d.change {
            Change::MoveToNet { pad, net } => Some((*pad, net.is_some())),
            _ => None,
        })
        .collect();
    let stays = |at: &usize| !moves.iter().any(|(pad, _)| pad == at);
    let staying = old.pads.iter().enumerate().filter(|(at, _)| stays(at));
    let mut taken = staying.map(|(_, pad)| name_of(pad.net, board)).collect();
    let pins = pins_of(part);
    let moves = moves.into_iter().filter_map(|(pad, is_joined)| {
        let pin = pins.get(&*old.pads.get(pad)?.number).copied();
        let pin = pin.filter(|_| is_joined);
        Some(joined(pad, pin, &mut taken, board, nets))
    });
    moves.collect()
}

/// Every pad of a new footprint. Where it takes the place of another, a pad keeps the net that the pad with its number
/// had, unless that is one of the moves.
fn new_pads(
    part: &Part,
    new: &LibraryFootprint,
    old: Option<(&Footprint, &[PadUpdate])>,
    board: &Board,
    nets: &mut NetNumbers,
) -> Vec<PadUpdate> {
    let mut before: HashMap<&str, VecDeque<NetId>> = HashMap::new();
    if let Some((old, moves)) = old {
        for (at, pad) in old.pads.iter().enumerate().filter(|(_, pad)| can_join(pad, board)) {
            let net = moves.iter().find(|m| m.pad == at).map_or(pad.net, |m| m.net);
            before.entry(&pad.number).or_default().push_back(net);
        }
    }
    let kept = before.values().flatten();
    let mut taken = kept.map(|&net| name_of(net, board)).collect();
    let pins = pins_of(part);
    let mut pads = vec![];
    for (at, pad) in new.footprint.pads.iter().enumerate() {
        let pin = pins.get(&*pad.number).copied();
        let pin_or_none = pin.filter(|_| can_join(pad, board));
        let kept = before.get_mut(&*pad.number).filter(|_| can_join(pad, board));
        // More pads with a number than before share its net, but not that of a pin that joins nothing.
        let kept = kept.and_then(|nets| match nets.len() {
            1 if pin.is_none_or(|p| !p.no_connect) => nets.front().copied(),
            _ => nets.pop_front(),
        });
        let mut update = match kept {
            Some(net) => PadUpdate {
                pad: at,
                net,
                ..Default::default()
            },
            None => joined(at, pin_or_none, &mut taken, board, nets),
        };
        update.function = pin.map(|p| p.function.as_str().into());
        update.pin_type = pin.map(pin_type).unwrap_or_default();
        pads.push(update);
    }
    pads
}

/// A pad on the net of its pin, or on none.
fn joined(
    pad: usize,
    pin: Option<&PartPin>,
    taken: &mut HashSet<Arc<str>>,
    board: &Board,
    nets: &mut NetNumbers,
) -> PadUpdate {
    let Some(pin) = pin else {
        return PadUpdate {
            pad,
            ..Default::default()
        };
    };
    let name = nets.name_for(pin, taken);
    PadUpdate {
        pad,
        net: nets.number(&name, board),
        function: Some(pin.function.as_str().into()),
        pin_type: pin_type(pin),
    }
}

fn pins_of(part: &Part) -> HashMap<&str, &PartPin> {
    part.pins.iter().map(|pin| (&*pin.number, pin)).collect()
}

fn name_of(net: NetId, board: &Board) -> Arc<str> {
    board
        .nets
        .get(net.0 as usize)
        .map(|n| n.name.clone())
        .unwrap_or_default()
}

/// The kind of a pin as KiCad writes it on the board.
fn pin_type(pin: &PartPin) -> Arc<str> {
    let kind = match pin.kind {
        PinKind::Input => "input",
        PinKind::Output => "output",
        PinKind::Bidirectional => "bidirectional",
        PinKind::TriState => "tri_state",
        PinKind::Passive => "passive",
        PinKind::Free => "free",
        PinKind::Unspecified => "unspecified",
        PinKind::PowerIn => "power_in",
        PinKind::PowerOut => "power_out",
        PinKind::OpenCollector => "open_collector",
        PinKind::OpenEmitter => "open_emitter",
        PinKind::NoConnect => return "no_connect".into(),
    };
    if pin.no_connect {
        format!("{kind}+no_connect").into()
    } else {
        kind.into()
    }
}
