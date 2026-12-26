//! Up to fifteen parts on one board, 233 × 178 × 1.6 mm, with 3 W in each that is on. Every chip had come loose
//! (page 63).

use super::large_copper::{bare, middle};
use super::package::{Design, I, II, III, fit};
use super::{surroundings, wind};
use crate::*;

/// Which part is of which design (page 34).
fn design(letter: char) -> Design {
    match letter {
        'A' | 'F'..='I' | 'K' => I,
        'J' => II,
        _ => III,
    }
    .loose()
}

/// Kelvin of the chips above the air, for the parts that are on. The board has the parts `fitted`.
fn chips(fitted: &str, on: &str, air: f64, speed: f64) -> Vec<(char, Rise)> {
    let mut b = bare();
    fitted.chars().for_each(|c| fit(&mut b, &c.to_string(), middle(c)));
    let (s, h) = warmed(&b, "", 0.0, |s| {
        surroundings(s, air, speed, WindFrom::Right);
        // A part that is off still has a body that takes heat from the board and sheds it.
        let watts = |c| if on.contains(c) { 3.0 } else { 0.0 };
        s.parts = fitted
            .chars()
            .map(|c| design(c).heat(&c.to_string(), watts(c)))
            .collect();
    });
    let parts = fitted.chars().zip(&h.parts).filter(|(c, _)| on.contains(*c));
    parts
        .map(|(c, p)| (c, rise_in(&h, &s, p.junction.unwrap() - air)))
        .collect()
}

const ALL: &str = "ABCDEFGHIJKLMNO";

/// Tables 3.2, 3.5 and 5.1: only H is fitted, in air of 19.6 °C.
#[test]
#[ignore = "slow"]
fn one_part_fitted() {
    let mut t = Table::new("Eveloy, large board");
    for (speed, celsius) in [(0.0, 85.6), (2.0, 65.6), (4.0, 58.2)] {
        for (c, ours) in chips("H", "H", 19.6, speed) {
            t.row(&format!("{c} alone, {}", wind(speed)), ours, celsius - 19.6);
        }
    }
    t.finish();
}

/// Tables 3.3 and 6.1: fifteen fitted and one on, in still air of 15.8 °C.
#[test]
#[ignore = "slow"]
fn one_of_fifteen() {
    let mut t = Table::new("Eveloy, large board");
    let measured = [72.7, 81.8, 77.9, 79.4, 80.8, 81.5, 82.0, 70.3];
    for (on, celsius) in "CFGHIJKM".chars().zip(measured) {
        for (c, ours) in chips(ALL, &on.to_string(), 15.8, 0.0) {
            t.row(&format!("only {c} of 15 on, still air"), ours, celsius - 15.8);
        }
    }
    t.finish();
}

/// Table 3.5: H on, with six others fitted.
#[test]
#[ignore = "slow"]
fn one_of_seven() {
    let mut t = Table::new("Eveloy, large board");
    for (speed, celsius) in [(2.0, 62.6), (4.0, 54.2)] {
        for (c, ours) in chips("AFGHIJK", "H", 19.6, speed) {
            t.row(&format!("only {c} of 7 on, {}", wind(speed)), ours, celsius - 19.6);
        }
    }
    t.finish();
}

/// Tables 3.6 and 3.7: fifteen fitted and one on, in moving air of 15.8 °C.
#[test]
#[ignore = "slow"]
fn one_of_fifteen_in_wind() {
    let mut t = Table::new("Eveloy, large board");
    let measured = [
        (2.0, [57.2, 57.0, 58.4, 60.2, 60.1, 60.7, 57.4]),
        (4.0, [48.8, 48.7, 50.4, 52.4, 51.4, 51.9, 48.7]),
    ];
    for (speed, celsius) in measured {
        for (on, celsius) in "AFGHIJK".chars().zip(celsius) {
            for (c, ours) in chips(ALL, &on.to_string(), 15.8, speed) {
                t.row(&format!("only {c} of 15 on, {}", wind(speed)), ours, celsius - 15.8);
            }
        }
    }
    t.finish();
}

/// Tables 3.4, 3.8, 6.2 and 7.6: all fifteen on, in air of 13.2 °C. The diode of M gave no reading in moving air.
#[test]
#[ignore = "slow"]
fn all_fifteen() {
    let mut t = Table::new("Eveloy, large board");
    let still = [
        94.9, 87.4, 87.9, 87.3, 85.3, 93.0, 96.1, 95.1, 92.9, 92.4, 85.9, 78.3, 76.7, 77.1, 76.7,
    ];
    let moving = [
        47.6,
        44.8,
        48.6,
        50.3,
        51.0,
        48.4,
        53.2,
        57.4,
        57.8,
        59.0,
        47.5,
        45.1,
        f64::NAN,
        48.4,
        50.3,
    ];
    for (speed, measured) in [(0.0, still), (4.0, moving)] {
        for ((c, ours), celsius) in chips(ALL, ALL, 13.2, speed).into_iter().zip(measured) {
            if !celsius.is_nan() {
                t.row(&format!("{c}, 15 on, {}", wind(speed)), ours, celsius - 13.2);
            }
        }
    }
    t.finish();
}
