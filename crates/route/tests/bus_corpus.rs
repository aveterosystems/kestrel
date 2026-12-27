//! Takes all tracks of real boards away and lays those of nets that run between two parts, where their pads stand in a
//! row, together: to the pads at the other end where those stand in the same order on the same layer, and out to
//! places around, through a row of vias. The design rule check looks at what is new after each.
//!
//! Run it with `cargo test --release -p ecad-route --test bus_corpus -- --ignored --nocapture`.
//! `ROUTE_BOARD=cm5` looks at boards with that word in their path alone. `ROUTE_SAVE=file` saves the last board with
//! what was laid.

mod replay;

use std::time::Duration;

use ecad_check::drc::{Finding, Kind};
use ecad_model::*;
use ecad_route::*;
use replay::*;

/// How many rows are tried on a board, and how many nets go together.
const ROWS: usize = 12;
const NETS: std::ops::RangeInclusive<usize> = 3..=12;

/// The pads of some nets on one part, in the order they stand in, and those on the other.
struct Rows {
    nets: Vec<NetId>,
    from: Vec<Point>,
    to: Vec<Point>,
    /// One that both ends are on, or else that of the first.
    layer: LayerId,
    /// Whether the other end has them in the same order, on a layer that both ends are on.
    can_arrive: bool,
}

/// A net between two pads: where they are, and the layers of each.
type Run = (NetId, Point, Point, [LayerSet; 2]);

#[test]
#[ignore = "needs the KiCad corpus"]
fn rows_of_pads_on_real_boards_can_be_led_out_together() {
    let (mut can, mut arrived, mut tried, mut went) = (0, 0, 0, 0);
    let (mut wrong, mut moves) = (Vec::new(), Vec::new());
    for path in demos() {
        let mut bench = Bench::load(&path);
        let whole = bench.board.clone();
        let rows = rows_of(&bench);
        // A finished board has no room left for a bus.
        let bare = Board {
            tracks: Default::default(),
            vias: Default::default(),
            ..whole
        };
        bench.go_to(bare.clone());
        let world = bench.world();
        for rows in rows.into_iter().take(ROWS) {
            bench.go_to(bare.clone());
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            if rows.can_arrive {
                can += 1;
                let Some(mut bus) = start(&world, &rows) else { continue };
                let there = timed(|| bus.move_to(rows.to[0]));
                moves.push(there.time);
                if bus.fix() == Fixed::Arrived {
                    arrived += 1;
                    let found = bench.lay(&bus.command().unwrap());
                    wrong.extend(wrong_with(found).map(|found| (name.clone(), rows.nets.len(), found)));
                } else {
                    println!(
                        "{name}: {} from {:?} to {:?}",
                        rows.nets.len(),
                        mms(&rows.from),
                        mms(&rows.to)
                    );
                }
            }
            for (x, y) in [(6, 0), (-6, 0), (0, 6), (0, -6), (9, 9), (-9, 4)] {
                bench.go_to(bare.clone());
                tried += 1;
                let Some(mut bus) = start(&world, &rows) else { continue };
                let out = rows.from[rows.from.len() / 2] + Point::new(x * 1_000_000, y * 1_000_000);
                moves.push(timed(|| bus.move_to(out)).time);
                let other = bus.reachable_layers(Through::All).first().copied();
                if let Some(layer) = other {
                    bus.change_layer(layer, Through::All);
                }
                if bus.fix() == Fixed::GoesOn {
                    moves.push(timed(|| bus.move_to(out + Point::new(y * 900_000, x * 900_000))).time);
                    bus.fix();
                }
                let Some(command) = bus.command() else { continue };
                went += 1;
                let found = bench.lay(&command);
                wrong.extend(wrong_with(found).map(|found| (name.clone(), rows.nets.len(), found)));
            }
        }
        if let Ok(file) = std::env::var("ROUTE_SAVE") {
            bench.save(&bench.board.clone(), std::path::Path::new(&file));
        }
    }
    moves.sort();
    let at = |share: usize| moves.get(moves.len() * share / 100).copied().unwrap_or(Duration::ZERO);
    println!("{arrived} of {can} rows arrived on the pads at the other end");
    println!("{went} of {tried} went out to a place around");
    println!(
        "a move took {:?}, 95 of 100 less than {:?}, at most {:?}",
        at(50),
        at(95),
        moves.last()
    );
    println!(
        "{} findings on new copper: {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(20)]
    );
    assert!(wrong.is_empty() && arrived > 0);
}

