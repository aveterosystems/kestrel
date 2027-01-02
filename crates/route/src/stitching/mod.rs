//! Stitching and shielding with vias: a grid of vias of one net over a copper area or a drawn shape, and a row of
//! them either side of tracks. Each via is placed as a via alone would be, so every rule is kept, none comes nearer
//! another than its hole allows, and each stands in filled copper of its net on two layers at least.
//!
//! - `area`: the grid of places inside an area or a shape
//! - `rows`: the places either side of tracks
//! - `pads`: a via beside each pad with an area on another layer, and a grid of them under chips
//! - `placing`: placing a via at each place that has room

mod area;
mod pads;
mod placing;
mod rows;

use std::fmt;
use std::sync::Arc;

use ecad_edit::{Command, Item, Laying};
use ecad_model::{NetId, Nm, Via};

use crate::world::World;
pub use pads::{PadVias, pad_vias, vias_under_chips};

/// What vias to place, and how far apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViaRows {
    /// `None` takes the net of the area or shape. Shielding always needs one.
    pub net: Option<NetId>,
    /// From the middle of one via to the next.
    pub pitch: Nm,
    /// Size and hole. `None` takes what the rules prefer.
    pub size: Option<(Nm, Nm)>,
}

/// The vias that fit, and the step that places them, if any fit.
#[derive(Clone, Debug)]
pub struct Stitched {
    pub vias: Vec<Via>,
    pub command: Option<Command>,
}

/// Why nothing can be stitched or shielded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoStitch {
    /// What was chosen is not a copper area or a closed shape.
    NotAnArea,
    /// The area has no copper yet.
    NotFilled,
    NoNet,
    /// No track was chosen.
    NoTracks,
}

impl fmt::Display for NoStitch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotAnArea => "Choose a copper area or a closed shape.",
            Self::NotFilled => "Fill the area first.",
            Self::NoNet => "Choose a net for the vias.",
            Self::NoTracks => "Choose the tracks to shield.",
        })
    }
}

impl std::error::Error for NoStitch {}

/// Vias on a grid over a copper area, where it is filled on all its layers, or inside a closed drawn shape.
pub fn stitch_vias(world: &Arc<World>, chosen: Item, options: &ViaRows) -> Result<Stitched, NoStitch> {
    let (places, net) = area::places(world, chosen, options)?;
    Ok(placing::place_all(world, places, net, options.size, Laying::Stitch))
}

/// Vias in a row either side of the chosen tracks, a clearance away from their edges. Between two chosen tracks
/// close together, as the halves of a pair, there are none.
pub fn shield_tracks(world: &Arc<World>, chosen: &[Item], options: &ViaRows) -> Result<Stitched, NoStitch> {
    let net = options.net.ok_or(NoStitch::NoNet)?;
    let places = rows::places(world, chosen, net, options)?;
    Ok(placing::place_all(world, places, net, options.size, Laying::Shield))
}
