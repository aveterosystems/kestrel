//! Real boards: everything but connectors and mounting holes is thrown off and placed again, and the result compared
//! with what the designer did.
//!
//! `cargo test --release -p ecad-place --test demos -- --ignored --nocapture`. `ONLY=video,pic` looks at boards with
//! one of these words in their name, `TRIES=64` starts so often. The boards go to `~/.cache/ecad-placement/out`, or to
//! `PLACE_OUT`.

mod bench;

use bench::demos::{BOARDS, Demo, capacitors, capacitors_near, faults};
use bench::number;
use ecad_model::*;
use ecad_place::*;

#[test]
#[ignore = "needs the KiCad corpus and KiCad"]
fn real_boards_against_their_designers() {
    let only = std::env::var("ONLY").unwrap_or_default();
    let mut new_faults = Vec::new();
    println!(
        "board | parts moved | wires, mm: designer, here | crossings | crowding | capacitors within 5 mm of a supply pin | seconds"
    );
    for name in BOARDS
        .into_iter()
        .filter(|name| only.split(',').any(|word| name.contains(word)))
    {
        let demo = Demo::load(name);
        let bare = demo.bare();
        let thrown = demo.thrown_off(&bare);
        let is_moved = |part: u32| thrown.footprints[part as usize].place != bare.footprints[part as usize].place;
        let wishes = capacitors(&bare, is_moved);
        let designer = measure(&demo.rules(&bare), &wishes).expect("figures");
        let rules = demo.rules(&thrown);
        let request = Request {
            which: Which::Outside,
            wishes,
            tries: number("TRIES", 12),
            seed: number("SEED", 1) as u64,
            ..Request::new(&rules)
        };
        let started = std::time::Instant::now();
        let layouts = match place(&request, &Progress::default()) {
            Ok(layouts) => layouts,
            Err(e) => {
                println!("{name}: {e}");
                continue;
            }
        };
        let seconds = started.elapsed().as_secs_f64();
        let placed = layouts[0].command().on(&thrown).expect("a board").board;
        let ours = &layouts[0].measures;
        let near = |board: &Board| {
            let (near, all) = capacitors_near(board, mm(5.0));
            format!("{near} of {all}")
        };
        println!(
            "{} | {} | {:.0} {:.0} | {} {} | {:.2} {:.2} | {} and {} | {seconds:.1}",
            demo.name,
            layouts[0].places.len(),
            to_mm(designer.wire_length),
            to_mm(ours.wire_length),
            designer.crossings,
            ours.crossings,
            designer.crowding,
            ours.crowding,
            near(&bare),
            near(&placed),
        );
        let (before, after) = (demo.save(&bare, "designer"), demo.save(&placed, "placed"));
        for ((kind, before), (_, after)) in faults(&before).into_iter().zip(faults(&after)) {
            if after > 0 || before > 0 {
                println!("    {kind}: {before} and {after}");
            }
            if ours.overlaps > 0 || after > before {
                new_faults.push(format!("{name}: {kind} {before} and {after}"));
            }
        }
    }
    println!("{new_faults:#?}");
}