/// What is wrong with the new copper, but that it leads nowhere yet.
fn wrong_with(found: Vec<Finding>) -> impl Iterator<Item = (Kind, Point)> {
    let is_loose = |f: &Finding| matches!(f.kind, Kind::DanglingTrack | Kind::DanglingVia);
    found.into_iter().filter(move |f| !is_loose(f)).map(|f| (f.kind, f.at))
}

fn start(world: &std::sync::Arc<World>, rows: &Rows) -> Option<BusRoute> {
    let options = Options {
        reach: 100_000,
        ..Options::on(rows.layer)
    };
    let end = |&at: &Point| bus_end_at(world, at, 1_000, rows.layer);
    let ends: Vec<BusEnd> = rows.from.iter().map(end).collect::<Option<_>>()?;
    BusRoute::start(world.clone(), &ends, rows.from[0], options).ok()
}

/// The rows of pads that a part has for nets to one other part, the longest first.
fn rows_of(bench: &Bench) -> Vec<Rows> {
    let parts = &bench.board.footprints;
    let place = |part: usize, pad: usize| {
        let pad = &parts[part].pads[pad];
        parts[part].place.apply(pad.at) + pad.offset.rotated(pad.angle)
    };
    // Each net between two pads of two parts, with its layers at both ends.
    let mut between: std::collections::BTreeMap<(usize, usize), Vec<Run>> = Default::default();
    for net in bench.nets() {
        let pads = bench.pads_of(net);
        let [a, b] = pads[..] else { continue };
        let (ecad_connect::ItemId::Pad { footprint: f, pad: p }, ecad_connect::ItemId::Pad { footprint: g, pad: q }) =
            (a, b)
        else {
            continue;
        };
        let on = [bench.layers_of(a), bench.layers_of(b)];
        between
            .entry((f, g))
            .or_default()
            .push((net, place(f, p), place(g, q), on));
        between
            .entry((g, f))
            .or_default()
            .push((net, place(g, q), place(f, p), [on[1], on[0]]));
    }
    let mut found = Vec::new();
    for nets in between.into_values() {
        for is_level in [true, false] {
            let line = |at: Point| {
                if is_level {
                    (at.y / 1_000, at.x)
                } else {
                    (at.x / 1_000, at.y)
                }
            };
            let mut sorted = nets.clone();
            sorted.sort_by_key(|net| line(net.1));
            for row in sorted.chunk_by(|a, b| line(a.1).0 == line(b.1).0) {
                for row in row.chunks(*NETS.end()).filter(|row| NETS.contains(&row.len())) {
                    let to: Vec<Point> = row.iter().map(|net| net.2).collect();
                    let is_row = |of: fn(Point) -> (Nm, Nm)| {
                        let mut places = to.windows(2).map(|two| (of(two[0]), of(two[1])));
                        places.clone().all(|(a, b)| a.0 / 1_000 == b.0 / 1_000 && a.1 < b.1)
                            || places.all(|(a, b)| a.0 / 1_000 == b.0 / 1_000 && a.1 > b.1)
                    };
                    let all = |end: usize| row.iter().fold(u128::MAX, |all, net| all & net.3[end].0);
                    let shared = all(0) & all(1);
                    let first = |layers: u128| LayerId(layers.trailing_zeros() as u8);
                    found.push(Rows {
                        layer: first(if shared != 0 { shared } else { all(0) }),
                        nets: row.iter().map(|net| net.0).collect(),
                        from: row.iter().map(|net| net.1).collect(),
                        can_arrive: shared != 0 && (is_row(|p| (p.x, p.y)) || is_row(|p| (p.y, p.x))),
                        to,
                    });
                }
            }
        }
    }
    found.sort_by_key(|rows| (!rows.can_arrive, std::cmp::Reverse(rows.nets.len()), rows.nets[0].0));
    found
}

fn mms(places: &[Point]) -> Vec<(f64, f64)> {
    places.iter().map(|at| (to_mm(at.x), to_mm(at.y))).collect()
}
