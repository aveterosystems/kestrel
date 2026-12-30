//! A via for each pad whose net has a copper area on another layer, and a grid of them in the pads under chips.

use ecad_edit::{Command, Laying, New};
use ecad_model::{Footprint, NetId, PadJoin, Zone};
use ecad_route::{Laid, World, pad_vias, vias_under_chips};
use ecad_rules::{Reason, is_under_part, shape};
use serde_json::json;

use crate::{
    Action, Done, Kind, Place, Run,
    kinds::{rows::with_islands, spokes},
    words::{counted, listed},
};

pub(crate) const KIND: Kind = Kind {
    name: "add_pad_vias",
    about: "Gives each surface-mount pad a via beside it to the area of its net on another layer, and a pad \
            under a chip a grid of vias for its heat, which mends \"No thermal vias in exposed pad\". Pads with \
            a via within 1 mm are left. Do it once tracks and areas are there.",
    takes: || {
        json!({ "nets": { "type": "array", "items": { "type": "string" },
            "description": "Default all with an area on another layer than the pad." } })
    },
    needs: &[],
    verbs: ("Adding", "Added", "Couldn't add"),
    object: "vias at pads",
    needs_board: true,
    read: |given| {
        Ok(Action::AddPadVias {
            nets: given.nets("nets")?,
        })
    },
};

/// How many pads without room are named in what is said.
const NAMED: usize = 5;
const STOPPED: &str = "Stopped. Nothing was changed.";

pub(crate) fn run(nets: &[NetId], run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let spoked = spoked_under_chips(run.world, nets);
    let solid = Command::JoinPads(spoked.clone(), Some(PadJoin::Solid));
    let joined = solid.on(board).map_err(|why| why.to_string())?.board;
    let filled = run.world.filled(&joined, run.watch.stop).ok_or(STOPPED)?;
    let run = &Run { world: &filled, ..*run };
    let world = with_islands(run)?;
    let done = pad_vias(&world, nets);
    let name = |&(part, pad): &(u32, u32)| {
        let part = board.footprints.get(part as usize)?;
        let pad = part.pads.get(pad as usize)?;
        Some((
            format!("{}.{}", part.reference(), pad.number),
            shape::pad_centre(pad, &part.place),
        ))
    };
    let no_room: Vec<(String, _)> = done.no_room.iter().filter_map(name).collect();
    let places: Vec<Place> = no_room
        .iter()
        .map(|(pad, at)| Place::new(format!("{pad}: no room for a via"), *at, None))
        .collect();
    let mut said = match (done.laid.vias.len(), places.is_empty()) {
        (0, true) if !spoked.is_empty() => String::new(),
        (0, true) => "Every pad with an area on another layer has a via of its own.".to_owned(),
        (0, false) => "No vias added.".to_owned(),
        (vias, _) => format!("Added {} at {}", counted(vias, "via"), counted(done.given.len(), "pad")),
    };
    if done.under > 0 {
        said += &format!(", {} of them under chips", done.under);
    }
    if !done.laid.vias.is_empty() {
        said += ".";
    }
    if !spoked.is_empty() {
        said += &format!(
            " Areas join {} solid now.",
            listed(spokes::pad_names(board, &spoked).iter(), NAMED)
        );
    }
    if !places.is_empty() {
        said += &format!(" No room at {}.", listed(no_room.iter().map(|(pad, _)| pad), NAMED));
    }
    // On a full board there are hundreds, and a line for each says no more.
    let all: Vec<&str> = no_room.iter().map(|(pad, _)| pad.as_str()).collect();
    let left = match all.len() {
        0..=NAMED => Vec::new(),
        _ => vec![format!("No room for a via at {}", all.join(", "))],
    };
    let said = said.trim_start().to_owned();
    let solid = (!spoked.is_empty()).then_some(solid);
    if done.laid.vias.is_empty() {
        return Ok(Done {
            left,
            places,
            ..Done::new(solid, said)
        });
    }
    // The new vias may have taken the place of spokes.
    let (tracks, vias) = spokes::after(&done.laid, board.zones.len(), run)
        .ok_or(STOPPED)?
        .since(board);
    let command = laying(Laid { tracks, vias });
    Ok(Done {
        left,
        places,
        ..Done::new(solid.into_iter().chain([command]), said)
    })
}

/// The grids under chips alone, for before the board is routed: afterwards tracks are in their way.
pub(super) fn under_chips(run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let spoked = spoked_under_chips(run.world, &[]);
    let has_spokes = !spoked.is_empty();
    let solid = Command::JoinPads(spoked, Some(PadJoin::Solid));
    let joined = solid.on(board).map_err(|why| why.to_string())?.board;
    let world = run.world.filled(&joined, run.watch.stop).ok_or(STOPPED)?;
    let done = vias_under_chips(&with_islands(&Run { world: &world, ..*run })?);
    if done.laid.vias.is_empty() {
        return Err("No chip has a pad under it with an area on another layer.".into());
    }
    let vias = counted(done.laid.vias.len(), "via");
    let commands = has_spokes.then_some(solid).into_iter().chain([laying(done.laid)]);
    Ok(Done::new(commands, format!("Added {vias} under chips.")))
}

fn laying(laid: Laid) -> Command {
    let tracks = laid.tracks.into_iter().map(New::Track);
    Command::Route {
        what: Laying::PadVias,
        remove: Vec::new(),
        add: tracks.chain(laid.vias.into_iter().map(New::Via)).collect(),
    }
}

/// The pads under chips, with the holes in them, that an area of their net joins with spokes. Those hold the heat back,
/// so Texas Instruments advises against them there, in *PowerPAD Thermally Enhanced Package* (SLMA002), section 4. Where
/// a rule or the pad itself asks for them they stay.
fn spoked_under_chips(world: &World, nets: &[NetId]) -> Vec<(u32, u32)> {
    let board = world.board();
    let is_spoked = |part: &Footprint, n: usize| {
        let pad = &part.pads[n];
        let joins = |zone: &Zone, layer| {
            matches!(
                world.rules().join(part, pad, zone, layer),
                (PadJoin::Spokes, Reason::Zone | Reason::Footprint)
            )
        };
        let own = board
            .zones
            .iter()
            .filter(|zone| zone.net == pad.net && zone.keepout.is_none() && !zone.teardrop);
        own.into_iter().any(|zone| {
            pad.layers
                .iter()
                .any(|layer| zone.layers.contains(layer) && joins(zone, layer))
        })
    };
    let mut spoked = Vec::new();
    for (f, part) in board.footprints.iter().enumerate() {
        let under: Vec<_> = part.pads.iter().filter(|pad| is_under_part(part, pad)).collect();
        for (n, pad) in part.pads.iter().enumerate() {
            let is_wanted = pad.net != NetId::NONE && (nets.is_empty() || nets.contains(&pad.net));
            let is_of_it = under.iter().any(|one| (&one.number, one.net) == (&pad.number, pad.net));
            if is_wanted && is_of_it && is_spoked(part, n) {
                spoked.push((f as u32, n as u32));
            }
        }
    }
    spoked
}
