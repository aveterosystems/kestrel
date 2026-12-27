//! Moves parts of real boards with their tracks, and has the design rule check and the connections looked at.
//!
//! Run it with `cargo test --release -p ecad-route --test attached_corpus -- --ignored --nocapture`.
//! `ROUTE_BOARD` picks boards as for the test of routes, and `ROUTE_DRAGS=50` says how many parts on each.

mod replay;

use ecad_check::drc::{Finding, Kind};
use ecad_edit::{Command, Item, Outcome, Pivot};
use ecad_model::*;
use ecad_route::*;
use ecad_rules::ItemId;
use replay::report::Report;
use replay::*;

#[test]
#[ignore = "needs the KiCad corpus"]
fn parts_of_real_boards_keep_their_tracks() {
    let moves = number("ROUTE_DRAGS", 25);
    let (mut all, mut wrong) = (Report::default(), 0);
    for path in demos() {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let (mut bench, mut dice, mut report) = (Bench::load(&path), Dice(name.len() as u64), Report::default());
        if bench.board.tracks.is_empty() || bench.board.footprints.is_empty() {
            continue;
        }
        for _ in 0..moves {
            wrong += move_one(&mut bench, &mut dice, &mut report, &name);
        }
        report.print(&name);
        all.add(report);
    }
    all.print("All");
    assert_eq!(wrong, 0, "moves with something wrong");
}

/// Moves a part up to `ROUTE_FAR` in small steps, turned or not, and counts what is wrong after that.
fn move_one(bench: &mut Bench, dice: &mut Dice, report: &mut Report, name: &str) -> usize {
    let part = dice.below(bench.board.footprints.len());
    let by = dice.near(Point::ZERO, number("ROUTE_FAR", 1_500_000) as Nm);
    let angle = [0.0, 0.0, 90.0, 180.0][dice.below(4)];
    let made = timed(|| bench.world());
    report.worlds.push(made.time);
    let part = Item::Footprint(part as u32);
    if part.is_locked(&bench.board) {
        return 0;
    }
    let found = timed(|| Attached::to(made.result.clone(), &[part], Mode::WalkAround));
    report.starts.push(found.time);
    let Some(mut attached) = found.result else { return 0 };
    let items: Vec<Item> = [part].iter().chain(attached.whole()).copied().collect();
    let turn = Command::Rotate {
        items: items.clone(),
        angle,
        about: Pivot::Point(at_part(&bench.board, part)),
    };
    let Ok(Outcome { board: turned, .. }) = turn.on(&bench.board) else {
        return 0;
    };
    let Ok(Outcome { board: landed, .. }) = (Command::Move {
        items: items.clone(),
        by,
    })
    .on(&turned) else {
        return 0;
    };
    let gone = attached.move_to(&turned, by).replaced;
    if !has_room(bench, &landed, &items, &gone) {
        return 0;
    }
    let mut brought = Brought::default();
    for step in 1..=20 {
        let by = Point::new(by.x * step / 20, by.y * step / 20);
        let moved = timed(|| attached.move_to(&turned, by));
        report.moves.push(moved.time);
        brought = moved.result;
    }
    let turned = if angle == 0.0 { "moved" } else { "turned" };
    report.count(&format!("parts {turned}"), brought.open == 0);
    let tracks = attached.tied();
    (0..tracks).for_each(|n| report.count(&format!("tracks {turned}"), n >= brought.open));
    let told = format!("{name}: {part:?} by {by:?} and {angle}");
    usize::from(is_wrong_after(bench, landed, &brought, &told))
}

fn at_part(board: &Board, part: Item) -> Point {
    let Item::Footprint(n) = part else { return Point::ZERO };
    board.footprints[n as usize].place.at
}

/// Whether the part and what goes along with it as it is break no more rules there than before.
fn has_room(bench: &mut Bench, landed: &Board, items: &[Item], gone: &[Item]) -> bool {
    let count = |bench: &Bench| {
        let findings = bench.findings();
        let of_part = |f: &&Finding| {
            let is_mine = |id: &ItemId| whole(id).is_some_and(|item| items.contains(&item));
            let is_soft = |id: &ItemId| matches!(id, ItemId::Zone(_)) || whole(id).is_some_and(|i| gone.contains(&i));
            f.items.iter().any(is_mine) && !f.items.iter().all(is_mine) && !f.items.iter().any(is_soft)
        };
        let kinds = [
            Kind::Short,
            Kind::Clearance,
            Kind::HoleClearance,
            Kind::EdgeClearance,
            Kind::TracksCrossing,
        ];
        findings
            .iter()
            .filter(|f| kinds.contains(&f.kind))
            .filter(of_part)
            .count()
    };
    let (before, known) = (bench.board.clone(), count(bench));
    bench.go_to(landed.clone());
    let now = count(bench);
    bench.go_to(before);
    now <= known
}

fn whole(id: &ItemId) -> Option<Item> {
    match *id {
        ItemId::Track(n) => Some(Item::Track(n)),
        ItemId::Via(n) => Some(Item::Via(n)),
        _ => id.footprint().map(Item::Footprint),
    }
}

fn is_wrong_after(bench: &mut Bench, landed: Board, brought: &Brought, told: &str) -> bool {
    let before = bench.board.clone();
    let missing = missing_without_areas(bench);
    bench.go_to(landed);
    let known = bench.wrong();
    let findings = brought.command().map(|command| bench.lay(&command)).unwrap_or_default();
    let is_known = |f: &&Finding| {
        let is_open = brought.open > 0 && matches!(f.kind, Kind::DanglingTrack | Kind::DanglingVia);
        is_open || known.contains(&(f.kind, f.at)) || matches!(f.kind, Kind::ConnectionWidth | Kind::DanglingVia)
    };
    let new: Vec<_> = findings.iter().filter(|f| !is_known(f)).collect();
    let still = missing_without_areas(bench);
    let is_wrong = !new.is_empty() || still > missing + brought.open;
    if is_wrong {
        println!(
            "{told}: {missing} were missing and {still} are, {} had no room, {new:?}",
            brought.open
        );
    }
    bench.go_to(before);
    is_wrong
}

/// How many connections are missing on nets that no area joins.
fn missing_without_areas(bench: &Bench) -> usize {
    let is_poured = |net: NetId| bench.board.zones.iter().any(|zone| zone.net == net);
    let nets = (1..bench.board.nets.len() as u32).map(NetId);
    nets.filter(|&net| !is_poured(net))
        .map(|net| bench.joined.missing_on(net))
        .sum()
}
