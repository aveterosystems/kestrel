//! What the checks of test points ask for.

use std::sync::Arc;

use ecad_model::{Board, MM, TestPointChecks};

use super::Error;

/// Takes new settings for the checks, if every distance is one a board can have.
pub(super) fn change(board: &mut Board, to: &TestPointChecks) -> Result<(), Error> {
    fits(to).map_err(Error::Unfit)?;
    board.test_points = Arc::new(to.clone());
    Ok(())
}

/// Whether every distance is one a board can have, and if not, why.
pub fn fits(to: &TestPointChecks) -> Result<(), &'static str> {
    if !(MM / 10..=50 * MM).contains(&to.spacing) {
        return Err("Test points are spaced from 0.1 to 50 mm.");
    }
    if !(MM / 100..=50 * MM).contains(&to.part_distance) {
        return Err("The distance to parts is from 0.01 to 50 mm.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_a_board_cannot_have_are_refused() {
        let mut board = Board::default();
        let usual = TestPointChecks::default();
        let on = TestPointChecks {
            apart: true,
            ..usual.clone()
        };
        assert!(change(&mut board, &on).is_ok());
        for wrong in [
            TestPointChecks {
                spacing: MM / 20,
                ..usual.clone()
            },
            TestPointChecks {
                spacing: 51 * MM,
                ..usual.clone()
            },
            TestPointChecks {
                part_distance: 0,
                ..usual.clone()
            },
        ] {
            assert!(change(&mut board, &wrong).is_err(), "{wrong:?}");
        }
        assert!(board.test_points.apart, "a refused change leaves it as it was");
    }
}
