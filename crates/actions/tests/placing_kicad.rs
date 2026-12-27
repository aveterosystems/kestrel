//! Real boards of 80 to 300 parts, as their designers placed them and as we do, both routed by our router. Needs KiCad
//! and the corpus: `cargo test --release -p ecad-actions --test placing_kicad -- --ignored --nocapture`.
//!
//! All parts but the connectors, the mounting holes and what is joined to nothing are thrown off. Nothing else of the
//! layout is given but the outline, and the side of each part, which we don't choose. Areas over less than a third of
//! the board go too, on both, as they were drawn round the parts where the designer had them.
//!
//! - `ONLY=video,issue5102` looks at boards with one of these words in their name
//! - `WHO=designer` or `WHO=ours` does one of the two
//! - `ROUTE=0` only places, and `ROUTE_TRIES=1` routes in fewer goes
//! - `PLACE_OUT` is where the boards go, and a line with the figures of each

#[path = "../../place/tests/bench/demos.rs"]
#[allow(dead_code)]
mod demos;
mod laid_out;

use std::io::Write;
use std::time::Instant;

use demos::{Demo, out};
use ecad_actions::{Draft, Start, Watch, find};
use ecad_kicad::load_schematic;
use ecad_model::{Board, Schematic};
use laid_out::{Figures, only_large_areas};
use serde_json::json;

/// By the folder of the corpus they are in, the smallest first.
const BOARDS: [&str; 10] = [
    "qa/data/pcbnew/connect/connect",
    "qa/data/pcbnew/issue5102",
    "demos/stickhub/StickHub",
    "demos/cm5_minima/CM5_MINIMA_3",
    "demos/multichannel/multichannel_mixer",
    "qa/data/pcbnew/issue11814",
    "demos/kit-dev-coldfire-xilinx_5213/kit-dev-coldfire-xilinx_5213",
    "demos/video/video",
    "qa/data/pcbnew/issue8909",
    "demos/tiny_tapeout/tinytapeout-demo",
];

#[test]
#[ignore = "needs KiCad and the corpus, and takes hours"]
fn large_boards_against_their_designers() {
    let word = |name: &str| std::env::var(name).unwrap_or_default();
    let (only, who) = (word("ONLY"), word("WHO"));
    println!("{}", Figures::HEAD);
    for name in BOARDS {
        if !only.split(',').any(|word| name.contains(word)) {
            continue;
        }
        let demo = Demo::read(demos::boards::corpus().join("kicad").join(format!("{name}.kicad_pcb")));
        let schematic = load_schematic(&demo.path.with_extension("kicad_sch"))
            .map_or_else(|_| Schematic::default(), |loaded| loaded.schematic);
        let bare = only_large_areas(&demo.bare());
        for (own, placed) in [("designer", Ok((bare.clone(), 0.0))), ("ours", Err(()))] {
            if !who.is_empty() && who != own {
                continue;
            }
            let (board, seconds) = placed.unwrap_or_else(|()| place(&demo, &bare, &schematic));
            let figures = Figures::of(&demo, &board, &schematic, own, seconds);
            println!("{figures}");
            let file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(out().join("figures.tsv"));
            writeln!(file.unwrap(), "{figures}").unwrap();
        }
    }
}

/// Throws the parts off and places them as the window and the assistant do.
fn place(demo: &Demo, bare: &Board, schematic: &Schematic) -> (Board, f64) {
    // Where the designer let a part hang over others there is no room for it here, so it stays.
    let mut stays: Vec<u32> = Vec::new();
    loop {
        let start = Start {
            board: demo.thrown_off(bare, &stays),
            schematic: schematic.clone(),
            settings: demo.settings.clone(),
            ..Start::default()
        };
        let mut draft = Draft::new(start).unwrap();
        let started = Instant::now();
        let done = draft.take(find("place_parts").unwrap(), &json!({}), Watch::default());
        let seconds = started.elapsed().as_secs_f64();
        let why = match done {
            Ok(done) => {
                done.left
                    .iter()
                    .for_each(|need| println!("{}: missed: {need}", demo.name));
                return (draft.board().clone(), seconds);
            }
            Err(why) => why,
        };
        let name = why
            .strip_prefix("No room for ")
            .and_then(|rest| rest.split(". ").next());
        let part = name.and_then(|name| bare.footprints.iter().position(|f| f.reference() == name));
        let part = part.unwrap_or_else(|| panic!("{}: {why}", demo.name)) as u32;
        assert!(!stays.contains(&part), "{why}");
        println!("{}: {why} It stays.", demo.name);
        stays.push(part);
    }
}
