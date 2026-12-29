//! Work over much copper at once: areas for supplies, teardrops on pads and vias, stitching an area with vias, shielding tracks with
//! rows of vias, tidying and smoothing tracks, rounding their corners and matching lengths. Most are chosen in a small popover, and
//! each is one step to undo. What it does is up to `ecad_actions`.
//!
//! - `supply_areas`: areas for the supplies, before routing
//! - `teardrops`: adding and removing teardrops
//! - `vias`: stitching and shielding
//! - `pad_vias`: a via of its own for each pad
//! - `tidying`: what tidying would change, shown before it is done
//! - `spokes`: adding the thermal spokes that pads lack
//! - `smoothing`: laying tracks anew without needless corners
//! - `rounding`: rounding the corners between tracks, and the radius of arcs
//! - `matching`: making nets as long as each other
//! - `choices`: what is typed in their boxes

mod choices;
mod matching;
mod pad_vias;
mod rounding;
mod smoothing;
mod spokes;
mod supply_areas;
mod teardrops;
#[cfg(test)]
mod tests;
mod tidying;
mod vias;

use ecad_actions::{Matching, SupplyOptions};
use ecad_model::{DesignSettings, MM, NetId, Nm, TeardropSetup};
use ecad_route::{Tidy, Tidying};
use gpui::{Context, Task, Window};

use crate::{overlays::Popover, workspace::Workspace};

/// What is chosen for each job.
pub(crate) struct CopperJobs {
    /// The layer and the clearance of areas for supplies. The nets are those that are selected.
    pub supplies: SupplyOptions,
    /// `None` until something is changed, which takes the board's own setup.
    pub teardrops: Option<TeardropSetup>,
    /// From the middle of one via to the next.
    pub pitch: i64,
    /// The net of the vias. `None` takes that of the area.
    pub net: Option<NetId>,
    /// The popover to open again once a net has been chosen for the vias.
    pub(crate) choosing_net: Option<Popover>,
    /// Whether tracks make room for thermal spokes.
    pub move_tracks: bool,
    pub tidying: Tidying,
    /// How long nets are to be, as the longest of them if `None`, and how near that they have to come.
    pub matching: (Option<Nm>, Nm),
    /// What tidying the board of that revision would do.
    pub tidy: Option<(u64, Tidy)>,
    looking: Option<Task<()>>,
}

impl Default for CopperJobs {
    fn default() -> Self {
        Self {
            supplies: SupplyOptions::default(),
            teardrops: None,
            pitch: 2 * MM,
            net: None,
            choosing_net: None,
            move_tracks: true,
            tidying: Tidying::default(),
            matching: (None, Matching::WITHIN),
            tidy: None,
            looking: None,
        }
    }
}

impl Workspace {
    /// Runs a command of these jobs. False when it is not one.
    pub(crate) fn run_copper_job(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match id {
            "smooth" => self.smooth_chosen_tracks(cx),
            "roundcorners" => self.round_selected_corners(cx),
            _ => return self.open_copper_job(id, window, cx),
        }
        true
    }

    /// Opens the popover of one of these jobs. False when it has none.
    fn open_copper_job(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let popover = match id {
            "supplyareas" => Popover::SupplyAreas,
            "tear" => Popover::Teardrops,
            "stitch" => Popover::Stitch,
            "shield" => Popover::Shield,
            "tidy" => Popover::Tidy,
            "matchlengths" => Popover::MatchLengths,
            "padvias" => Popover::PadVias,
            "spokes" => Popover::Spokes,
            _ => return false,
        };
        if !self.design.has_board || !self.can_edit() {
            self.flash("Switch to the board first.", cx);
            return true;
        }
        if popover == Popover::Tidy {
            self.look_at_tidying(cx);
        }
        if popover == Popover::SupplyAreas {
            self.autorouting.all = self.nets_selected().is_empty();
        }
        self.open_popover(popover, None, window, cx);
        true
    }

    /// The teardrop setup in use: what was chosen, or else the board's own.
    pub(super) fn teardrop_setup(&self) -> TeardropSetup {
        let board = || self.design.demands.board.as_ref().map(|s: &DesignSettings| s.teardrops);
        self.copper_jobs
            .teardrops
            .unwrap_or_else(|| board().unwrap_or_default())
    }
}
