//! Checks KiCad does not have: tracks over gaps in their plane, layer changes with no way back for the return
//! current, and crosstalk between nets. They look only at the net classes chosen in the board setup, and are all off
//! until switched on there.
//!
//! - `planes`: which layers are planes, and what copper a plane has at a place
//! - `gaps`: tracks over a gap in their plane, or beyond its edge
//! - `changes`: vias between two planes with no via or capacitor near for the return current
//! - `crosstalk`: nets beside a checked net, or over it on another layer with no plane between
//! - `cuts`: cutting the board across a stretch of two tracks and solving the cut, by the field solver of the simulation

mod changes;
mod crosstalk;
mod cuts;
mod gaps;
mod planes;

use std::sync::OnceLock;

use ecad_model::NetId;

pub(super) use changes::CHANGES;
pub use changes::RETURN_LOOK;
pub(super) use crosstalk::CROSSTALK;
pub(super) use gaps::GAPS;

use super::{Finding, Kind, Limit, Scene};
pub(super) use cuts::Cuts;
use cuts::Solver;
use planes::Planes;

/// What the three checks share in one run, made the first time one of them asks.
pub(super) struct Shared {
    planes: Planes,
    crosstalk: Solver,
    /// Whether each net carries signals, by [`ecad_sim::impedance::is_line`], as far as it was asked.
    lines: Vec<OnceLock<bool>>,
}

impl Shared {
    fn new(scene: &Scene) -> Self {
        Self {
            planes: Planes::new(scene),
            crosstalk: Solver::new(scene),
            lines: (0..scene.board.nets.len()).map(|_| OnceLock::new()).collect(),
        }
    }

    fn is_line(&self, scene: &Scene, net: NetId) -> bool {
        let known = self.lines.get(net.0 as usize);
        known.is_some_and(|known| *known.get_or_init(|| ecad_sim::impedance::is_line(scene.board, net)))
    }
}

fn shared<'s>(scene: &'s Scene) -> &'s Shared {
    scene.signals.get_or_init(|| Shared::new(scene))
}

/// Whether a net is checked: it is in a chosen class and carries signals. A net that is mostly copper area, such as
/// GND, is no line even if its class is chosen.
fn is_signal(scene: &Scene, net: NetId) -> bool {
    scene.rules.checks_signals(net) && shared(scene).is_line(scene, net)
}

fn net_name<'s>(scene: &'s Scene, net: NetId) -> &'s str {
    match scene.net_name(net) {
        "" => "A net without a name",
        name => name,
    }
}
