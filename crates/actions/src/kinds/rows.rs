//! Many vias at once: on a grid over an area, at places that are given, or in a row either side of tracks.

use std::{ops::RangeInclusive, sync::Arc};

use ecad_edit::{Command, History, Item};
use ecad_fill::{Control, fill};
use ecad_model::{Islands, LayerId, MM, NetId, Point, ViaKind, Zone, to_mm};
use ecad_route::{Mode, NoStitch, Stitched, ViaOptions, ViaRows, World, place_via, shield_tracks, stitch_vias};
use ecad_rules::ItemId;
use serde_json::json;

use crate::{Action, Done, Kind, Run, given::Given, words::counted};

/// The bounds of a pitch between vias, in millimetres.
const PITCHES: RangeInclusive<f64> = 0.2..=50.0;

pub(crate) const STITCH: Kind = Kind {
    name: "stitch",
    about: "Adds a grid of vias over the copper areas of a net, as a return path for signals that change layers. Do \
            it after routing. With at_mm it places single vias, which join areas on different layers without a track.",
    takes: || {
        json!({
            "net": { "type": "string" },
            "pitch_mm": { "type": "number", "description": "Default 5." },
            "at_mm": { "type": "array", "description": "[x, y] of each via, instead of a grid." },
        })
    },
    needs: &["net"],
    verbs: ("Stitching", "Stitched", "Couldn't stitch"),
    object: "copper areas",
    needs_board: true,
    read: read_stitch,
};

pub(crate) const SHIELD: Kind = Kind {
    name: "shield",
    about: "Adds a row of vias on both sides of the tracks of nets, for lines at radio frequencies. The vias need \
            copper of their net round them on two layers.",
    takes: || {
        json!({
            "nets": { "type": "array", "items": { "type": "string" } },
            "with": { "type": "string", "description": "Such as GND." },
            "pitch_mm": { "type": "number", "description": "Default 1." },
        })
    },
    needs: &["nets", "with"],
    verbs: ("Shielding", "Shielded", "Couldn't shield"),
    object: "tracks",
    needs_board: true,
    read: read_shield,
};

fn read_stitch(given: &Given) -> Result<Action, String> {
    let net = given.net("net")?;
    if let (Some(net), false) = (net, given.given["at_mm"].is_null()) {
        let at = given.places("at_mm")?;
        return Ok(Action::PlaceVias { net, at });
    }
    let zones = given.board.zones.iter().zip(0..);
    let areas = zones.filter(|(zone, _)| zone.keepout.is_none() && Some(zone.net) == net);
    let areas: Vec<Item> = areas.map(|(_, n)| Item::Zone(n)).collect();
    if areas.is_empty() {
        return Err("That net has no copper area. Add one with add_area.".into());
    }
    let pitch = given.length("pitch_mm", 5 * MM, PITCHES)?;
    Ok(Action::Stitch {
        areas,
        rows: ViaRows { net, pitch, size: None },
    })
}

fn read_shield(given: &Given) -> Result<Action, String> {
    let nets = given.nets("nets")?;
    let tracks = given.board.tracks.iter().zip(0..);
    let tracks = tracks.filter(|(track, _)| nets.contains(&track.net));
    Ok(Action::Shield {
        tracks: tracks.map(|(_, n)| Item::Track(n)).collect(),
        rows: ViaRows {
            net: given.net("with")?,
            pitch: given.length("pitch_mm", MM, PITCHES)?,
            size: None,
        },
    })
}

pub(crate) fn stitch(areas: &[Item], rows: &ViaRows, run: &Run) -> Result<Done, String> {
    let mut world = with_islands(run)?;
    // Areas of one net can lie over each other, and then the vias of the first are in the way of the next.
    let mut history = History::new(world.board().clone());
    let mut done = Vec::new();
    for (n, area) in areas.iter().enumerate() {
        if n > 0 {
            world = Arc::new(World::new(Arc::new(world.rules().after(history.board()))));
        }
        let placed = match stitch_vias(&world, *area, rows) {
            Ok(placed) => placed,
            Err(NoStitch::NotFilled) if areas.len() > 1 => continue,
            Err(why) => return Err(why.to_string()),
        };
        if let Some(command) = &placed.command {
            history.apply(command).map_err(|why| why.to_string())?;
        }
        done.push(placed);
    }
    placed(done)
}

/// Single vias, each kept clear of those before it.
pub(crate) fn place_vias(net: NetId, at: &[Point], run: &Run) -> Result<Done, String> {
    let options = ViaOptions {
        net: Some(net),
        kind: ViaKind::Through,
        span: (LayerId(0), LayerId(0)),
        size: None,
        mode: Mode::Stop,
        reach: 0,
    };
    let mut world = run.world.clone();
    let (mut commands, mut left) = (Vec::new(), Vec::new());
    for &at in at {
        match place_via(&world, at, &options) {
            Ok(placed) => {
                let command = placed.command();
                let after = command.on(world.board()).map_err(|why| why.to_string())?.board;
                world = Arc::new(World::new(Arc::new(world.rules().after(&after))));
                commands.push(command);
            }
            Err(why) => left.push(format!("At {}, {} mm: {why}", to_mm(at.x), to_mm(at.y))),
        }
    }
    if commands.is_empty() {
        return Err(format!("No vias placed. {}", left.join(" ")));
    }
    let said = format!("Placed {}.", counted(commands.len(), "via"));
    Ok(Done {
        left,
        ..Done::new(commands, said)
    })
}

/// The board with the copper that an area has only once a via joins it, as the vias are what is to join it.
pub(crate) fn with_islands(run: &Run) -> Result<Arc<World>, String> {
    let mut board = run.world.board().clone();
    let is_bare = |zone: &Zone| {
        zone.keepout.is_none()
            && zone
                .layers
                .iter()
                .any(|on| !zone.fills.iter().any(|fill| fill.layer == on))
    };
    let bare: Vec<usize> = (0..board.zones.len()).filter(|n| is_bare(&board.zones[*n])).collect();
    if bare.is_empty() {
        return Ok(run.world.clone());
    }
    for n in &bare {
        Arc::make_mut(&mut Arc::make_mut(&mut board.zones)[*n]).pour.islands = Islands::Keep;
    }
    let control = Control {
        stop: run.watch.stop,
        progress: None,
    };
    let filled = fill(run.world.rules().after(&board), &control).ok_or("Stopped. Nothing was changed.")?;
    let bare: Vec<ItemId> = bare.into_iter().map(|n| ItemId::Zone(n as u32)).collect();
    filled.put_into(&mut board, &bare);
    Ok(Arc::new(World::new(Arc::new(filled.rules().after(&board)))))
}

pub(crate) fn shield(tracks: &[Item], rows: &ViaRows, run: &Run) -> Result<Done, String> {
    let done = shield_tracks(run.world, tracks, rows).map_err(|why| why.to_string())?;
    placed(vec![done])
}

fn placed(done: Vec<Stitched>) -> Result<Done, String> {
    let vias = done.iter().map(|placed| placed.vias.len()).sum();
    if vias == 0 {
        return Err("No vias fit. Each needs clearance, and copper of its net on two layers.".into());
    }
    let commands: Vec<Command> = done.into_iter().filter_map(|placed| placed.command).collect();
    Ok(Done::new(commands, format!("Placed {}.", counted(vias, "via"))))
}
