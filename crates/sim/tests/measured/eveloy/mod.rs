//! Three boards of Valérie Eveloy's thesis (Dublin City University, 2003,
//! <https://doras.dcu.ie/17432/>), measured by a diode on the chip and run in Flotherm by the author. Pages are the
//! printed ones.
//!
//! - `package` is the part on the first two, worked out from its cross sections. `tracks` draws copper.
//! - `small_board` has one part. `large_board` has up to fifteen, on the copper of `large_copper`.
//! - `board_of_208` has another part, on a board of JESD51-3.
//!
//! The rises are against the air of each test, not the 20 °C that the later chapters bring everything to.
//!
//! The copper is taken as the 35 µm of the drawings, and 70 µm on the last board. What was left after etching and plating was not measured.
//!
//! The wind blew along the 233 mm of the large board with A, F and K in front, and along the 78 mm of the small one with
//! the part in front.

mod board_of_208;
mod large_board;
mod large_copper;
mod package;
mod small_board;
mod tracks;

use crate::*;

/// The air and the materials of the boards: the laminate the author took from Graebner and Azar (table 4.16), a surface
/// that was measured by others (page 41), and boards that stood upright (pages 38 and 42).
fn surroundings(s: &mut Setup, celsius: f64, speed: f64, from: WindFrom) {
    s.air = Air {
        ambient_c: celsius,
        speed,
        wind_from: Some(from),
        board: Standing::Upright,
        emissivity: 0.92,
        ..Air::default()
    };
    s.laminate = Laminate {
        through: 0.29,
        along: 0.81,
    };
}

/// The words for a speed of the air.
fn wind(speed: f64) -> String {
    if speed == 0.0 {
        "still air".into()
    } else {
        format!("{speed} m/s")
    }
}
