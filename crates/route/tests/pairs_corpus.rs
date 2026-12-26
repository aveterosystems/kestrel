//! Takes both halves of the differential pairs on real boards away and lays them again together, from the two pads
//! at one end of a connection to the two at the other: with one move of the pointer where both ends share a copper
//! layer, and otherwise with a pair of vias on the way. Where the rules allow less skew than a laid pair has, its
//! shorter half is tuned in as many places as it takes. The design rule check looks at what is new after each.
//!
//! Run it with `cargo test --release -p ecad-route --test pairs_corpus -- --ignored --nocapture`.
//! `ROUTE_BOARD=cm5` looks at boards with that word in their path alone. `ROUTE_SAVE=file` saves the board with all
//! that was laid, for `kicad-cli pcb drc` to look at. `ROUTE_RULES=file` adds custom rules, such as pair skews.

mod replay;

use ecad_check::drc::Finding;
use ecad_connect::{Connectivity, Line};
use ecad_model::*;
use ecad_route::*;
use ecad_rules::{Constraint, Item, Rules};
use replay::*;

/// How far apart the pads of the two halves may be at one end.
const PARTNER: f64 = 3_000_000.0;

#[test]
#[ignore = "needs the KiCad corpus"]
fn pairs_of_real_boards_can_be_laid_again() {
    let (mut tried, mut arrived, mut wrong) = (0, 0, Vec::new());
    let (mut on_one_layer, mut arrived_on_one, mut through_via) = (0, 0, 0);
    let (mut tuned, mut untuned) = (0, Vec::new());
    for path in demos() {
        let mut bench = Bench::load(&path);
        for [positive, negative] in pairs(&bench) {
            bench.go_to(without(&bench, [positive, negative]));
            for (from, to, shared, far) in ends(&bench, positive, negative) {
                tried += 1;
                on_one_layer += usize::from(shared.0 != 0);
                let laid = match shared.0 {
                    0 => lay_through_via(&bench, from, to, far),
                    _ => lay(&bench, from, to),
                };
                let Some(command) = laid else { continue };
                through_via += usize::from(shared.0 == 0);
                arrived += 1;
                arrived_on_one += usize::from(shared.0 != 0);
                let found = bench.lay(&command);
                for f in &found {
                    tell(format!(
                        "finding {from:?} to {to:?}: {:?} {:?} {:?} wanted {:?} found {:?}",
                        f.kind, f.items, f.layer, f.wanted, f.found
                    ));
                }
                wrong.extend(found.iter().map(|f| (path.clone(), f.kind, f.at)));
            }
            match tune_skew(&mut bench, [positive, negative]) {
                Skew::Within => {}
                Skew::Tuned(found) => {
                    tuned += 1;
                    wrong.extend(found.iter().map(|f| (path.clone(), f.kind, f.at)));
                }
                Skew::Left(skew) => untuned.push((path.clone(), positive, skew)),
            }
        }
        if let Ok(file) = std::env::var("ROUTE_SAVE") {
            bench.save(&bench.board.clone(), std::path::Path::new(&file));
        }
    }
    println!("{arrived} of {tried} pairs arrived; findings on new copper: {wrong:?}");
    println!("{arrived_on_one} of the {on_one_layer} with both ends on one copper layer arrived");
    println!(
        "{through_via} of the {} on two layers arrived through a pair of vias part way",
        tried - on_one_layer
    );
    println!("{tuned} pairs tuned to the skew their rules allow; left out of it: {untuned:?}");
    assert!(wrong.is_empty());
    // Vias go only on a few places straight along the way, which a designer would choose better, so only some arrive.
    assert!(arrived > 0, "{arrived} of {tried}");
}

/// The pairs whose halves both have tracks, the positive half first.
fn pairs(bench: &Bench) -> Vec<[NetId; 2]> {
    let has_tracks = |net: NetId| bench.board.tracks.iter().any(|t| t.net == net);
    let nets = (0..bench.board.nets.len() as u32).map(NetId);
    let pairs = nets.filter_map(|net| {
        let pair = bench.rules.pair(net)?;
        (pair.is_positive && has_tracks(net) && has_tracks(pair.other)).then_some([net, pair.other])
    });
    pairs.collect()
}

