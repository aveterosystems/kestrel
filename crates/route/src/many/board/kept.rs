//! The areas drawn for one net in a part of the board, such as a supply or a switch node. A track of another net through
//! one cuts it, and its current then has to get by what is left.

use ecad_model::{Board, Nm, Zone};
use ecad_rules::shape::twice_area;

use crate::many::board::grid::{Grid, Place};
use crate::many::board::pours::rows;
use crate::many::board::walls::{FREE, Owner, owner};

/// How many times more a step costs inside an area of another net. The same as on a plane: a track there is the last
/// resort.
const THROUGH: f32 = 10.0;
/// An area with more than this share of the board is a plane, such as ground on an outer layer. Tracks can't keep out
/// of that.
const PLANE: f64 = 0.5;
/// A track beside an area takes some of its copper too, so its middle stays away by the clearance and about this.
const HALF_TRACK: Nm = 100_000;

/// Whether an area takes most of the board.
pub(in crate::many) fn is_plane(zone: &Zone, grid: &Grid) -> bool {
    let most = PLANE * grid.sheet() as f64 * (grid.step as f64).powi(2);
    let outline = zone.outline.first();
    outline.is_none_or(|ring| twice_area(ring).abs() / 2.0 > most)
}

#[derive(Debug, Default)]
pub(in crate::many) struct Kept {
    /// The net of the area at each place or just beside it. Empty when there is none anywhere.
    owner: Vec<Owner>,
}

impl Kept {
    pub fn new(board: &Board, grid: &Grid) -> Self {
        let mut kept = Self::default();
        for zone in board.zones.iter() {
            if is_plane(zone, grid) || zone.keepout.is_some() || zone.teardrop {
                continue;
            }
            for fill in &zone.fills {
                let Some(layer) = grid.layers.iter().position(|&layer| layer == fill.layer) else {
                    continue;
                };
                if kept.owner.is_empty() {
                    kept.owner = vec![FREE; grid.len()];
                }
                let beside = ((zone.clearance + HALF_TRACK) / grid.step) as i32;
                let corners = [
                    (-beside, -beside),
                    (beside, -beside),
                    (-beside, beside),
                    (beside, beside),
                ];
                rows(grid, &fill.outline, |x, y| {
                    kept.owner[grid.place(layer, x, y) as usize] = owner(zone.net);
                    for (x, y) in corners.map(|(dx, dy)| (x + dx, y + dy)) {
                        let place = grid.place(layer, x.clamp(0, grid.width - 1), y.clamp(0, grid.height - 1)) as usize;
                        if kept.owner[place] == FREE {
                            kept.owner[place] = owner(zone.net);
                        }
                    }
                });
            }
        }
        kept
    }

    /// How many times more a step of a net to a place costs.
    pub fn times(&self, place: Place, me: Owner) -> f32 {
        let is_others = |&at: &Owner| at != FREE && at != me;
        let through = self.owner.get(place as usize).is_some_and(is_others);
        if through { THROUGH } else { 1.0 }
    }
}
