//! Solves power nets of KiCad's demo boards, with made-up loads, and prints accuracy against time.
//! Run with `cargo run --release -p ecad-sim --example boards [power|heat|both] [word]`.

#[path = "../tests/common/cases.rs"]
mod cases;
#[path = "../tests/common/throwaway_reader.rs"]
mod throwaway_reader;
use ecad_sim::*;
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let study = match args.next().as_deref() {
        Some("heat") => Study::Heat,
        Some("both") => Study::Both,
        _ => Study::Power,
    };
    let word = args.next().unwrap_or_default();
    for case in cases::all().into_iter().filter(|c| c.name.contains(&word)) {
        let board = throwaway_reader::read(&throwaway_reader::demo(case.file));
        let mut setup = case.setup;
        let mut solver = Solver::new(&board);
        println!("{}", case.name);
        let show = |r: &Results| {
            print!("  {:7.3} s {:8} squares", r.seconds, r.squares);
            if let Some(p) = &r.power {
                let drops: Vec<String> = p.loads.iter().map(|l| format!("{} {:.4} V", l.name, l.volts)).collect();
                print!(
                    ", loss {:.4} mW ± {:.2} %, {}",
                    p.loss * 1e3,
                    p.error * 100.0,
                    drops.join(", ")
                );
            }
            if let Some(h) = &r.heat {
                let parts: Vec<String> = h
                    .parts
                    .iter()
                    .map(|p| format!("{} {:.2} °C", p.part, p.board))
                    .collect();
                print!(
                    ", hottest {:.2} °C ± {:.2} %, {}",
                    h.hottest[0].celsius,
                    h.error * 100.0,
                    parts.join(", ")
                );
            }
            println!();
        };
        if let Err(e) = solver.solve(&setup, study, &Aim::default(), &Control::default(), show) {
            println!("  {e:#?}");
            continue;
        }
        if let Demand::Amps(a) = &mut setup.loads[0].draws {
            *a *= 1.5;
        }
        setup.parts[0].watts *= 1.5;
        let t = Instant::now();
        let quick = Aim {
            squares: 0,
            ..Aim::default()
        };
        if solver.solve(&setup, study, &quick, &Control::default(), show).is_ok() {
            println!("  changed a load: {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
        }
    }
}
