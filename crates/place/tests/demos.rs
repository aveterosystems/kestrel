//! Real boards: everything but connectors and mounting holes is thrown off and placed again, and the result compared
//! with what the designer did.
//!
//! `cargo test --release -p ecad-place --test demos -- --ignored --nocapture`. `ONLY=video,pic` looks at boards with
//! one of these words in their name, `TRIES=64` starts so often. The boards go to `~/.cache/ecad-placement/out`, or to
//! `PLACE_OUT`.

mod bench;

use bench::demos::{BOARDS, Demo, capacitors, capacitors_near, faults, repeated_sheets};
use bench::number;
use ecad_model::*;
use ecad_place::*;

/// A board, what is wished of it, and what came out.
struct Placed {
    wishes: Vec<Wish>,
    layouts: Vec<Layout>,
    board: Board,
    seconds: f64,
}

#[test]
#[ignore = "needs the KiCad corpus and KiCad"]
fn real_boards_against_their_designers() {
    let only = std::env::var("ONLY").unwrap_or_default();
    let mut worse = Vec::new();
    println!(
        "board | parts moved | designer, here: wires, mm | crossings | crowding | score | supplied within 5 mm | s"
    );
    for name in BOARDS
        .into_iter()
        .filter(|name| only.split(',').any(|word| name.contains(word)))
    {
        let demo = Demo::load(name);
        let bare = demo.bare();
        let placed = lay_out(&demo, &bare).unwrap_or_else(|e| panic!("{name}: {e}"));
        report(&demo, &bare, &placed);
        let (before, after) = (demo.save(&bare, "designer"), demo.save(&placed.board, "placed"));
        for ((kind, before), (_, after)) in faults(&before).into_iter().zip(faults(&after)) {
            if after > 0 || before > 0 {
                println!("    {kind}: {before} and {after}");
            }
            if after > before {
                worse.push(format!("{name}: {kind} {before} and {after}"));
            }
        }
    }
    assert!(worse.is_empty(), "{worse:#?}");
}

fn lay_out(demo: &Demo, bare: &Board) -> Result<Placed, Error> {
    // Where the designer let a part hang over others, there is no room for it here, so it stays.
    let mut stays = Vec::new();
    loop {
        let thrown = demo.thrown_off(bare, &stays);
        let is_moved = |part: u32| thrown.footprints[part as usize].place != bare.footprints[part as usize].place;
        let mut wishes = capacitors(bare, is_moved);
        wishes.extend(repeated_sheets(bare, is_moved));
        let rules = demo.rules(&thrown);
        let request = Request {
            which: Which::Outside,
            wishes: wishes.clone(),
            tries: number("TRIES", 16),
            seed: number("SEED", 1) as u64,
            ..Request::new(&rules)
        };
        let started = std::time::Instant::now();
        match place(&request, &Progress::default()) {
            Err(Error::NoPlace { part, name }) => {
                println!("    {name} stays, as there is no room for it anywhere");
                stays.push(part);
            }
            layouts => {
                let layouts = layouts?;
                return Ok(Placed {
                    board: layouts[0].command().on(&thrown)?.board,
                    wishes,
                    layouts,
                    seconds: started.elapsed().as_secs_f64(),
                });
            }
        }
    }
}

fn report(demo: &Demo, bare: &Board, placed: &Placed) {
    let designer = measure(&demo.rules(bare), &placed.wishes).expect("figures");
    let ours = &placed.layouts[0].measures;
    let near = |board: &Board| capacitors_near(board, mm(5.0)).0;
    println!(
        "{} | {} | {:.0} {:.0} | {} {} | {:.2} {:.2} | {:.0} {:.0} | {} {} of {} | {:.1}",
        demo.name,
        placed.layouts[0].places.len(),
        to_mm(designer.wire_length),
        to_mm(ours.wire_length),
        designer.crossings,
        ours.crossings,
        designer.crowding,
        ours.crowding,
        designer.score,
        ours.score,
        near(bare),
        near(&placed.board),
        capacitors_near(bare, 0).1,
        placed.seconds,
    );
    assert_eq!(ours.overlaps, 0, "{}", demo.name);
}
