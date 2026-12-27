//! The limits of the whole board: the least that any copper, hole or edge may have.
//!
//! - this file: changing them
//! - `makers`: those that board makers publish, and whose a board has
//! - `published`: the figures themselves

mod makers;
mod published;

use std::sync::Arc;

use ecad_model::{Board, Limit, Limits, MM, Nm};

use super::Error;

pub use makers::MakerLimits;
pub use published::{MAKER_LIMITS, MAKER_LIMITS_READ};

/// KiCad takes this much. For 26 mm it goes back to its own value, or has none.
const LARGEST: Nm = 10 * MM;

/// Takes new limits, if a board can have them. Those of solder mask and paste stay.
pub(super) fn change(board: &mut Board, to: &Limits) -> Result<(), Error> {
    let fits = |limit: Limit| limit.of(to).is_none_or(|length| (0..=LARGEST).contains(&length));
    if !Limit::ALL.into_iter().all(fits) {
        return Err(Error::Unfit("Limits must be 0 to 10 mm."));
    }
    let limits = board.limits.with(to);
    if limits != *board.limits {
        board.limits = Arc::new(limits);
    }
    Ok(())
}
