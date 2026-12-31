//! TRIAL: a board placed, routed and named by the same actions as in the window.
#[path = "../../place/tests/bench/demos.rs"]
#[allow(dead_code)]
mod demos;
#[allow(dead_code)]
mod laid_out;
use demos::Demo;
use ecad_actions::{Draft, Start, Watch, find};
use ecad_kicad::load_schematic;
use ecad_model::Schematic;
use laid_out::only_large_areas;
use serde_json::json;

#[test]
#[ignore = "trial"]
fn looks() {
    let demo = Demo::read(std::env::var("ZZ_BOARD").unwrap().into());
    let schematic =
        load_schematic(&demo.path.with_extension("kicad_sch")).map_or_else(|_| Schematic::default(), |l| l.schematic);
    let mut bare = if std::env::var("KEEP").is_ok() {
        demo.loaded.board.clone()
    } else {
        only_large_areas(&demo.bare())
    };
    // His texts are where his parts were.
    std::sync::Arc::make_mut(&mut bare.texts).clear();
    let mut stays: Vec<u32> = Vec::new();
    let mut draft = loop {
        let start = || Start {
            board: demo.thrown_off(&bare, &stays),
            schematic: schematic.clone(),
            settings: demo.settings.clone(),
            ..Start::default()
        };
        if std::env::var("HIS").is_ok() {
            let board = bare.clone();
            break Draft::new(Start { board, ..start() }).unwrap();
        }
        let mut draft = Draft::new(start()).unwrap();
        if let Ok(floor) = std::env::var("FLOOR") {
            let floor = serde_json::from_str(&std::fs::read_to_string(floor).unwrap()).unwrap();
            let done = draft.take(find("set_layout_needs").unwrap(), &floor, Watch::default());
            println!("FLOOR {:?}", done.map(|done| done.said));
        }
        let t = std::time::Instant::now();
        let Err(why) = draft.take(
            find("place_parts").unwrap(),
            &serde_json::from_str(&std::env::var("PLACE").unwrap_or("{}".into())).unwrap(),
            Watch::default(),
        ) else {
            println!("STEP place_parts {:.0} s", t.elapsed().as_secs_f64());
            break draft;
        };
        let name = why
            .strip_prefix("No room for ")
            .and_then(|rest| rest.split(". ").next())
            .unwrap_or_else(|| panic!("{why}"));
        println!("STAYS {name}");
        let part = bare.footprints.iter().position(|f| f.reference() == name).unwrap() as u32;
        stays.push(part);
    };
    let steps = std::env::var("STEPS").unwrap_or(r#"[["route_nets",{"supply_areas":true}],["place_names",{}]]"#.into());
    let steps: Vec<(String, serde_json::Value)> = serde_json::from_str(&steps).unwrap();
    for (name, given) in steps {
        let t = std::time::Instant::now();
        match draft.take(find(&name).unwrap(), &given, Watch::default()) {
            Ok(done) => println!(
                "OPEN {}\nSTEP {name} {:.0} s: {} LEFT {:?}",
                ecad_actions::Size::of(draft.board()).open,
                t.elapsed().as_secs_f64(),
                done.said,
                done.left
            ),
            Err(why) => println!("STEP {name} FAILED: {why}"),
        }
    }
    let _ = json!({});
    println!("SAVED {}", demo.save(draft.board(), "looks").display());
}
