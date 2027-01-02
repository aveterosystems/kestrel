//! What feeds the nets of a board, what its parts take from them and the heat they give off: the supplies, loads and warm
//! parts of the simulation's setup.
//!
//! - `supplies`: writing them into a setup, with what follows from the design filled in
//! - `subject`: which of its figures is meant, and where that one is from
//! - `gaps`: what is still missing for a whole answer
//!
//! The assistant sets them with `kinds::loads`, and the window by its boxes. Both go through [`Supplies`].

mod gaps;
mod subject;
mod supplies;

use ecad_model::Board;
use ecad_sim::{Demand, Load, Loads, Setup};

pub use gaps::gaps;
pub use subject::Subject;
pub use supplies::Supplies;

pub use crate::kinds::loads::tried;

/// A net passes while it loses no more than this share of its voltage.
pub const MOST_LOST: f64 = 0.03;

/// What a board is loaded with.
pub fn loads_of(board: &Board) -> Loads {
    Loads::read(board.loads.as_deref())
}

/// All that the loads take from a net, in amps.
pub(crate) fn amps_on(loads: &Loads, net: &str) -> f64 {
    let on = loads.loads.iter().filter(|load| load.from.net == net);
    on.map(|load| drawn(loads, load)).sum()
}

/// What one of the loads takes, in amps.
pub(crate) fn drawn(loads: &Loads, load: &Load) -> f64 {
    let source = loads.sources.iter().find(|source| source.from.net == load.from.net);
    match (load.draws, source) {
        (Demand::Amps(amps), _) => amps,
        (Demand::Watts(watts), Some(source)) if source.volts != 0. => watts / source.volts.abs(),
        (Demand::Watts(_), _) => 0.,
    }
}

/// The figures that nobody has said and that are only assumed, such as "U1 on +3V3".
pub fn assumed(loads: &Loads) -> Vec<String> {
    let mut setup = Setup::default();
    setup.set_loads(loads.clone());
    let all = Subject::all(&setup).into_iter();
    all.filter(|one| one.basis(&setup).is_some_and(|basis| basis.is_assumed()))
        .map(|one| one.in_words())
        .collect()
}
