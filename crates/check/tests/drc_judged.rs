//! Compares the checks with a slow and simple judge that shares no code for shapes with them, pair by pair.
//!
//! The boards of KiCad need the corpus: `cargo test --release -p ecad-check --test drc_judged -- --ignored --nocapture`.
//! `DRC_BOARD=video` looks at boards with that in their path alone.

mod boards;
mod dice;
mod judge;
mod random;
mod sketch;

use std::sync::Arc;

use boards::{corpus, draw};
use dice::Dice;
use ecad_check::drc::{Checked, Progress};
use ecad_model::{Board, NetId, Point};
use ecad_rules::Rules;

/// Moves, adds and removes a few things.
fn edit(board: &mut Board, centre: Point, dice: &mut Dice) {
    let copper: Vec<_> = board.copper().collect();
    let tracks = Arc::make_mut(&mut board.tracks);
    let count = tracks.len();
    tracks[dice.below(count)] = random::track(centre, &copper, dice);
    tracks.remove(dice.below(count));
    tracks.push(random::track(centre, &copper, dice));
    let vias = Arc::make_mut(&mut board.vias);
    let via = dice.below(vias.len());
    vias[via].at = vias[via].at + dice.step(500_000);
    vias[via].net = NetId(dice.below(5) as u32);
    let footprints = Arc::make_mut(&mut board.footprints);
    let count = footprints.len();
    let part = Arc::make_mut(&mut footprints[dice.below(count)]);
    part.place.at = part.place.at + dice.step(500_000);
    let zone = Arc::make_mut(&mut Arc::make_mut(&mut board.zones)[dice.below(4)]);
    let corner = &mut zone.fills[0].outline[0];
    *corner = *corner + dice.step(300_000);
}

#[test]
fn copper_laid_at_random_is_judged_alike() {
    let (parts, settings) = random::parts();
    let (mut too_near, mut in_doubt, mut open) = (0, 0, 0);
    for seed in 0..200 {
        let mut dice = Dice(seed);
        // Also far out and on both sides of the origin.
        let centre = [Point::ZERO, Point::mm(-150.0, 80.0), Point::mm(2100.0, -2100.0)][seed as usize % 3];
        let mut board = random::board(&parts, centre, &mut dice);
        let rules = Rules::new(&board, &settings, sketch::no_text);
        let mut checked = Checked::new(rules, &Progress::default()).unwrap();
        for round in 0..3 {
            let gaps = judge::gaps::judge(&board, &checked);
            // Where nets touch at random, nearly all of them count as part of another.
            let opens = judge::opens::judge(&random::on_one_net(&board));
            let wrong = [gaps.wrong, opens.wrong].concat();
            assert!(wrong.is_empty(), "board {seed}, round {round}:\n{}", wrong.join("\n"));
            too_near += gaps.too_near;
            in_doubt += gaps.in_doubt;
            open += opens.open;
            edit(&mut board, centre, &mut dice);
            assert!(checked.update(&board, &Progress::default()));
        }
    }
    println!("{too_near} gaps too small, {in_doubt} in doubt, {open} boards in pieces");
    assert!(too_near > 10_000 && open > 500);
}

#[test]
#[ignore = "needs the KiCad corpus"]
fn boards_of_kicad_are_judged_alike() {
    let only = std::env::var("DRC_BOARD").ok();
    let files = std::fs::read_dir(corpus().join("drc-10.0.0")).expect("the reports of kicad-cli");
    let mut names: Vec<String> = files
        .filter_map(|e| Some(e.ok()?.file_name().to_str()?.strip_suffix(".json")?.replace('+', "/")))
        .filter(|name| only.as_ref().is_none_or(|only| name.contains(only.as_str())))
        .collect();
    names.sort();
    let (mut gaps, mut opens) = (judge::gaps::Verdict::default(), judge::opens::Verdict::default());
    for name in names {
        let path = corpus().join("kicad").join(&name);
        let Ok(loaded) = ecad_kicad::load_board(&path) else {
            continue;
        };
        let mut settings = ecad_kicad::load_settings(&path, &loaded).expect("settings");
        // Nothing is kept quiet here.
        settings.checks.severities.clear();
        settings.checks.exclusions.clear();
        let start = std::time::Instant::now();
        let rules = Rules::new(&loaded.board, &settings, draw);
        let checked = Checked::new(rules, &Progress::default()).expect("not stopped");
        let (gap, open) = (
            judge::gaps::judge(&loaded.board, &checked),
            judge::opens::judge(&loaded.board),
        );
        let time = start.elapsed();
        if gap.wrong.len() + open.wrong.len() > 0 || time.as_secs() > 5 {
            println!("{name}: {} and {} wrong, {time:.1?}", gap.wrong.len(), open.wrong.len());
            let most = if only.is_some() { 400 } else { 4 };
            let wrong = gap.wrong.iter().take(most).chain(open.wrong.iter().take(most));
            wrong.for_each(|words| println!("  {words}"));
        }
        gaps.compared += gap.compared;
        gaps.too_near += gap.too_near;
        gaps.in_doubt += gap.in_doubt;
        gaps.wrong.extend(gap.wrong);
        opens.nets += open.nets;
        opens.open += open.open;
        opens.left_out += open.left_out;
        opens.wrong.extend(open.wrong);
    }
    println!(
        "{} gaps, {} too small, {} in doubt, {} wrong",
        gaps.compared,
        gaps.too_near,
        gaps.in_doubt,
        gaps.wrong.len()
    );
    println!(
        "{} nets, {} open, {} left out, {} wrong",
        opens.nets,
        opens.open,
        opens.left_out,
        opens.wrong.len()
    );
    assert!(gaps.wrong.is_empty() && opens.wrong.is_empty());
}
