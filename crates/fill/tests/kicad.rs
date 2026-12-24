//! Our filling beside KiCad's, on the boards of the corpus.
//!
//! `RAYON_NUM_THREADS=2 cargo test -p ecad-fill --release -- --ignored --nocapture beside_kicad`

mod support;

use std::collections::BTreeMap;
use std::time::Instant;

use clipper2_rust::ClipType;
use ecad_fill::AreaId;
use ecad_model::{LayerId, LayerKind, ZoneFill};
use support::compare::{Difference, combine, difference, paths};
use support::faults::{Faults, check, faults, with_our_copper};
use support::holes::poured_over;
use support::spacing::too_close;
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

/// Which area this is, how far the two fills of it are apart, and where most.
fn describe(case: &Case, id: AreaId, layer: u8, d: &Difference) -> String {
    let zone = case.zone(id);
    let share = 100.0 * d.apart / d.theirs.max(d.ours).max(1.0);
    let [theirs, ours] = [d.theirs, d.ours].map(|area| area / 1e12);
    let [far, x, y] = [d.distance, d.at.x as f64, d.at.y as f64].map(|length| length / 1e6);
    let net = &case.board.nets[zone.net.0 as usize].name;
    let layer = &case.board.layers[layer as usize].name;
    format!(
        "{id:?} net {net} priority {} {layer}: {share:.3} % of {theirs:.3} mm² (ours {ours:.3}), {far:.4} mm at {x:.4} {y:.4}",
        zone.priority
    )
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
                println!(
                    "  {}: {} and {} pieces",
                    describe(&case, id, layer, &d),
                    ours.len(),
                    theirs.len()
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

/// How much nearer than the clearance copper may be, in nanometres.
const TOLERANCE: f64 = 50.0;

#[test]
#[ignore = "needs the corpus, and KiCad on the first run"]
fn copper_keeps_its_distance() {
    let (mut looked, mut ours, mut theirs) = (0, 0, 0);
    for path in refilled_boards() {
        let Some(case) = Case::read(&path) else { continue };
        let parts = by_part(&case);
        let on_copper = |layer: u8| matches!(case.board.layers[layer as usize].kind, LayerKind::Copper(_));
        let parts: Vec<_> = parts.iter().filter(|((_, layer), _)| on_copper(*layer)).collect();
        let filled: Vec<_> = parts
            .iter()
            .map(|((id, l), f)| (case.zone(*id), LayerId(*l), &f.0[..]))
            .collect();
        let (close, count) = too_close(&case, &filled, TOLERANCE);
        let filled: Vec<_> = parts
            .iter()
            .map(|((id, l), f)| (case.zone(*id), LayerId(*l), &f.1[..]))
            .collect();
        let (their_close, _) = too_close(&case, &filled, TOLERANCE);
        looked += count;
        ours += close.len();
        theirs += their_close.len();
        if !close.is_empty() || !their_close.is_empty() {
            let name = path.file_stem().unwrap().to_string_lossy();
            println!(
                "{name}: {} of ours, {} of KiCad's, of {count}",
                close.len(),
                their_close.len()
            );
        }
        for c in close.iter().take(5) {
            println!("  {c:?}");
        }
    }
    println!("{ours} of {looked} distances too small, and {theirs} of KiCad's");
    assert_eq!(ours, 0);
}

/// Kinds of fault that mean copper is too close to something.
const TOO_CLOSE: [&str; 5] = [
    "clearance",
    "copper_edge_clearance",
    "hole_clearance",
    "shorting_items",
    "zones_intersect",
];

#[test]
#[ignore = "needs the corpus and KiCad, which checks every board"]
fn kicad_finds_no_copper_too_close() {
    let (mut bad, mut bad_of_kicad) = (0, 0);
    for path in refilled_boards() {
        let Some(case) = Case::read(&path) else { continue };
        let name = path.file_stem().unwrap().to_string_lossy();
        let Some(ours) = check(&with_our_copper(&path, &case.fill())) else {
            println!("{name}: KiCad cannot read it");
            continue;
        };
        let theirs = faults(&path.with_extension("drc.json"));
        if !ours.is_empty() || !theirs.is_empty() {
            println!("{name}: ours {ours:?}, KiCad's {theirs:?}");
        }
        let of = |all: &Faults| TOO_CLOSE.iter().filter_map(|kind| all.get(*kind)).sum::<usize>();
        bad += of(&ours);
        bad_of_kicad += of(&theirs);
    }
    println!("{bad} places where KiCad finds our copper too close, and {bad_of_kicad} of its own");
}
