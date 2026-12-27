//! Turning the corners of tracks into arcs, and giving arcs another radius.

use ecad_model::Nm;
use ecad_route::{Reshaped, round_corners};
use serde_json::{Value, json};

use crate::{Action, Done, Kind, Run, given::Given, words::counted};

pub(crate) const KIND: Kind = Kind {
    name: "round_corners",
    about: "Turns the sharp corners of the tracks of nets into arcs, where there is room. Corners at vias, pads and \
            branches stay. Use it once the nets are routed, as routing them again makes new corners.",
    takes: || {
        json!({
            "nets": { "type": "array", "items": { "type": "string" }, "description": "Net names." },
            "radius_mm": { "type": "number",
                "description": "Radius for these corners and for the arcs that are there, 0 for sharp corners. Leave \
                                out to round only sharp corners, each by the room it has." },
        })
    },
    needs: &["nets"],
    verbs: ("Rounding", "Rounded", "Couldn't round"),
    object: "corners",
    needs_board: true,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let nets = given.nets("nets")?;
    let radius = match given.given["radius_mm"] {
        Value::Null => None,
        _ => Some(given.length("radius_mm", 0, 0.0..=100.0)?),
    };
    let tracks = given.board.tracks.iter().zip(0..);
    let tracks = tracks.filter(|(track, _)| nets.contains(&track.net)).map(|(_, n)| n);
    Ok(Action::RoundCorners {
        tracks: tracks.collect(),
        radius,
    })
}

pub(crate) fn run(tracks: &[u32], radius: Option<Nm>, run: &Run) -> Result<Done, String> {
    let reshaped = round_corners(run.world, tracks, radius);
    let said = said(&reshaped)?;
    Ok(Done::new(reshaped.command, said))
}

/// Such as "Rounded 3 corners. 1 corner had no room.", or why nothing was done.
fn said(reshaped: &Reshaped) -> Result<String, String> {
    match (reshaped.done, reshaped.without_room) {
        (0, 0) => Err("No sharp corners between these tracks.".into()),
        (0, _) => Err("No room to round these corners.".into()),
        (done, 0) => Ok(format!("Rounded {}.", counted(done, "corner"))),
        (done, left) => Ok(format!(
            "Rounded {}. {} had no room.",
            counted(done, "corner"),
            counted(left, "corner")
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_how_many_and_what_had_no_room() {
        let after = |done, without_room| {
            said(&Reshaped {
                command: None,
                done,
                without_room,
            })
        };
        assert_eq!(after(3, 0).unwrap(), "Rounded 3 corners.");
        assert_eq!(after(1, 2).unwrap(), "Rounded 1 corner. 2 corners had no room.");
        assert_eq!(after(0, 2).unwrap_err(), "No room to round these corners.");
        assert_eq!(after(0, 0).unwrap_err(), "No sharp corners between these tracks.");
    }
}
