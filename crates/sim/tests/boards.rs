//! Checks on KiCad's own demo boards. They need `scripts/corpus.sh` first, and run with
//! `cargo test --release -p ecad-sim --test boards -- --ignored --nocapture`.

#[path = "common/cases.rs"]
mod cases;
#[path = "common/throwaway_reader.rs"]
mod throwaway_reader;
use ecad_model::Board;
use ecad_sim::*;

fn read(file: &str) -> Board {
    throwaway_reader::read(&throwaway_reader::demo(file))
}

fn pads(part: &str, net: &str) -> Spot {
    Spot::Pins(Pins {
        part: part.into(),
        net: net.into(),
        pads: vec![],
    })
}

/// Milliohms worked out by `ngspice.py` with pixels of 8 and 6 µm, 50 and 25, and 100 and 50.
/// Tracks at an angle lose a ragged edge to the pixels, so its answers sink towards the true one.
const NGSPICE: [(&str, &str, &str, &str, [f64; 2]); 3] = [
    ("stickhub/StickHub.kicad_pcb", "+5V", "J8", "U2", [34.430, 34.429]),
    ("stickhub/StickHub.kicad_pcb", "GND", "J8", "U1", [1.08191, 1.07756]),
    (
        "cm5_minima/CM5_MINIMA_3.kicad_pcb",
        "+5V",
        "J101",
        "U702",
        [8.43285, 8.41882],
    ),
];

#[test]
#[ignore = "needs the corpus"]
fn resistance_agrees_with_ngspice() {
    let mut setup = Setup::default();
    setup.air.ambient_c = 20.0;
    let aim = Aim {
        error: 0.003,
        ..Default::default()
    };
    for (file, net, a, b, grid) in NGSPICE {
        let r = Solver::new(&read(file))
            .resistance(&setup, &pads(a, net), &pads(b, net), &aim, &Control::default())
            .unwrap();
        let off = r.ohms * 1e3 / grid[1] - 1.0;
        println!(
            "{net} {a} to {b}: here {:.3} mΩ ± {:.2} %, ngspice {grid:?}, {:+.2} %",
            r.ohms * 1e3,
            r.error * 100.0,
            off * 100.0
        );
        assert!(off.abs() < 0.02);
    }
}

/// Halves every square, and watches the answers. Loss and rises may move by the estimated error.
#[test]
#[ignore = "needs the corpus"]
fn halving_the_squares_changes_little() {
    for case in cases::all().into_iter().take(2) {
        let board = read(case.file);
        let mut before: Option<Results> = None;
        for halvings in 0..3 {
            let aim = Aim {
                halvings,
                ..Default::default()
            };
            let r = Solver::new(&board)
                .solve(&case.setup, Study::Both, &aim, &Control::default(), |_| ())
                .unwrap();
            let (p, h) = (r.power.as_ref().unwrap(), r.heat.as_ref().unwrap());
            print!(
                "{} / {}: {} squares, loss {:.4} mW ± {:.2} %, heat ± {:.2} %,",
                case.name,
                1 << halvings,
                r.squares,
                p.loss * 1e3,
                p.error * 100.0,
                h.error * 100.0
            );
            h.parts.iter().for_each(|p| print!(" {} {:.2} °C", p.part, p.board));
            println!();
            if let Some(b) = &before {
                let old = b.power.as_ref().unwrap();
                assert!((p.loss / old.loss - 1.0).abs() < 0.01, "{}", case.name);
                for (now, old) in h.parts.iter().zip(&b.heat.as_ref().unwrap().parts) {
                    let ambient = case.setup.air.ambient_c;
                    assert!(
                        ((now.board - ambient) / (old.board - ambient) - 1.0).abs() < 0.02,
                        "{}",
                        now.part
                    );
                }
            }
            before = Some(r);
        }
    }
}

/// What the sources give is what the loads take, and the heat that leaves is what went in.
#[test]
#[ignore = "needs the corpus"]
fn nothing_goes_missing() {
    for case in cases::all() {
        let quick = Aim {
            error: 0.05,
            ..Default::default()
        };
        let r = Solver::new(&read(case.file))
            .solve(&case.setup, Study::Both, &quick, &Control::default(), |_| ())
            .unwrap();
        let (p, h) = (r.power.unwrap(), r.heat.unwrap());
        let given: f64 = p.sources.iter().map(|s| s.amps).sum();
        let taken: f64 = p.loads.iter().map(|l| l.amps).sum();
        let (made, shed) = (h.from_parts + h.from_copper, h.out.iter().sum::<f64>());
        println!(
            "{}: {} squares, {given:.6} A in, {taken:.6} A out, {made:.6} W in, {shed:.6} W out",
            case.name, r.squares
        );
        assert!((given / taken - 1.0).abs() < 1e-4 && (shed / made - 1.0).abs() < 1e-4);
        // Energy, by another sum: every load's drop times its current is what the copper lost.
        let volts = case.setup.sources[0].volts;
        let lost: f64 = p.loads.iter().map(|l| l.amps * (volts - l.volts)).sum();
        assert!((lost / p.loss - 1.0).abs() < 1e-3, "{lost} {}", p.loss);
    }
}
