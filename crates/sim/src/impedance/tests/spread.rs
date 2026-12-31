//! The range over made boards, against an exact answer and against 1,000 boards solved in full.
//!
//! `cargo test --release -p ecad-sim --lib impedance::tests::spread -- --include-ignored --nocapture`

use ecad_model::{LayerId, mm};

use super::Sheet::{Copper, Core};
use super::behaviour::four_layers;
use super::{board, compare};
use crate::impedance::answer::solve_on_grid;
use crate::impedance::spread::as_made;
use crate::impedance::{Input, Line, Range, Section, Stackup, Tolerances, Verdict, spread};

const GIGAHERTZ: f64 = 1e9;

fn um(length: f64) -> i64 {
    mm(length * 1e-3)
}

#[test]
fn in_one_insulation_impedance_goes_with_one_over_the_root_of_the_dielectric_constant() {
    let stack = Stackup::new(&board(&[
        Copper(35.0, 0.0),
        Core(300.0, 4.0, 0.0),
        Copper(35.0, 0.0),
        Core(300.0, 4.0, 0.0),
        Copper(35.0, 0.0),
    ]))
    .unwrap();
    let section = Line::single(LayerId(1), um(150.0), &[LayerId(0), LayerId(2)]).section();
    let tolerances = Tolerances::default();
    let made = spread(&stack, &section, &tolerances, GIGAHERTZ).unwrap();
    let share = tolerances.of(Input::Permittivity);
    let by = |power: f64| ((1.0 + share).powf(power) - (1.0 - share).powf(power)) / 2.0;
    let effect = |range: &Range| range.effects[Input::Permittivity.index()];
    compare(
        "Effect of the constant on impedance",
        effect(&made.impedance),
        made.impedance.drawn * by(-0.5),
        1e-6,
    );
    compare(
        "Effect of the constant on delay",
        effect(&made.delay),
        made.delay.drawn * by(0.5),
        1e-6,
    );
    assert_eq!(made.impedance.effects[Input::Mask.index()], 0.0, "there is no mask");
    // Every input but the constant pushes impedance the same way in both corners, so they are the extremes.
    let [low, high] = made.impedance.corners;
    assert!(low < made.impedance.boards[0] && made.impedance.boards[1] < high);
}

#[test]
fn a_range_stands_against_its_band() {
    let range = |low: f64, high: f64| Range {
        drawn: (low + high) / 2.0,
        effects: [0.0; 5],
        corners: [low, high],
        boards: [low, high],
        solver: 0.5,
    };
    assert_eq!(range(46.0, 54.0).against(50.0, 0.1), Verdict::Within);
    // The solver's error takes it out of the band.
    assert_eq!(range(45.2, 54.0).against(50.0, 0.1), Verdict::Partly);
    assert_eq!(range(56.0, 60.0).against(50.0, 0.1), Verdict::Outside);
    assert_eq!(range(40.0, 44.4).against(50.0, 0.1), Verdict::Outside);
    let mut most = range(40.0, 60.0);
    most.effects = [0.1, -0.3, -2.0, 0.5, 0.0];
    assert_eq!(most.costliest(), Input::Width);
}

/// The quick range against the spread of 1,000 boards whose inputs are drawn at random, each solved in full.
#[test]
#[ignore = "1,000 solves each; run in release"]
fn the_quick_range_holds_the_boards_and_is_not_much_wider() {
    let stack = four_layers();
    let lines = [
        ("Microstrip", Line::single(LayerId(0), um(180.0), &[LayerId(1)])),
        (
            "Pair on the top",
            Line::pair(LayerId(0), um(130.0), um(150.0), &[LayerId(1)]),
        ),
        (
            "Inner pair",
            Line::pair(LayerId(1), um(100.0), um(150.0), &[LayerId(0), LayerId(2)]),
        ),
    ];
    let tolerances = Tolerances::default();
    for (name, line) in lines {
        let section = line.section();
        let made = spread(&stack, &section, &tolerances, GIGAHERTZ).unwrap();
        let boards = random_boards(&stack, &section, &tolerances, 1000);
        let figures = [
            ("impedance", made.impedance),
            ("delay", made.delay),
            ("loss", made.loss),
        ];
        for (j, (figure, range)) in figures.into_iter().enumerate() {
            // Delay in nanoseconds per metre, to be read.
            let by = if j == 1 { 1e9 } else { 1.0 };
            let range = Range {
                drawn: range.drawn * by,
                boards: range.boards.map(|v| v * by),
                ..range
            };
            let mut all: Vec<f64> = boards.iter().map(|b| b[j] * by).collect();
            all.sort_by(f64::total_cmp);
            let within = all
                .iter()
                .filter(|v| (range.boards[0]..=range.boards[1]).contains(v))
                .count();
            let held = [all[5], all[994]];
            let wider = (range.boards[1] - range.boards[0]) / (held[1] - held[0]);
            println!(
                "{name:<16} {figure:<9} drawn {:>9.4} quick {:>9.4} to {:>9.4}  boards {:>9.4} to {:>9.4}  \
                 holds {:>5.1} %  {wider:.3} times as wide  costliest {:?}",
                range.drawn,
                range.boards[0],
                range.boards[1],
                held[0],
                held[1],
                within as f64 / 10.0,
                range.costliest(),
            );
            assert!(within >= 990, "{name} {figure}: holds {within} of 1000");
            assert!(wider < 1.5, "{name} {figure}: {wider} times as wide");
        }
    }
}

/// Impedance, delay and loss of boards with every input drawn from a normal spread whose three standard deviations
/// are the tolerance.
fn random_boards(stack: &Stackup, section: &Section, tolerances: &Tolerances, count: usize) -> Vec<[f64; 3]> {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let shares: Vec<[f64; 5]> = (0..count)
        .map(|_| std::array::from_fn(|i| random.normal() * tolerances.shares[i] / 3.0))
        .collect();
    use rayon::prelude::*;
    shares
        .par_iter()
        .map(|shares| {
            let (stack, section) = as_made(stack, section, shares).unwrap();
            let answer = solve_on_grid(&stack, &section, 1.0).unwrap();
            let main = answer.main();
            [main.impedance, main.delay, main.at(GIGAHERTZ).loss]
        })
        .collect()
}

/// Marsaglia's xorshift, with normal numbers by the method of Box and Muller.
struct Random(u64);

impl Random {
    fn uniform(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }

    fn normal(&mut self) -> f64 {
        let (a, b) = (self.uniform(), self.uniform());
        (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()
    }
}