fn without(bench: &Bench, nets: [NetId; 2]) -> Board {
    let mut board = bench.board.clone();
    std::sync::Arc::make_mut(&mut board.tracks).retain(|t| !nets.contains(&t.net));
    std::sync::Arc::make_mut(&mut board.vias).retain(|v| !nets.contains(&v.net));
    board
}

/// The connections of the positive half whose two ends each have a pad of the negative half near, with the copper
/// layers both ends are on and those the far end is on.
fn ends(bench: &Bench, positive: NetId, negative: NetId) -> Vec<(Point, Point, LayerSet, LayerSet)> {
    let joined = &bench.joined;
    let partners: Vec<Point> = joined
        .lines_of(negative)
        .flat_map(|l: Line| [l.from.at, l.to.at])
        .collect();
    let has_partner = |at: Point| partners.iter().any(|p| p.distance(at) < PARTNER);
    let lines = joined
        .lines_of(positive)
        .filter(|l| has_partner(l.from.at) && has_partner(l.to.at));
    let shared = |l: &Line| LayerSet(bench.layers_of(l.from.item).0 & bench.layers_of(l.to.item).0);
    lines
        .map(|l| (l.from.at, l.to.at, shared(&l), bench.layers_of(l.to.item)))
        .collect()
}

/// The pair from one end to the other with one move, if it arrives.
fn lay(bench: &Bench, from: Point, to: Point) -> Option<ecad_edit::Command> {
    let options = Options {
        reach: 100_000,
        ..Options::on(LayerId(0))
    };
    let mut route = match PairRoute::start(bench.world(), from, options) {
        Ok(route) => route,
        Err(why) => {
            tell(format!("{from:?}: {why}"));
            return None;
        }
    };
    let preview = route.move_to(to);
    let fixed = route.fix();
    if fixed != Fixed::Arrived {
        tell(format!(
            "{from:?} to {to:?} on {:?}: {fixed:?}, arrives {}, head {:.2} mm of {:.2} mm, sizes {:?}",
            route.layer(),
            preview.arrives,
            preview.head.length() / 1e6,
            from.distance(to) / 1e6,
            route.sizes()
        ));
    }
    (fixed == Fixed::Arrived).then(|| route.command()).flatten()
}

fn tell(what: String) {
    if std::env::var("ROUTE_TELL").is_ok() {
        println!("{what}");
    }
}

/// The pair from one end toward the other, a pair of vias part way, and on to the far pads on their layer, as a
/// designer lays it: the first place along the way where the vias fit and the rest arrives.
fn lay_through_via(bench: &Bench, from: Point, to: Point, far: LayerSet) -> Option<ecad_edit::Command> {
    let options = Options {
        reach: 100_000,
        ..Options::on(LayerId(0))
    };
    let far = bench.board.copper().find(|&layer| far.contains(layer))?;
    let distance = from.distance(to);
    // Near the pads it starts on, as designers often put them, then further along.
    let parts = [1.0e6, 1.5e6, 2.0e6, 3.0e6]
        .map(|d| d / distance)
        .into_iter()
        .chain([0.5, 0.8]);
    for part in parts.filter(|part| *part < 1.0) {
        let mut route = match PairRoute::start(bench.world(), from, options.clone()) {
            Ok(route) => route,
            Err(why) => {
                tell(format!("{from:?}: {why}"));
                return None;
            }
        };
        let via_at = Point::new(
            from.x + ((to.x - from.x) as f64 * part) as i64,
            from.y + ((to.y - from.y) as f64 * part) as i64,
        );
        route.move_to(via_at);
        let changed = route.change_layer(far, Through::All);
        let fixed = route.fix();
        if fixed != Fixed::GoesOn || route.layer() != far {
            let vias = changed.head.vias.len();
            tell(format!(
                "  {part}: vias {vias}, {fixed:?} on {:?} (wanted {far:?})",
                route.layer()
            ));
            continue;
        }
        let last = route.move_to(to);
        let fixed = route.fix();
        if fixed == Fixed::Arrived {
            return route.command();
        }
        tell(format!(
            "  {part}: then {fixed:?}, arrives {}, head {:.2} mm",
            last.arrives,
            last.head.length() / 1e6
        ));
    }
    tell(format!("{from:?} to {to:?} found no place for vias"));
    None
}

