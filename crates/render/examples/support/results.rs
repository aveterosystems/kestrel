//! Results of the solver on a demo board with made-up loads, painted as the app does.

#![allow(dead_code)]

use std::path::Path;

use ecad_model::*;
use ecad_render::{Painting, Scene, Square, Through};
use ecad_sim::*;

#[path = "../../../sim/tests/demo_boards/mod.rs"]
mod cases;

/// `what` is drop, current or heat.
pub fn paint(path: &Path, scene: &Scene, what: &str) -> Painting {
    let named = |c: &cases::Case| Path::new(c.file).file_name() == path.file_name();
    let case = cases::all()
        .into_iter()
        .find(named)
        .expect("a board with made-up loads");
    let board = cases::read(case.file);
    let study = if what == "heat" { Study::Both } else { Study::Power };
    let mut last = None;
    let keep = |r: &Results| last = Some(r.clone());
    let done = Solver::new(&board).solve(&case.setup, study, &Aim::default(), &Control::default(), keep);
    done.map_err(|e| format!("{e:?}")).expect("an answer");
    let results = last.expect("an answer");
    let net = board.net(&case.setup.sources[0].from.net).expect("the net");
    let heat = results.heat.iter().flat_map(|h| &h.maps);
    let power = results.power.iter().flat_map(|p| &p.maps);
    let maps: Vec<&Map> = if what == "heat" {
        heat.collect()
    } else {
        power.filter(|m| m.net == Some(net)).collect()
    };
    let values: Vec<Vec<[f64; 4]>> = maps
        .iter()
        .map(|m| match what {
            "current" => m.densities().iter().map(|d| d.map(f64::from)).collect(),
            "heat" => m.squares().map(|s| s.values).collect(),
            _ => m.squares().map(|s| s.values.map(|v| -v)).collect(),
        })
        .collect();
    let mut all: Vec<f64> = values.iter().flatten().flatten().copied().collect();
    all.sort_by(f64::total_cmp);
    let lo = all[0];
    let hi = all[((all.len() - 1) as f64 * if what == "current" { 0.995 } else { 1.0 }) as usize];
    println!(
        "{what} from {lo:.4} to {hi:.4}, {} squares on {} layers",
        all.len() / 4,
        maps.len()
    );
    let layer = |(i, m): (usize, &&Map)| {
        let through = match what {
            "heat" if maps[i + 1..].iter().any(|n| n.layer == m.layer) => Through::Board,
            "heat" => Through::Copper,
            _ => Through::Nets,
        };
        let square = |(s, v): (MapSquare, &[f64; 4])| Square {
            min: s.min,
            side: s.side,
            values: v.map(|v| ((v - lo) / (hi - lo).max(1e-12)) as f32),
        };
        (m.layer, through, m.squares().zip(&values[i]).map(square).collect())
    };
    let layers: Vec<(LayerId, Through, Vec<Square>)> = maps.iter().enumerate().map(layer).collect();
    for (l, through, s) in &layers {
        let least = s.iter().map(|s| s.side).fold(f64::MAX, f64::min) / 1e6;
        let most = s.iter().map(|s| s.side).fold(0.0, f64::max) / 1e6;
        println!(
            "  {} {through:?} {} squares of {least:.4} to {most:.3} mm",
            board.layers[l.0 as usize].name,
            s.len()
        );
    }
    let nets: &[NetId] = if what == "heat" { &[] } else { &[net] };
    scene.paint(nets, layers, if what == "heat" { 0.1 } else { 0.0 })
}
