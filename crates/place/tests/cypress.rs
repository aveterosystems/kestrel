//! The open benchmark of the paper on Cypress, and how its figures compare.
//!
//! `git clone https://github.com/NVlabs/Cypress ~/.cache/ecad-placement/cypress`, then
//! `cargo test --release -p ecad-place --test cypress -- --ignored --nocapture`. `DESIGNS=1,7` looks at those alone,
//! `TRIES=64` starts so often, `SEED=2` from there and `SPACING=3` keeps parts so many units apart.
//! Otherwise they keep as far apart as those in the published layout of the same design do, as wires are shorter the
//! closer the parts are.

mod bench;

use bench::bookshelf::{Design, UNIT, board, published, read, room_kept};
use bench::paper::{Pins, TABLE, crossings, pins, wire_length};
use bench::{no_text, number};
use ecad_model::*;
use ecad_place::*;
use ecad_rules::Rules;

#[test]
#[ignore = "needs the benchmark of the paper"]
fn wires_and_crossings_against_the_paper() {
    let only = std::env::var("DESIGNS").unwrap_or_default();
    println!("     |  paper          | published, measured here  | here                      |      |");
    println!("     |  wires crossings|  wires crossings (count)  |  wires crossings (count)  | room | seconds");
    let mut better = [0; 3];
    for design_number in 1..=10 {
        if !only.is_empty() && !only.split(',').any(|n| n == design_number.to_string()) {
            continue;
        }
        let design = read(design_number);
        let theirs = published(design_number).expect("the layout of the paper");
        let spacing = number("SPACING", room_kept(&theirs) as usize) as Nm;
        let theirs = pins(&theirs);
        let started = std::time::Instant::now();
        let ours = lay_out(&design, spacing);
        let seconds = started.elapsed().as_secs_f64();
        let paper = TABLE[design_number - 1][3].unwrap();
        let theirs = (wire_length(&theirs), crossings(&theirs));
        let (wires, crossed) = (wire_length(&ours), crossings(&ours));
        println!(
            "S{design_number:<3} | {:6.0} {:8.1} | {:6.0} {:8.1} ({:5}) | {wires:6.0} {:8.1} ({:5}) | {spacing:4} | {seconds:.1}",
            paper.0, paper.1, theirs.0, theirs.1.0, theirs.1.1, crossed.0, crossed.1
        );
        better[0] += usize::from(wires <= paper.0);
        better[1] += usize::from(crossed.0 <= theirs.1.0);
        better[2] += usize::from(crossed.0 <= paper.1);
    }
    println!(
        "Better: {} by wires, {} by crossings as measured here, {} by those in the paper",
        better[0], better[1], better[2]
    );
}

/// The best layout, as the pins of each net.
fn lay_out(design: &Design, spacing: Nm) -> Pins {
    let board = board(design);
    let rules = Rules::new(&board, &DesignSettings::default(), no_text);
    let request = Request {
        which: Which::Outside,
        tries: number("TRIES", 24),
        seed: number("SEED", 1) as u64,
        spacing: spacing * UNIT,
        grid: UNIT / 10,
        ..Request::new(&rules)
    };
    let layouts = place(&request, &Progress::default()).unwrap_or_else(|e| panic!("{e}"));
    let best = &layouts[0];
    println!(
        "score {:.1}, {:.2} crowded",
        best.measures.score, best.measures.crowding
    );
    assert_eq!(best.measures.overlaps, 0);
    assert_eq!(best.places.len(), design.nodes.len());
    let after = best.command().on(&board).expect("a board").board;
    if let Ok(path) = std::env::var("BOXES") {
        let size = |n: usize| Point::new(design.nodes[n].size.0 * UNIT, design.nodes[n].size.1 * UNIT);
        let line = |n: usize| {
            let part = &after.footprints[n];
            let r = Rect::around([part.place.at, part.place.apply(size(n))]);
            format!("{:?} {} {} {} {}\n", part.side, r.min.x, r.min.y, r.max.x, r.max.y)
        };
        std::fs::write(path, (0..design.nodes.len()).map(line).collect::<String>()).unwrap();
    }
    let mut next = vec![0; design.nodes.len()];
    let mut pins: Pins = Vec::new();
    for net in &design.nets {
        let pin = |&(node, _, _): &(usize, f64, f64)| {
            let part = &after.footprints[node];
            let at = part.place.apply(part.pads[next[node]].at);
            next[node] += 1;
            (
                at.x as f64 / UNIT as f64,
                at.y as f64 / UNIT as f64,
                design.nodes[node].is_below,
            )
        };
        pins.push(net.iter().map(pin).collect());
    }
    pins
}