/// How a pair stands against the skew its rules allow, once laid.
enum Skew {
    /// No skew is asked, or the halves are within it.
    Within,
    /// Bends were laid in the shorter half, with what the design rule check says of them.
    Tuned(Vec<Finding>),
    /// No more places for bends were found, and the skew left, in millimetres.
    Left(f64),
}

/// Bends in the shorter half where the rules allow less skew than the pair has, as a designer tunes it after laying:
/// in as many places as it takes, while each adds some and keeps clear of everything.
fn tune_skew(bench: &mut Bench, pair: [NetId; 2]) -> Skew {
    let mut tuned: Option<Vec<Finding>> = None;
    while let Some((skew, shorter)) = skew_beyond_rules(bench, pair) {
        match bends_in(bench, shorter) {
            Some(found) if tuned.as_ref().is_none_or(|t| t.len() < 50) => tuned.get_or_insert_default().extend(found),
            _ => return Skew::Left(skew as f64 / 1e6),
        }
    }
    tuned.map_or(Skew::Within, Skew::Tuned)
}

/// The skew of a pair and its shorter half, when the rules allow less.
fn skew_beyond_rules(bench: &Bench, [positive, negative]: [NetId; 2]) -> Option<(Nm, NetId)> {
    let rules = bench.rules.after(&bench.board);
    let skew = measure(&bench.board, &rules, positive).length - measure(&bench.board, &rules, negative).length;
    let shorter = if skew < 0 { positive } else { negative };
    let track = bench.board.tracks.iter().find(|t| t.net == shorter)?;
    let asked = rules.ask(Constraint::Skew, Item::Track(track), None, Some(track.layer));
    let most = asked.max.filter(|_| !asked.in_time)?;
    (skew.abs() > most).then_some((skew, shorter))
}

/// The first bends that fit on the longest straight tracks of `net`, from near one end with the pointer near the
/// other on either side, laid, with what the design rule check says of them.
fn bends_in(bench: &mut Bench, net: NetId) -> Option<Vec<Finding>> {
    let (board, rules) = (bench.board.clone(), bench.rules.after(&bench.board));
    let measure = |net| measure(&board, &rules, net);
    let mut lines: Vec<(Point, Point)> = board
        .tracks
        .iter()
        .filter(|t| t.net == net)
        .filter_map(|t| match t.shape {
            TrackShape::Line { start, end } => Some((start, end)),
            _ => None,
        })
        .collect();
    lines.sort_by_key(|(a, b)| -(a.distance(*b) as i64));
    let spans = [(0.05, 0.95), (0.05, 0.5), (0.5, 0.95)];
    for ((a, b), (from, to)) in lines
        .into_iter()
        .take(16)
        .flat_map(|line| spans.map(|span| (line, span)))
    {
        let along = |part: f64| a + Point::new(((b.x - a.x) as f64 * part) as i64, ((b.y - a.y) as f64 * part) as i64);
        let length = a.distance(b);
        let across = ((a.y - b.y) as f64 / length, (b.x - a.x) as f64 / length);
        for height in [0.4e6, -0.4e6, 0.8e6, -0.8e6] {
            let pointer = along(to) + Point::new((across.0 * height) as i64, (across.1 * height) as i64);
            let options = TuneOptions {
                reach: 100_000,
                ..TuneOptions::of(Tuned::Skew)
            };
            let Ok(mut tune) = Tune::start(bench.world(), along(from), options, &measure) else {
                continue;
            };
            let tuning = tune.move_to(pointer);
            if tuning.count == 0 || !tuning.clashes.is_empty() {
                continue;
            }
            tell(format!(
                "  skew: {} bends at {:?}, {:?}",
                tuning.count,
                along(from),
                tuning.gauge
            ));
            if let Some(command) = tune.command() {
                return Some(bench.lay(&command));
            }
        }
    }
    None
}

/// How long a net is now, and how long its signal takes.
fn measure(board: &Board, rules: &Rules, net: NetId) -> Measure {
    let delay = |t: &Track| rules.track_delay(net, t.layer, t.width);
    let connected = Connectivity::new(board);
    Measure {
        length: connected.length_of(net).total(),
        delay: connected.delay_of(net, delay, 0.0),
    }
}
