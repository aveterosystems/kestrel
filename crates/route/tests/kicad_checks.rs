//! What KiCad's own program makes of real boards after teardrops, stitching, shielding and tidying, filled by our
//! filler and saved. Needs KiCad and the corpus:
//! `cargo test --release -p ecad-route --test kicad_checks -- --ignored --nocapture --test-threads=1`.
//! `ROUTE_BOARD=video` looks at boards with that word in their path alone.

#[path = "../../check/tests/boards/mod.rs"]
mod boards;
mod kicad_trial;

use std::collections::BTreeMap;
use std::sync::Arc;

use boards::{corpus, draw};
use ecad_edit::History;
use ecad_kicad::{load_board, load_settings};
use ecad_model::*;
use ecad_rules::{ItemId, Rules};
use kicad_trial::{Trial, faults, new_faults, resaved_by_kicad};

#[test]
#[ignore = "needs KiCad and the corpus"]
fn kicad_keeps_our_teardrops_and_finds_no_new_faults() {
    let mut wrong = Vec::new();
    for trial in Trial::all() {
        let name = trial.path.file_stem().unwrap().to_string_lossy().into_owned();
        let work = ecad_route::add_teardrops(&trial.loaded.board, None, &trial.settings.teardrops);
        let board = trial.after(&work.command);
        let before = faults(&trial.save(&trial.loaded.board, "before"));
        let saved = trial.save(&board, "after");
        let after = faults(&saved);
        let ours = board.zones.iter().filter(|z| z.teardrop).count();
        let theirs = resaved_by_kicad(&saved);
        let kept = theirs.zones.iter().filter(|z| z.teardrop).count();
        let enabled = |b: &Board| {
            let pads = b
                .footprints
                .iter()
                .flat_map(|f| &f.pads)
                .filter(|p| p.teardrop.enabled)
                .count();
            pads + b.vias.iter().filter(|v| v.teardrop.enabled).count()
        };
        // KiCad puts areas in an order of its own.
        let outlines = |b: &Board| -> Vec<(u32, Polygon)> {
            let mut all: Vec<_> = b
                .zones
                .iter()
                .filter(|z| z.teardrop)
                .map(|z| (z.priority, z.outline.clone()))
                .collect();
            all.sort();
            all
        };
        println!(
            "{name}: {} pads and vias, {} teardrops, KiCad kept {kept}; faults before {before:?}, after {after:?}",
            work.spots, work.added
        );
        let more = new_faults(&before, &after);
        if !more.is_empty() {
            wrong.push(format!("{name}: {more:?}"));
        }
        let (same_on, same_outlines) = (
            enabled(&theirs) == enabled(&board),
            outlines(&theirs) == outlines(&board),
        );
        if kept != ours || !same_on || !same_outlines {
            wrong.push(format!(
                "{name}: KiCad read {kept} of {ours} teardrops back, {same_on} {same_outlines}"
            ));
        }
        assert!(work.added > 0, "{name}");
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
#[ignore = "needs KiCad and the corpus"]
fn tidying_leaves_kicad_nothing_new_to_find() {
    let mut wrong = Vec::new();
    for trial in Trial::all() {
        let name = trial.path.file_stem().unwrap().to_string_lossy().into_owned();
        let tidy = ecad_route::tidy_tracks(&trial.loaded.board, Default::default());
        let mut kinds = BTreeMap::new();
        for done in &tidy.done {
            *kinds.entry(format!("{:?}", done.kind)).or_insert(0) += 1;
        }
        let Some(command) = tidy.command else {
            println!("{name}: nothing to tidy");
            continue;
        };
        let board = trial.after(&command);
        let before = faults(&trial.save(&trial.loaded.board, "before"));
        let after = faults(&trial.save(&board, "after"));
        println!(
            "{name}: {kinds:?}, tracks {} -> {}; faults before {before:?}, after {after:?}",
            trial.loaded.board.tracks.len(),
            board.tracks.len()
        );
        let more = new_faults(&before, &after);
        if !more.is_empty() {
            wrong.push(format!("{name}: {more:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The boards of KiCad's own test of its cleaner, `qa/tests/pcbnew/test_tracks_cleaner.cpp`, with the choices it
/// makes and how many things KiCad finds to tidy. Those that need choices we do not have are left out.
const KICAD_CLEANER_CASES: [(&str, ecad_route::Tidying, usize); 3] = [
    ("issue2904", tidying(false, false, true), 9),
    ("issue10916", tidying(false, true, false), 0),
    ("issue19574", tidying(false, true, false), 2),
];

const fn tidying(vias: bool, tracks: bool, dangling: bool) -> ecad_route::Tidying {
    ecad_route::Tidying { vias, tracks, dangling }
}

#[test]
#[ignore = "needs the corpus"]
fn tidying_finds_what_kicads_own_test_of_its_cleaner_expects() {
    let mut wrong = Vec::new();
    for (name, what, expected) in KICAD_CLEANER_CASES {
        let path = corpus()
            .join("kicad/qa/data/pcbnew")
            .join(name)
            .with_extension("kicad_pcb");
        let loaded = load_board(&path).unwrap();
        let settings = load_settings(&path, &loaded).unwrap();
        // As the test of KiCad fills the areas first.
        let mut board = loaded.board.clone();
        let filled = ecad_fill::fill(Rules::new(&board, &settings, draw), &Default::default()).unwrap();
        for (n, zone) in Arc::make_mut(&mut board.zones).iter_mut().enumerate() {
            Arc::make_mut(zone).fills = filled.fills(ItemId::Zone(n as u32));
        }
        let tidy = ecad_route::tidy_tracks(&board, what);
        let kinds: Vec<_> = tidy
            .done
            .iter()
            .map(|d| (d.kind, to_mm(d.at.x), to_mm(d.at.y)))
            .collect();
        println!("{name}: {} found, KiCad finds {expected}: {kinds:?}", tidy.done.len());
        if tidy.done.len() != expected {
            wrong.push(format!("{name}: {} found, KiCad finds {expected}", tidy.done.len()));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// KiCad's other test of its cleaner: after tidying everything, its design rule check finds nothing unconnected.
#[test]
#[ignore = "needs KiCad and the corpus"]
fn tidying_kicads_test_board_leaves_nothing_unconnected() {
    let trial = Trial::read(&corpus().join("kicad/qa/data/pcbnew/issue4257.kicad_pcb"));
    let tidy = ecad_route::tidy_tracks(&trial.loaded.board, Default::default());
    let board = tidy
        .command
        .as_ref()
        .map_or_else(|| trial.loaded.board.clone(), |c| trial.after(c));
    let found = faults(&trial.save(&board, "after"));
    println!("issue4257: {} tidied, faults after {found:?}", tidy.done.len());
    assert_eq!(found.get("unconnected_items"), None);
}

/// The largest filled area of the net with areas on the most layers, as ground usually is.
fn largest_area(board: &Board) -> Option<u32> {
    let size = |zone: &Zone| zone.fills.iter().map(|f| ring_area(&f.outline)).sum::<f64>();
    let areas = board
        .zones
        .iter()
        .enumerate()
        .filter(|(_, z)| z.keepout.is_none() && !z.teardrop && !z.fills.is_empty());
    let rank = |zone: &Zone| (layers_of_net(board, zone.net), size(zone));
    areas
        .max_by(|a, b| rank(a.1).partial_cmp(&rank(b.1)).unwrap())
        .map(|(n, _)| n as u32)
}

fn layers_of_net(board: &Board, net: NetId) -> usize {
    let of_net = board.zones.iter().filter(|z| z.net == net && z.keepout.is_none());
    of_net
        .flat_map(|z| z.fills.iter().map(|f| f.layer))
        .collect::<std::collections::BTreeSet<_>>()
        .len()
}

/// The board with a copy of an area on the other outer layer, as stitching joins one side to the other.
fn on_both_sides(board: &Board, area: u32) -> Board {
    let mut board = board.clone();
    let copper: Vec<LayerId> = (0..board.layers.len() as u8)
        .map(LayerId)
        .filter(|&l| matches!(board.layers[l.0 as usize].kind, LayerKind::Copper(_)))
        .collect();
    let (Some(&top), Some(&bottom)) = (copper.first(), copper.last()) else {
        return board;
    };
    let zone = &board.zones[area as usize];
    let other = if zone.layers.contains(top) { bottom } else { top };
    let copy = Zone {
        layers: std::iter::once(other).collect(),
        fills: Vec::new(),
        uuid: 0,
        src: None,
        ..(**zone).clone()
    };
    Arc::make_mut(&mut board.zones).push(Arc::new(copy));
    board
}

fn ring_area(ring: &[Point]) -> f64 {
    let next = ring.iter().cycle().skip(1);
    ring.iter()
        .zip(next)
        .map(|(a, b)| a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64)
        .sum::<f64>()
        .abs()
        / 2.0
}

fn world_of(trial: &Trial, board: &Board) -> Arc<ecad_route::World> {
    Arc::new(ecad_route::World::new(Arc::new(Rules::new(
        board,
        &trial.settings,
        draw,
    ))))
}

/// Stitches the largest area of each board, and shields every track of the net with the longest track with the
/// area's net, and asks KiCad's design rule check whether anything is now too close.
#[test]
#[ignore = "needs KiCad and the corpus"]
fn stitching_and_shielding_leave_kicad_nothing_new_to_find() {
    for trial in Trial::all() {
        let name = trial.path.file_stem().unwrap().to_string_lossy().into_owned();
        let Some(area) = largest_area(&trial.loaded.board) else {
            println!("{name}: no filled area");
            continue;
        };
        let board = &trial.loaded.board;
        let board = &trial.filled(&if layers_of_net(board, board.zones[area as usize].net) > 1 {
            board.clone()
        } else {
            on_both_sides(board, area)
        });
        let world = world_of(&trial, board);
        let net = board.zones[area as usize].net;
        let rows = ecad_route::ViaRows {
            net: Some(net),
            pitch: 2 * MM,
            size: None,
        };
        let stitched = ecad_route::stitch_vias(&world, ecad_edit::Item::Zone(area), &rows).unwrap();
        let longest = board
            .tracks
            .iter()
            .filter(|t| t.net != net)
            .max_by_key(|t| track_length(t));
        let chosen: Vec<_> = longest
            .map(|l| {
                board
                    .tracks
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| t.net == l.net)
                    .map(|(n, _)| ecad_edit::Item::Track(n as u32))
                    .collect()
            })
            .unwrap_or_default();
        let shielded = ecad_route::shield_tracks(&world, &chosen, &rows).unwrap();
        let before = faults(&trial.save(board, "before"));
        for (what, done) in [("stitched", &stitched), ("shielded", &shielded)] {
            let Some(command) = &done.command else {
                println!("{name}: nothing {what}");
                continue;
            };
            let mut history = History::new(board.clone());
            history.apply(command).unwrap();
            let saved = trial.save(history.board(), what);
            let after = faults(&saved);
            let new = new_faults(&before, &after);
            println!(
                "{name}: {what} {} vias, net {}; new faults {new:?}",
                done.vias.len(),
                net.0
            );
            if !new.is_empty() {
                let report = std::fs::read_to_string(saved.with_extension("json")).unwrap();
                println!("{report}");
            }
            assert!(new.is_empty(), "{name} {what}: {new:?}");
        }
    }
}

fn track_length(track: &Track) -> i64 {
    match track.shape {
        TrackShape::Line { start, end } => start.distance(end) as i64,
        TrackShape::Arc(arc) => arc.start.distance(arc.end) as i64,
    }
}
