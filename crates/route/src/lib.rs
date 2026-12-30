//! Lays tracks by hand, with every rule kept: the engine behind the tool, without a window.
//!
//! A [`World`] is made once for a state of the board. A [`Route`] starts somewhere on it, follows the pointer,
//! and gives a [`Preview`] for each move. Clicks fix what is shown, and at the end [`Route::command`] gives the
//! change to the board as one step to undo.
//!
//! ```no_run
//! # fn example(rules: ecad_rules::Rules, history: &mut ecad_edit::History) -> Result<(), Box<dyn std::error::Error>> {
//! use std::sync::Arc;
//! use ecad_model::{LayerId, Point};
//! use ecad_route::{Fixed, Options, Route, World};
//!
//! let world = Arc::new(World::new(Arc::new(rules)));
//! let mut route = Route::start(world, Point::mm(10.0, 20.0), Options::on(LayerId(0)))?;
//! let preview = route.move_to(Point::mm(14.0, 25.0));
//! println!("{} pieces, arrives: {}", preview.head.tracks.len(), preview.arrives);
//! if route.fix() == Fixed::Arrived {
//!     if let Some(command) = route.command() {
//!         history.apply(&command)?;
//!     }
//! }
//! # Ok(())
//! # }
//! ```
//!
//! In reading order:
//!
//! - [`route`]: a route while it is being laid
//! - `place`: places a via alone
//! - `test_point`: places a test point
//! - [`fanout`]: a track and a via for each pad of a part, and the ways out from under it
//! - [`pair`]: lays both tracks of a differential pair at once
//! - [`bus`]: lays the tracks of several nets at once, side by side
//! - [`many`]: routes several nets together
//! - `drag`: drags a corner, a leg, an arc or a via of what is laid, and breaks tracks
//! - `rounding`: turns the corners of laid tracks into arcs, and gives arcs another radius
//! - `attached`: tracks that stay joined to parts that are moved
//! - `stranded`: tracks that lead nowhere or are in the way once parts have moved
//! - [`tune`]: makes tracks longer with bends, to a length or a delay
//! - `teardrops`: teardrops where tracks run out of pads and vias
//! - `stitching`: vias on a grid over an area, in rows beside tracks, or at pads
//! - `spokes`: tracks for the spokes that pads in areas lack
//! - `supplies`: outlines of copper areas for supplies, before anything is routed
//! - `cleanup`: tidying tracks: what is spare goes, and what goes on in a line is joined
//! - `smoothing`: lays tracks that are there already as a designer would
//! - `push`: pushes tracks and vias of other nets aside
//! - `search`: finds a way through what is on the board
//! - `tidy`: makes it one that a designer would lay
//! - `room`: whether there is room for a track or via, by the rules
//! - `world`: the board, found by place
//! - [`current`]: what tracks and vias may carry
//! - `shape`: directions, corners and paths
//! - `own`: what of a net joins at a place
//! - `tool`: the track or via that is being laid
//! - `clash`: what is too close, for the user

mod attached;
pub mod bus;
mod clash;
mod cleanup;
pub mod current;
mod drag;
pub mod fanout;
pub mod many;
mod own;
pub mod pair;
mod place;
mod push;
mod room;
mod rounding;
pub mod route;
mod search;
mod shape;
#[cfg(test)]
#[path = "../../connect/tests/common/sketch.rs"]
mod sketch;
mod smoothing;
mod spokes;
mod stitching;
mod stranded;
mod supplies;
mod teardrops;
mod test_point;
mod tidy;
mod tool;
pub mod tune;
mod world;

pub use attached::{Attached, Brought};
pub use bus::{BusEnd, BusRoute, NoBus, bus_end_at, bus_ends_in};
pub use clash::{Clash, ClashKind};
pub use cleanup::{Tidied, Tidy, TidyKind, Tidying, tidy_tracks};
pub use drag::{Drag, DragOptions, Dragged, NoDrag};
pub use fanout::{Direction, Fanout, FanoutOptions, NoFanout, Pattern, fan_out};
pub use many::{
    FewVias, Many, ManyOptions, Neck, OpenConnection, Passing, Progress, Rough, ShutIn, Viewer, Watch, rough_route,
    route_nets,
};
pub use pair::{NoPair, PairRoute, Stretch, WholePair, route_pair};
pub use place::{NoVia, PlacedVia, ViaOptions, place_via};
pub use room::{Asking, Hold, Kept, held_by, kept_clear};
pub use rounding::{Reshaped, radius_of, round_corners};
pub use route::{
    Fixed, Laid, Mode, Options, Preview, Refusal, Route, Through, USUAL_VIA, USUAL_WIDTH, Unfinished, Widths,
};
pub use shape::Corners;
pub use smoothing::{Size, Smoothed, smooth_tracks};
pub use spokes::{Cleared, Spokes, Starved, add_spokes, clear_for};
pub use stitching::{NoStitch, PadVias, Stitched, ViaRows, pad_vias, shield_tracks, stitch_vias, vias_under_chips};
pub use stranded::stranded;
pub use supplies::{SupplyArea, SupplyNet, SupplyRoom, supply_areas};
pub use teardrops::{Teardrops, add_teardrops, remove_teardrops, renew_teardrops};
pub use test_point::{NoTestPoint, PlacedTestPoint, TestPointOptions, place_test_point};
pub use tune::{
    Gauge, Judge, Lengthened, Measure, NoTune, Style, Target, Tune, TuneOptions, Tuned, Tuning, gauge_with, lengthen,
};
pub use world::World;

/// ZZ trial only: numbers from the environment, as `in=0.1,row=1.5`.
pub(crate) fn zz(name: &str, usual: f64) -> f64 {
    static ALL: std::sync::LazyLock<std::collections::HashMap<String, f64>> = std::sync::LazyLock::new(|| {
        let all = std::env::var("ZZ_K").unwrap_or_default();
        all.split(',')
            .filter_map(|one| one.split_once('='))
            .map(|(k, v)| (k.to_owned(), v.parse().unwrap()))
            .collect()
    });
    ALL.get(name).copied().unwrap_or(usual)
}
