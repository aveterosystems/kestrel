//! Work over much copper at once: teardrops on pads and vias, stitching an area with vias, shielding tracks with
//! rows of vias, and tidying tracks. Each is chosen in a small popover and is one step to undo. What it does is up
//! to `ecad_route`, which runs away from the interface.
//!
//! - `teardrops`: adding and removing teardrops
//! - `vias`: stitching and shielding
//! - `tidying`: what tidying would change, shown before it is done
//! - `choices`: what is typed in their boxes

mod choices;
mod teardrops;
mod tidying;
mod vias;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use ecad_edit::Command;
use ecad_model::{Board, DesignSettings, MM, NetId, TeardropSetup};
use ecad_route::{Tidy, Tidying, World};
use ecad_rules::Rules;
use gpui::{AppContext, Context, Task, Window};

use crate::{checks::strokes_of, overlays::Popover, workspace::Workspace};

/// What is chosen for each job, and the one that is running.
pub(crate) struct CopperJobs {
    /// `None` until something is changed, which takes the board's own setup.
    pub teardrops: Option<TeardropSetup>,
    /// From the middle of one via to the next.
    pub pitch: i64,
    /// The net of the vias. `None` takes that of the area.
    pub net: Option<NetId>,
    /// The popover to open again once a net has been chosen for the vias.
    pub(crate) choosing_net: Option<Popover>,
    pub tidying: Tidying,
    /// What tidying the board of that revision would do.
    pub tidy: Option<(u64, Tidy)>,
    working: Option<Task<()>>,
}

impl Default for CopperJobs {
    fn default() -> Self {
        Self {
            teardrops: None,
            pitch: 2 * MM,
            net: None,
            choosing_net: None,
            tidying: Tidying::default(),
            tidy: None,
            working: None,
        }
    }
}

impl Workspace {
    /// Runs a command of these jobs. False when it is not one.
    pub(crate) fn run_copper_job(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let popover = match id {
            "tear" => Popover::Teardrops,
            "stitch" => Popover::Stitch,
            "shield" => Popover::Shield,
            "tidy" => Popover::Tidy,
            _ => return false,
        };
        if !self.design.has_board || !self.can_edit() {
            self.flash("That works on the board. Go to it first.", cx);
            return true;
        }
        if popover == Popover::Tidy {
            self.look_at_tidying(cx);
        }
        self.open_popover(popover, None, window, cx);
        true
    }

    /// Works out a change away from the interface on the board as it is now, then makes it as one step if the
    /// board is still the same. `work` says what to tell the user either way.
    pub(super) fn copper_job(
        &mut self,
        work: impl FnOnce(&Board, &DesignSettings) -> Result<(Option<Command>, String), String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Ok(settings) = self.design.demands.board.clone() else {
            return self.flash("The rules of this board cannot be read.", cx);
        };
        let revision = self.editing.revision;
        let board = self.editing.history().board().clone();
        let job = cx.background_spawn(async move { catch_unwind(AssertUnwindSafe(|| work(&board, &settings))) });
        self.copper_jobs.working = Some(cx.spawn(async move |this, cx| {
            let done = job.await;
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| {
                this.copper_jobs.working = None;
                match done {
                    _ if this.editing.revision != revision => {
                        this.flash("The board changed meanwhile. Nothing was done.", cx)
                    }
                    Ok(Ok((command, said))) => {
                        if let Some(command) = command {
                            this.edit(&command, cx);
                        }
                        this.flash(said, cx);
                    }
                    Ok(Err(why)) => this.flash(why, cx),
                    Err(_) => this.flash("There is a fault in this program. Nothing was done.", cx),
                }
            });
        }));
    }

    /// The teardrop setup in use: what was chosen, or else the board's own.
    pub(super) fn teardrop_setup(&self) -> TeardropSetup {
        let board = || self.design.demands.board.as_ref().map(|s: &DesignSettings| s.teardrops);
        self.copper_jobs
            .teardrops
            .unwrap_or_else(|| board().unwrap_or_default())
    }
}

/// The board as the router sees it, for the jobs that place vias.
fn world_of(board: &Board, settings: &DesignSettings) -> Arc<World> {
    Arc::new(World::new(Arc::new(Rules::new(board, settings, strokes_of))))
}

/// "1 via" or "3 vias".
fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}
