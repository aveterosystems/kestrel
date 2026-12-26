//! Fans out the 784-ball FPGA of a real board, after taking away the tracks and vias under it, and carries its nets
//! out on the inner signal layers. The design rule check must find nothing about what came.
//!
//! Run it with `cargo test --release -p ecad-route --test fanout_corpus -- --ignored --nocapture`.
//! `FANOUT_SAVE=folder` saves the project there twice, as `before` and `after`, for `kicad-cli pcb drc`.

mod replay;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use ecad_check::drc::Kind;
use ecad_model::*;
use ecad_route::fanout::Fanout;
use ecad_route::{Direction, FanoutOptions, Pattern, fan_out};
use replay::*;

#[test]
#[ignore = "needs the KiCad corpus"]
fn a_real_bga_fans_out_and_escapes_with_every_rule_kept() {
    let path = demos()
        .into_iter()
        .find(|p| p.ends_with("vme-wren.kicad_pcb"))
        .expect("vme-wren");
    let mut bench = Bench::load(&path);
    let part = bench
        .board
        .footprints
        .iter()
        .position(|f| f.reference() == "IC14")
        .expect("the FPGA");
    let before = without_routing_under(&bench.board, part);
    bench.go_to(before.clone());
    let layer = |name: &str| {
        bench
            .board
            .copper()
            .find(|&l| bench.board.layers[l.0 as usize].name.as_ref() == name)
    };
    let options = FanoutOptions {
        pads: Vec::new(),
        direction: Direction::Outward,
        pattern: Pattern::DogBone,
        via: bench.board.through_span().expect("copper"),
        // The board's own vias under the part are the smallest its rules allow there.
        size: Some((0, 0)),
        escape: ["In2.Cu", "In4.Cu", "In7.Cu", "In9.Cu"]
            .into_iter()
            .filter_map(layer)
            .collect(),
    };
    let world = bench.world();
    let fanout = timed(|| fan_out(&world, part, &options).expect("the part"));
    println!("Fanned out in {:.1} s", fanout.time.as_secs_f64());
    let fanout = fanout.result;
    tell(&fanout);
    let command = fanout.command().expect("something fanned out");
    // Escapes end beside the part, and vias not carried out wait under it, until the designer routes them on.
    let mut wrong = bench.lay(&command);
    let waiting = [Kind::DanglingTrack, Kind::DanglingVia];
    wrong.retain(|finding| !waiting.contains(&finding.kind));
    if let Some(folder) = std::env::var_os("FANOUT_SAVE") {
        save(&bench, &path, &before, &Path::new(&folder).join("before"));
        save(&bench, &path, &bench.board, &Path::new(&folder).join("after"));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(fanout.fanned() > 500, "only {} fanned out", fanout.fanned());
}

/// The board without the tracks and vias that end under the part, as if it had just been placed.
fn without_routing_under(board: &Board, part: usize) -> Board {
    let footprint = &board.footprints[part];
    let places = footprint.pads.iter().map(|p| footprint.place.apply(p.at));
    let under = Rect::around(places).grown(mm(1.5));
    let mut board = board.clone();
    let ends = |t: &Track| match t.shape {
        TrackShape::Line { start, end } => [start, end],
        TrackShape::Arc(arc) => [arc.start, arc.end],
    };
    Arc::make_mut(&mut board.tracks).retain(|t| !ends(t).iter().any(|&p| under.contains(p)));
    Arc::make_mut(&mut board.vias).retain(|v| !under.contains(v.at));
    board
}

fn tell(fanout: &Fanout) {
    let mut why_not = BTreeMap::new();
    let mut why_not_out = BTreeMap::new();
    for pad in &fanout.pads {
        match &pad.outcome {
            Err(why) => *why_not.entry(why.to_string()).or_insert(0) += 1,
            Ok(fanned) => {
                if let Some(Err(why)) = fanned.escape {
                    *why_not_out.entry(why.to_string()).or_insert(0) += 1;
                }
            }
        }
    }
    let in_pad = fanout
        .pads
        .iter()
        .filter(|p| matches!(&p.outcome, Ok(f) if f.in_pad))
        .count();
    println!(
        "{} pads asked for, {} fanned out ({in_pad} in the pad), {} escaped, {} tracks and {} vias",
        fanout.pads.len(),
        fanout.fanned(),
        fanout.escaped(),
        fanout.laid.tracks.len(),
        fanout.laid.vias.len()
    );
    println!("Not fanned out: {why_not:?}");
    println!("Fanned out, not escaped: {why_not_out:?}");
    let mut layers = BTreeMap::new();
    for pad in &fanout.pads {
        if let Ok(fanned) = &pad.outcome
            && let Some(Ok(layer)) = fanned.escape
        {
            *layers.entry(layer.0).or_insert(0) += 1;
        }
    }
    println!("Escaped on layers: {layers:?}");
}

/// Saves the project with this board, beside its own rules, so that `kicad-cli` checks it as KiCad would.
fn save(bench: &Bench, path: &Path, board: &Board, folder: &Path) {
    std::fs::create_dir_all(folder).expect("a folder to save to");
    let name = path.file_name().expect("a file name");
    for ending in ["kicad_pro", "kicad_dru"] {
        let from = path.with_extension(ending);
        if from.exists() {
            std::fs::copy(&from, folder.join(name).with_extension(ending)).expect("a copy");
        }
    }
    bench.save(board, &folder.join(name));
}
