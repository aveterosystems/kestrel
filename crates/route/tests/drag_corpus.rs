//! Drags corners, legs and vias of real boards, and has the design rule check and the connections looked at.
//!
//! Run it with `cargo test --release -p ecad-route --test drag_corpus -- --ignored --nocapture`. The second test
//! pushes aside what is in the way.
//! `ROUTE_BOARD` picks boards as for the test of routes, and `ROUTE_DRAGS=50` says how many drags on each.

mod replay;

use ecad_check::drc::{Finding, Kind};
use ecad_model::*;
use ecad_route::*;
use replay::report::Report;
use replay::*;

#[test]
#[ignore = "needs the KiCad corpus"]
fn what_is_laid_on_real_boards_can_be_dragged() {
    drag_on_all_boards(|dice| {
        if dice.below(3) == 0 {
            Mode::Stop
        } else {
            Mode::WalkAround
        }
    });
}

#[test]
#[ignore = "needs the KiCad corpus"]
fn what_is_laid_on_real_boards_can_be_dragged_pushing_others_aside() {
    drag_on_all_boards(|_| Mode::Push);
}

fn drag_on_all_boards(mode: fn(&mut Dice) -> Mode) {
    let drags = number("ROUTE_DRAGS", 25);
    let (mut all, mut wrong) = (Report::default(), 0);
    for path in demos() {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let (mut bench, mut dice, mut report) = (Bench::load(&path), Dice(name.len() as u64), Report::default());
        if bench.board.tracks.is_empty() {
            continue;
        }
        for _ in 0..drags {
            wrong += drag(&mut bench, &mut dice, &mut report, &name, mode);
        }
        report.print(&name);
        all.add(report);
    }
    all.print("All");
    assert_eq!(wrong, 0, "drags with something wrong");
}

/// Drags one thing up to 3 mm in small steps, and counts what is wrong after that.
fn drag(bench: &mut Bench, dice: &mut Dice, report: &mut Report, name: &str, mode: fn(&mut Dice) -> Mode) -> usize {
    const FAR: Nm = 3_000_000;
    let (what, from, layer) = choose(&bench.board, dice);
    let to = dice.near(from, FAR);
    let mode = mode(dice);
    let options = DragOptions { layer, mode, reach: 0 };
    let world = bench.world();
    let told = format!("{what}, {mode:?}");
    let started = timed(|| Drag::start(world, from, options));
    let Ok(mut drag) = started.result else {
        report.count(&format!("{what}, cannot be dragged"), false);
        return 0;
    };
    report.starts.push(started.time);
    let mut arrives = false;
    for step in 1..=20 {
        let at = from + Point::new((to.x - from.x) * step / 20, (to.y - from.y) * step / 20);
        let moved = timed(|| drag.move_to(at));
        report.moves.push(moved.time);
        arrives = moved.result.arrives;
    }
    report.count(&told, arrives);
    let Some(command) = drag.command() else { return 0 };
    let told = format!("{name}: {told}, {from:?} to {to:?}");
    usize::from(is_wrong_after(bench, &command, &told))
}

/// Lays what was dragged, says what is wrong with it, and goes back.
fn is_wrong_after(bench: &mut Bench, command: &ecad_edit::Command, told: &str) -> bool {
    let before = bench.board.clone();
    let net = net_of(command);
    let missing = bench.joined.missing_on(net);
    let others = bench.joined.missing() - missing;
    let known = bench.wrong();
    let findings = bench.lay(command);
    // A via of a wrong size is as wrong elsewhere.
    let is_size = |f: &&Finding| matches!(f.kind, Kind::HoleSize | Kind::ViaDiameter | Kind::AnnularWidth);
    // What an area joins may be dragged out of it.
    let is_poured = before.zones.iter().any(|zone| zone.net == net);
    // A via that was joined on one layer only is so elsewhere too.
    let lone = |all: &[(Kind, Point)]| all.iter().filter(|(kind, _)| *kind == Kind::DanglingVia).count();
    let is_lone_as_before = is_poured || lone(&bench.wrong()) <= lone(&known);
    let is_known = |f: &&Finding| {
        is_size(f) || known.contains(&(f.kind, f.at)) || f.kind == Kind::DanglingVia && is_lone_as_before
    };
    let new: Vec<_> = findings.iter().filter(|f| !is_known(f)).collect();
    let still = bench.joined.missing_on(net);
    // What is pushed aside stays joined.
    let others_now = bench.joined.missing() - still;
    // Passing a pad of its own net closely can leave a thin neck between the two, which is only a warning.
    let (necks, new): (Vec<_>, Vec<_>) = new.into_iter().partition(|f| f.kind == Kind::ConnectionWidth);
    if !necks.is_empty() {
        println!("{told}: a thin neck, {:?}", necks[0].items);
    }
    let is_wrong = !new.is_empty() || (still > missing && !is_poured) || others_now > others;
    if is_wrong {
        println!("{told}: {missing} were missing and {still} are, on others {others} and {others_now}, {new:?}");
    }
    bench.go_to(before);
    is_wrong
}

fn net_of(command: &ecad_edit::Command) -> NetId {
    let ecad_edit::Command::Route { add, .. } = command else {
        return NetId::NONE;
    };
    match &add[0] {
        ecad_edit::New::Track(track) => track.net,
        ecad_edit::New::Via(via) => via.net,
        _ => NetId::NONE,
    }
}

fn choose(board: &Board, dice: &mut Dice) -> (&'static str, Point, LayerId) {
    if !board.vias.is_empty() && dice.below(3) == 0 {
        let via = &board.vias[dice.below(board.vias.len())];
        return ("a via", via.at, via.span.0);
    }
    let track = &board.tracks[dice.below(board.tracks.len())];
    let (a, b) = match track.shape {
        TrackShape::Line { start, end } => (start, end),
        TrackShape::Arc(arc) => (arc.start, arc.end),
    };
    match dice.below(2) {
        0 => ("a corner", a, track.layer),
        _ => ("a leg", Point::new((a.x + b.x) / 2, (a.y + b.y) / 2), track.layer),
    }
}
