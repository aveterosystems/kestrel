//! Versions of the project, kept in git on this computer: saving one, seeing what each did to the board, and bringing
//! one back.
//!
//! - `asking`: the popover that saves a version; `keeping`: the saving, and bringing one back
//! - `list`: which versions there are, and a line for one
//! - `look`: what a version changed, worked out from its own files away from the window
//! - `panel`: the Versions panel; `chart`: the voltage drop from version to version

mod asking;
mod chart;
mod keeping;
mod list;
mod look;
mod panel;

use std::{collections::BTreeMap, sync::Arc};

use ecad_compare::versions::{Home, Revision};
use gpui::Task;

pub(crate) use list::version_line;
use look::Look;

/// The versions of the open project, and what is known of them.
#[derive(Default)]
pub(crate) struct Versions {
    /// Newest first. `None` until they are known.
    pub list: Option<Arc<Vec<Revision>>>,
    /// Where the next one would go, or why there can't be one.
    home: Option<Result<Home, String>>,
    listing: Option<Task<()>>,
    /// The one looked at in the panel, by its commit. The newest until another is chosen.
    chosen: Option<String>,
    /// What each did, by its commit, or why that isn't known.
    looks: BTreeMap<String, Result<Arc<Look>, String>>,
    /// The one being looked into.
    looking: Option<(String, Task<()>)>,
    /// What has changed since the newest one, in a few words, for the popover.
    since: Option<String>,
    /// The most voltage any part loses on each supply net of the board on show, in volts, for the popover.
    lost: Vec<(String, f64)>,
    asking: Option<[Task<()>; 2]>,
    /// One is being saved or brought back.
    working: Option<Task<()>>,
}
