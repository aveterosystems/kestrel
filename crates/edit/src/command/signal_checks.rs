//! What the checks of return paths and crosstalk look at, and their limits.

use std::sync::Arc;

use ecad_model::{Board, MM, SignalChecks};

use super::Error;

/// Takes new settings for the checks, if every figure is one a board can have.
pub(super) fn change(board: &mut Board, to: &SignalChecks) -> Result<(), Error> {
    fits(to).map_err(Error::Unfit)?;
    board.signal_checks = Arc::new(to.clone());
    Ok(())
}

/// Whether every figure is one a board can have, and if not, why.
pub fn fits(to: &SignalChecks) -> Result<(), &'static str> {
    if !(MM / 10..=100 * MM).contains(&to.return_distance) {
        return Err("A return is looked for from 0.1 to 100 mm away.");
    }
    if !(0.0001..=0.5).contains(&to.crosstalk_limit) {
        return Err("The limit for crosstalk is from 0.01 to 50 %.");
    }
    if !(1e-12..=100e-9).contains(&to.rise_time) {
        return Err("A rise time is from 1 ps to 100 ns.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn figures_a_board_cannot_have_are_refused() {
        let mut board = Board::default();
        let usual = SignalChecks::default();
        assert!(
            change(
                &mut board,
                &SignalChecks {
                    crosstalk: true,
                    ..usual.clone()
                }
            )
            .is_ok()
        );
        assert!(board.signal_checks.crosstalk);
        for wrong in [
            SignalChecks {
                return_distance: MM / 20,
                ..usual.clone()
            },
            SignalChecks {
                crosstalk_limit: 0.6,
                ..usual.clone()
            },
            SignalChecks {
                crosstalk_limit: 0.0,
                ..usual.clone()
            },
            SignalChecks {
                rise_time: 0.0,
                ..usual.clone()
            },
        ] {
            assert!(change(&mut board, &wrong).is_err(), "{wrong:?}");
        }
        assert!(board.signal_checks.crosstalk, "a refused change leaves it as it was");
    }
}
