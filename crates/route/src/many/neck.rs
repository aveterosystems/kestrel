//! How far a track may be narrower at a pad.
//!
//! A neck makes more heat than it can give off itself, and that leaves through the copper at its two ends. For a
//! short one, two things add up: the wide track at its end gets warmer, as a long fin does that is heated at one end,
//! and the middle of the neck is warmer than its ends. Both follow from the equation of the fin (F. P. Incropera and
//! D. P. DeWitt, "Fundamentals of Heat and Mass Transfer", chapter 3). What the wide track may carry, and so how well
//! it is cooled, is that of IPC-2221B, 6.2, for a track on the outside.
//!
//! The longest neck is that whose hottest place is twice as far above the board as the wide track is at the current it
//! may carry. The answer hardly hangs on how warm that is, as both sides go up alike.
//!
//! How warm a conductor gets that gives off heat at its ends alone hangs on the voltage along it and on nothing else of
//! its shape (F. Kohlrausch, "Über den stationären Temperaturzustand eines elektrisch geheizten Leiters", Annalen der
//! Physik 306, 1900). So in a neck of several widths each piece takes its own share of the longest neck there may be,
//! and together they may take the whole of it.

use ecad_model::{Board, LayerId, Nm, StackKind, StackLayer};

use crate::current::{self, RISE};

/// Of copper at 20 °C, in ohm metres and in watts for each metre and kelvin.
const RESISTIVITY: f64 = 1.72e-8;
const CONDUCTIVITY: f64 = 390.0;
/// Where `u / 2 + u² / 8` is one: the wide track's end and the middle of the neck together add its rise once more.
const ONCE_MORE: f64 = 1.464_101_615;
/// The usual copper, for a board that doesn't say.
const USUAL_COPPER: Nm = 35_000;

/// How long a neck in a wide track may be.
pub(super) fn longest(narrow: Nm, wide: Nm, thickness: Nm) -> Nm {
    let current = current::of_track(wide, thickness, true);
    let area = narrow as f64 * thickness as f64 * 1e-18;
    let fades = area / current * (CONDUCTIVITY * RISE / RESISTIVITY).sqrt();
    (ONCE_MORE * fades * 1e9) as Nm
}

/// The thinnest copper of a board.
pub(super) fn copper(board: &Board) -> Nm {
    let copper = board
        .stackup
        .iter()
        .filter(|sheet| matches!(sheet.kind, StackKind::Copper(_)));
    let known = copper.map(|sheet| sheet.thickness).filter(|&thickness| thickness > 0);
    known.min().unwrap_or(USUAL_COPPER)
}

/// How thick the copper of a layer is.
pub(super) fn copper_of(board: &Board, layer: LayerId) -> Nm {
    let is_it = |sheet: &&StackLayer| sheet.kind == StackKind::Copper(layer);
    let known = board.stackup.iter().find(is_it).map(|sheet| sheet.thickness);
    known.filter(|&thickness| thickness > 0).unwrap_or(USUAL_COPPER)
}

#[cfg(test)]
mod tests {
    use ecad_model::{mm, to_mm};

    use super::*;

    /// The rise in the middle of a neck between two long wide tracks, from the heat that each short piece makes, gives
    /// off and passes on. The neck is given from its middle on, as widths and lengths, and is alike on both sides.
    fn hottest(neck: &[(Nm, Nm)], wide: Nm) -> f64 {
        const PIECE: f64 = 2e-5;
        let area = |width: Nm| width as f64 * USUAL_COPPER as f64 * 1e-18;
        let current = current::of_track(wide, USUAL_COPPER, true);
        let heat = |width: Nm| current * current * RESISTIVITY / area(width);
        let cooling = heat(wide) / RISE;
        // From the middle of the neck, where nothing flows, to where the wide track is as if there were no neck.
        let pieces = neck
            .iter()
            .flat_map(|&(width, length)| vec![width; (length as f64 * 1e-9 / PIECE).round() as usize]);
        let mut widths: Vec<Nm> = pieces.collect();
        let half = widths.len();
        widths.extend([wide; 4000]);
        let passes = |n: usize| CONDUCTIVITY * area(widths[n]) / PIECE;
        // The temperature of each piece is `slope` of the next one's and `rest` more.
        let (mut slope, mut rest) = (vec![0.0; widths.len()], vec![0.0; widths.len()]);
        for n in 0..widths.len() {
            let (made, given) = (heat(widths[n]), if n < half { 0.0 } else { cooling });
            let (back, before) = match n.checked_sub(1) {
                Some(last) => (passes(last), (slope[last], rest[last])),
                None => (0.0, (0.0, 0.0)),
            };
            let sum = back * (1.0 - before.0) + passes(n) + given * PIECE;
            slope[n] = passes(n) / sum;
            rest[n] = (made * PIECE + back * before.1) / sum;
        }
        (0..widths.len()).rev().fold(RISE, |next, n| slope[n] * next + rest[n])
    }

    #[test]
    fn the_longest_neck_is_twice_as_warm_as_the_wide_track() {
        for (narrow, wide) in [(0.2, 1.0), (0.4, 1.0), (0.15, 0.5), (0.2, 3.0)] {
            let (narrow, wide) = (mm(narrow), mm(wide));
            let rise = hottest(&[(narrow, longest(narrow, wide, USUAL_COPPER) / 2)], wide);
            assert!((rise / RISE - 2.0).abs() < 0.03, "{rise}");
        }
    }

    #[test]
    fn pieces_of_different_widths_share_what_one_neck_may_be() {
        let wide = mm(1.0);
        let part = |narrow: f64, share: f64| {
            let longest = longest(mm(narrow), wide, USUAL_COPPER) as f64;
            (mm(narrow), (longest * share / 2.0) as Nm)
        };
        for neck in [[part(0.1, 0.5), part(0.4, 0.5)], [part(0.4, 0.3), part(0.2, 0.7)]] {
            let rise = hottest(&neck, wide);
            assert!((rise / RISE - 2.0).abs() < 0.05, "{rise}");
        }
    }

    #[test]
    fn a_neck_of_a_fifth_of_a_millimetre_in_one_of_a_millimetre_may_be_two_long() {
        let long = to_mm(longest(mm(0.2), mm(1.0), USUAL_COPPER));
        assert!((1.9..2.2).contains(&long), "{long}");
    }
}
