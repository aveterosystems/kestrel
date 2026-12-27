//! The limits of the whole board: the least that any copper, hole or edge may have.

use std::sync::Arc;

use ecad_model::{Board, Limit, Limits, MM, Nm};

use super::Error;

/// KiCad goes back to its own value for one that is much larger.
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
