//! Routes all open nets of boards, saves the boards, and says what came out.
//!
//! `cargo run --release -p ecad-route --example route_nets -- <folder to save in> <board>...`
//!
//! Each board gives a line with its name, the connections wanted and left open, the length, the vias and the
//! seconds, with tabs between them. `ROUTE_TRIES` says how many goes there are at each, and `ROUTE_LAYERS` which copper
//! layers tracks may be laid on, such as "F.Cu B.Cu". `ROUTE_MINUTES` is the time limit, and usually there is none.

#[path = "../../check/tests/boards/mod.rs"]
mod boards;

use std::error::Error;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ecad_edit::History;
use ecad_kicad::{load_board, load_settings, write_board};
use ecad_model::LayerId;
use ecad_route::{ManyOptions, Watch, World, route_nets};
use ecad_rules::{ItemId, Rules};

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().ok_or("a folder to save in, then boards")?;
    for board in arguments {
        route(Path::new(&board), Path::new(&folder)).unwrap_or_else(|error| println!("{board}\t{error}"));
    }
    Ok(())
}

fn route(path: &Path, folder: &Path) -> Result<(), Box<dyn Error>> {
    let loaded = load_board(path)?;
    let settings = load_settings(path, &loaded)?;
    let started = Instant::now();
    let rules = Rules::new(&loaded.board, &settings, boards::draw);
    let world = Arc::new(World::new(Arc::new(rules)));
    let mut options = ManyOptions::default();
    if let Some(tries) = std::env::var("ROUTE_TRIES").ok().and_then(|tries| tries.parse().ok()) {
        options.tries = tries;
    }
    if let Some(minutes) = std::env::var("ROUTE_MINUTES")
        .ok()
        .and_then(|minutes| minutes.parse::<f64>().ok())
    {
        options.time = Duration::try_from_secs_f64(60.0 * minutes).ok();
    }
    if let Ok(names) = std::env::var("ROUTE_LAYERS") {
        let is_named = |layer: &LayerId| {
            names
                .split_whitespace()
                .any(|name| name == &*loaded.board.layers[layer.0 as usize].name)
        };
        options.layers = loaded.board.copper().filter(is_named).collect();
    }
    let many = route_nets(&world, &options, Watch::default()).ok_or("stopped")?;
    let seconds = started.elapsed().as_secs_f64();
    let mut history = History::new(loaded.board.clone());
    if let Some(command) = many.command() {
        history.apply(&command)?;
    }
    let mut board = history.board().clone();
    let filled = ecad_fill::fill(world.rules().after(&board), &Default::default()).ok_or("not filled")?;
    for (n, zone) in Arc::make_mut(&mut board.zones).iter_mut().enumerate() {
        Arc::make_mut(zone).fills = filled.fills(ItemId::Zone(n as u32));
    }
    // The boards of a benchmark all have the same file name, each in a folder of its own.
    let name = path
        .parent()
        .and_then(Path::file_name)
        .ok_or("no folder")?
        .to_string_lossy();
    let to = folder.join(format!("{name}.kicad_pcb"));
    std::fs::write(&to, write_board(&loaded, &board)?.to_bytes())?;
    for other in ["kicad_pro", "kicad_dru"] {
        let from = path.with_extension(other);
        if from.exists() {
            std::fs::copy(from, to.with_extension(other))?;
        }
    }
    let (length, vias) = many.size();
    let millimetres = length as f64 / 1e6;
    println!(
        "{name}\t{}\t{}\t{millimetres:.0}\t{vias}\t{:.1}\t{seconds:.1}",
        many.wanted,
        many.open.len(),
        many.work as f64 / 1e6
    );
    Ok(())
}
