//! Our filling beside KiCad's, on the boards of the corpus.
//!
//! `RAYON_NUM_THREADS=2 cargo test -p ecad-fill --release -- --ignored --nocapture beside_kicad`

mod support;

use std::collections::BTreeMap;
use std::time::Instant;

use clipper2_rust::ClipType;
use ecad_fill::AreaId;
use ecad_model::{LayerId, Point, ZoneFill};
use support::compare::{Difference, combine, difference, paths};
use support::holes::poured_over;
use support::{Case, refilled_boards};

/// The fills of every area by layer: whose they are, and what KiCad and we make of it.
fn by_part(case: &Case) -> BTreeMap<(AreaId, u8), (Vec<ZoneFill>, Vec<ZoneFill>)> {
    let filled = case.fill();
    let mut parts: BTreeMap<_, (Vec<ZoneFill>, Vec<ZoneFill>)> = BTreeMap::new();
    let on_board = case.board.zones.iter().enumerate();
    let on_board = on_board.map(|(n, z)| (AreaId::on_board(n), z));
    let inside = case.board.footprints.iter().enumerate().flat_map(|(f, footprint)| {
        let areas = footprint.zones.iter().enumerate();
        areas.map(move |(n, z)| {
            let id = AreaId {
                footprint: Some(f as u32),
                index: n as u32,
            };
            (id, z)
        })
    });
    for (id, zone) in on_board.chain(inside).filter(|(_, z)| z.keepout.is_none()) {
        for layer in zone.layers.iter() {
            parts.entry((id, layer.0)).or_default();
        }
        for fill in &zone.fills {
            parts.entry((id, fill.layer.0)).or_default().1.push(fill.clone());
        }
        for fill in filled.fills(id) {
            parts.entry((id, fill.layer.0)).or_default().0.push(fill);
        }
    }
    parts
}

#[test]
#[ignore = "needs the corpus, and KiCad on the first run"]
fn beside_kicad() {
    println!("| Board | Parts | mm² | Apart, % | Less bare holes, % | Worst part, % | Furthest, mm | Seconds |");
    println!("|---|---|---|---|---|---|---|---|");
    let detail = std::env::var("ECAD_BOARD").is_ok_and(|b| !b.is_empty());
    let mut all = Difference::default();
    let mut close = 0;
    let boards = refilled_boards();
    for path in &boards {
        let Some(case) = Case::read(path) else { continue };
        let start = Instant::now();
        let parts = by_part(&case);
        let took = start.elapsed().as_secs_f64();
        let mut sum = Difference::default();
        let (mut worst, mut whole): (f64, f64) = (0.0, 0.0);
        for (&(id, layer), (ours, theirs)) in &parts {
            let (ours_whole, theirs_whole) = (paths(ours), paths(theirs));
            whole += difference(&ours_whole, &theirs_whole).apart;
            let holes = poured_over(&case, LayerId(layer));
            let less_holes = |fill| combine(ClipType::Difference, fill, &holes);
            let d = difference(&less_holes(&ours_whole), &less_holes(&theirs_whole));
            let share = 100.0 * d.apart / d.theirs.max(d.ours).max(1.0);
            worst = worst.max(share);
            if detail && (share > 0.02 || d.distance > 20_000.0) {
                let Point { x, y } = d.at;
                let zone = match id.footprint {
                    None => &case.board.zones[id.index as usize],
                    Some(f) => &case.board.footprints[f as usize].zones[id.index as usize],
                };
                println!(
                    "  {id:?} net {} priority {} {}: {share:.3} % of {:.3} mm² (ours {:.3}), {:.4} mm at {:.4} {:.4}, pieces {} and {}",
                    case.board.nets[zone.net.0 as usize].name,
                    zone.priority,
                    case.board.layers[layer as usize].name,
                    d.theirs / 1e12,
                    d.ours / 1e12,
                    d.distance / 1e6,
                    x as f64 / 1e6,
                    y as f64 / 1e6,
                    ours.len(),
                    theirs.len(),
                );
            }
            sum.theirs += d.theirs;
            sum.apart += d.apart;
            sum.distance = sum.distance.max(d.distance);
        }
        let share = 100.0 * sum.apart / sum.theirs.max(1.0);
        close += usize::from(share < 0.1);
        println!(
            "| {} | {} | {:.1} | {:.4} | {share:.4} | {worst:.3} | {:.4} | {took:.2} |",
            path.file_stem().unwrap().to_string_lossy(),
            parts.len(),
            sum.theirs / 1e12,
            100.0 * whole / sum.theirs.max(1.0),
            sum.distance / 1e6,
        );
        all.theirs += sum.theirs;
        all.apart += sum.apart;
    }
    println!(
        "{close} of {} boards within 0.1 % and {:.4} % of all copper apart, bare holes left out",
        boards.len(),
        100.0 * all.apart / all.theirs.max(1.0)
    );
}
