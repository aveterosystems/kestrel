//! How long an edit takes on the largest board of the corpus. It only prints, as every computer differs:
//! `cargo test --release -p ecad-edit --test timing -- --ignored --nocapture`.

mod common;

use std::time::Instant;

use common::*;
use ecad_edit::*;
use ecad_kicad::write_board;
use ecad_model::*;

/// The middle and the longest of many goes, in milliseconds.
fn measure<T>(what: &str, goes: usize, mut work: impl FnMut(usize) -> T) {
    let mut times: Vec<f64> = (0..goes)
        .map(|n| {
            let start = Instant::now();
            // What was made is let go of within the time, as it has to be for every frame.
            drop(work(n));
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    times.sort_by(f64::total_cmp);
    println!("{what}: {:.3} ms, at most {:.3} ms", times[goes / 2], times[goes - 1]);
}

#[test]
#[ignore]
fn on_a_large_board() {
    let path = boards()
        .into_iter()
        .find(|p| p.ends_with("jetson-agx-thor-baseboard.kicad_pcb"))
        .unwrap();
    let loaded = load(&path);
    let b = &loaded.board;
    let largest = (0..b.footprints.len())
        .filter(|&n| !b.footprints[n].locked)
        .max_by_key(|&n| b.footprints[n].pads.len())
        .unwrap();
    println!(
        "{} parts, the largest with {} pads",
        b.footprints.len(),
        b.footprints[largest].pads.len()
    );
    let free = |i: &Item| !matches!(i, Item::Property(..)) && !i.is_locked(b);
    let all: Vec<Item> = all_items(b).into_iter().filter(free).collect();
    let of = |kind: fn(&Item) -> bool, count| all.iter().copied().filter(kind).take(count);
    let hundred = of(|i| matches!(i, Item::Footprint(_)), 100)
        .chain(of(|i| matches!(i, Item::Track(_)), 1000))
        .collect();
    let drag = |items: &[Item], n: usize| Command::Move {
        items: items.to_vec(),
        by: Point::new(n as Nm * 1000 + 1, 0),
    };
    let sets = [
        ("the largest part", vec![Item::Footprint(largest as u32)]),
        ("100 parts and 1000 tracks", hundred),
        ("everything that is not locked", all.clone()),
    ];
    for (name, items) in &sets {
        println!("{name}: {} items", items.len());
        measure("  preview of a move", 50, |n| drag(items, n).on(b).unwrap());
        measure("  preview of a turn", 50, |n| {
            let angle = 1.0 + n as f64;
            Command::Rotate {
                items: items.clone(),
                angle,
                about: Pivot::Point(Point::ZERO),
            }
            .on(b)
            .unwrap()
        });
        let mut h = History::new(b.clone());
        measure("  a move as a step", 10, |n| h.apply(&drag(items, n)).unwrap());
        measure("  taking it back", 10, |_| h.undo().unwrap());
        h.redo().unwrap();
        measure("  the file with it", 5, |_| {
            write_board(&loaded, h.board()).unwrap().to_bytes().len()
        });
    }
}
