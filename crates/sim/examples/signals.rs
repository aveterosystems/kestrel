//! Lists where the signals of a board lose the most power by changing layer.
//! Run with `cargo run --release -p ecad-sim --example signals 50 board.kicad_pcb`, where 50 is how many
//! picoseconds an edge takes from 20 to 80 %.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::time::Instant;

use ecad_model::{Board, NetId, to_mm};
use ecad_sim::impedance::is_line;
use ecad_sim::signals::{Edge, LayerChange, Review, Signal, Unknown};
use rayon::prelude::*;

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(picoseconds) = args.next().and_then(|p| p.parse::<f64>().ok()) else {
        return println!("signals <picoseconds> <board.kicad_pcb>...");
    };
    let edge = Edge {
        rise: picoseconds * 1e-12,
    };
    for file in args {
        println!("{file}");
        match ecad_kicad::load_board(Path::new(&file)) {
            Ok(loaded) => show(&loaded.board, edge),
            Err(e) => println!("  {e}"),
        }
    }
}

fn show(board: &Board, edge: Edge) {
    let start = Instant::now();
    let review = match Review::new(board) {
        Ok(review) => review,
        Err(problems) => return problems.iter().for_each(|p| println!("  {}", p.text)),
    };
    let supplies = supplies(board);
    let mut signals: Vec<Signal> = Vec::new();
    for track in board
        .tracks
        .iter()
        .filter(|t| t.net != NetId::NONE && !supplies.contains(&t.net))
    {
        let signal = Signal::of(board, track.net);
        if !signals.contains(&signal) && is_line(board, track.net) {
            signals.push(signal);
        }
    }
    let found = signals.par_iter().flat_map(|s| review.layer_changes(s.net, edge));
    let mut found: Vec<LayerChange> = found.collect();
    let seconds = start.elapsed().as_secs_f64();
    println!(
        "  {} signals, {} layer changes, {seconds:.1} s",
        signals.len(),
        found.len()
    );
    let mut unknown: BTreeMap<String, usize> = BTreeMap::new();
    for reason in found.iter().filter_map(|c| c.lost.err()) {
        *unknown.entry(say(board, reason)).or_default() += 1;
    }
    unknown
        .iter()
        .for_each(|(why, count)| println!("  {count:5} cannot tell: {why}"));
    found.retain(|c| c.lost.is_ok_and(|l| l.most >= 0.01));
    found.sort_by(|a, b| most(b).total_cmp(&most(a)));
    println!("  {:5} may lose 1 % or more", found.len());
    for change in found.iter().take(25) {
        let names: Vec<&str> = change.vias.iter().map(|&v| name(board, board.vias[v].net)).collect();
        let [from, to] = change.layers.map(|l| &*board.layers[l.0 as usize].name);
        let lost = change.lost.map_or((0.0, 0.0), |l| (l.least * 100.0, l.most * 100.0));
        println!(
            "        {:5.1} to {:4.1} %  {:8.2} {:8.2}  {from} to {to}  {}",
            lost.0,
            lost.1,
            to_mm(change.at.x),
            to_mm(change.at.y),
            names.join(" and ")
        );
    }
}

fn most(change: &LayerChange) -> f64 {
    change.lost.map_or(0.0, |l| l.most)
}

fn name(board: &Board, net: NetId) -> &str {
    board.nets.get(net.0 as usize).map_or("", |n| &n.name)
}

fn say(board: &Board, reason: Unknown) -> String {
    match reason {
        Unknown::NoPlane => "no plane beside the via".into(),
        Unknown::Broken(layer) => format!("the plane on {} is broken there", board.layers[layer.0 as usize].name),
        Unknown::OtherNet(a, b) => {
            let mut names = [name(board, a), name(board, b)];
            names.sort_unstable();
            format!("from {} to {}", names[0], names[1])
        }
        Unknown::TooQuick => "the edge is quicker than what this was checked for".into(),
        Unknown::OutOfReach => "beyond what can be worked out".into(),
    }
}

/// Nets that at least two capacitors tie to a filled area, as those of a supply.
fn supplies(board: &Board) -> HashSet<NetId> {
    let filled: HashSet<NetId> = board.zones.iter().map(|z| z.net).collect();
    let mut count: BTreeMap<NetId, usize> = BTreeMap::new();
    for part in board.footprints.iter() {
        let reference = part.properties.iter().find(|p| &*p.name == "Reference");
        let [a, b] = part.pads.as_slice() else { continue };
        if reference.is_some_and(|r| r.value.starts_with('C')) {
            for (one, other) in [(a.net, b.net), (b.net, a.net)] {
                if filled.contains(&other) {
                    *count.entry(one).or_default() += 1;
                }
            }
        }
    }
    count.into_iter().filter(|c| c.1 > 1).map(|c| c.0).collect()
}
