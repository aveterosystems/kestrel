//! Lays nets of real boards again once they have settings of their own, and has our checks and KiCad's look at them:
//! width, vias, layers, neck-downs and loops.
//!
//! Run it with `cargo test --release -p ecad-route --test net_settings_corpus -- --ignored --nocapture
//! --test-threads=1`. `ROUTE_BOARD=video` looks at boards with that word in their path alone.

#[path = "../../check/tests/boards/mod.rs"]
mod boards;
mod kicad_trial;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use boards::draw;
use ecad_check::drc::{Checked, Finding, Progress};
use ecad_connect::{Connectivity, ItemId as Copper};
use ecad_edit::{Command, History};
use ecad_model::*;
use ecad_route::*;
use ecad_rules::{NetRange, Rules};
use kicad_trial::{Trial, faults};

const NETS: usize = 25;

/// Faults that a new track or via can bring, by KiCad's names.
const OF_TRACKS: [&str; 12] = [
    "clearance",
    "shorting_items",
    "tracks_crossing",
    "track_width",
    "neck_down_length",
    "via_diameter",
    "drill_out_of_range",
    "annular_width",
    "items_not_allowed",
    "hole_clearance",
    "hole_to_hole",
    "copper_edge_clearance",
];

/// Nets with two to eight pads and no area.
fn nets(board: &Board) -> Vec<NetId> {
    let pads = |net| {
        let all = board.footprints.iter().flat_map(|f| &f.pads);
        all.filter(|pad| pad.net == net).count()
    };
    let has_area = |net| board.zones.iter().any(|z| z.net == net);
    let all = (1..board.nets.len() as u32).map(NetId);
    let mut nets: Vec<NetId> = all
        .filter(|&net| (2..=8).contains(&pads(net)) && !has_area(net))
        .collect();
    let step = (nets.len() / NETS).max(1);
    nets = nets.into_iter().step_by(step).take(NETS).collect();
    nets
}

fn without(board: &Board, nets: &[NetId]) -> Board {
    Board {
        tracks: Arc::new(
            board
                .tracks
                .iter()
                .filter(|t| !nets.contains(&t.net))
                .cloned()
                .collect(),
        ),
        vias: Arc::new(board.vias.iter().filter(|v| !nets.contains(&v.net)).cloned().collect()),
        ..board.clone()
    }
}

/// Wider than the board's own tracks, with neck-downs as wide as those, and every other net off the bottom.
struct Asked {
    usual: Nm,
    neck: NeckDown,
    via: (Nm, Nm),
    off: LayerId,
    kept_off: BTreeSet<NetId>,
}

fn with_settings(trial: &Trial, board: &Board, nets: &[NetId], wider: Nm) -> (Board, Asked) {
    let rules = Rules::new(board, &trial.settings, draw);
    let class = board.classes.first().cloned().unwrap_or_default();
    let width = class.track_width.unwrap_or(USUAL_WIDTH);
    let via = (
        class.via_size.unwrap_or(USUAL_VIA.0),
        class.via_drill.unwrap_or(USUAL_VIA.1),
    );
    let off = board.copper().last().unwrap();
    let is_on_bottom = |net| {
        let mut pads = board.footprints.iter().flat_map(|f| &f.pads);
        pads.any(|pad| pad.net == net && pad.layers.iter().filter(|l| board.copper().any(|c| c == *l)).eq([off]))
    };
    let kept_off = nets
        .iter()
        .copied()
        .step_by(2)
        .filter(|&net| !is_on_bottom(net))
        .collect();
    let asked = Asked {
        usual: wider * width,
        neck: NeckDown {
            width,
            longest: mm(1.5),
        },
        via: (via.0 + mm(0.2), via.1 + mm(0.1)),
        off,
        kept_off,
    };
    let settings = nets.iter().map(|&net| {
        let mut own = rules.net_rules(net);
        own.track_width = NetRange {
            min: Some(asked.usual - mm(0.05)),
            usual: Some(asked.usual),
            max: None,
        };
        let usual = |figure| NetRange {
            usual: Some(figure),
            ..NetRange::default()
        };
        (own.via_diameter, own.via_hole) = (usual(asked.via.0), usual(asked.via.1));
        own.routing.neck = Some(asked.neck);
        if asked.kept_off.contains(&net) {
            own.layers_off.insert(off);
        }
        (net, own)
    });
    let done = rules.change_nets(&settings.collect::<Vec<_>>()).unwrap();
    let board = Board {
        custom_rules: done.custom_rules,
        net_routing: done.net_routing,
        ..board.clone()
    };
    (board, asked)
}

fn by_kind(findings: Vec<Finding>) -> BTreeMap<String, usize> {
    let mut kinds = BTreeMap::new();
    for finding in findings {
        *kinds.entry(finding.kind.key().to_owned()).or_default() += 1;
    }
    kinds
}

fn more(before: &BTreeMap<String, usize>, after: &BTreeMap<String, usize>) -> BTreeMap<String, usize> {
    let of = |all: &BTreeMap<String, usize>, kind: &str| all.get(kind).copied().unwrap_or(0);
    let grown = OF_TRACKS
        .iter()
        .map(|kind| (kind.to_string(), of(after, kind).saturating_sub(of(before, kind))));
    grown.filter(|(_, more)| *more > 0).collect()
}

/// Lays every connection of the nets that a way is found for, and gives how many that is and how many are left.
fn lay(trial: &Trial, board: &Board, nets: &[NetId]) -> (Board, usize, usize) {
    let mut history = History::new(board.clone());
    let (mut found, mut left) = (0, 0);
    let mut connected = Connectivity::new(board);
    let mut rules = Arc::new(Rules::new(board, &trial.settings, draw));
    for &net in nets {
        let count = connected.missing_on(net);
        for _ in 0..count {
            let Some(line) = connected.lines_of(net).next() else {
                break;
            };
            let world = Arc::new(World::new(rules.clone()));
            let layer = history.board().copper().next().unwrap();
            let route = [line.from, line.to].into_iter().find_map(|end| {
                let mut route = Route::start(world.clone(), end.at, Options::on(layer)).ok()?;
                (route.net() == net).then_some(())?;
                route.finish(&connected, &Arc::new(AtomicBool::new(false))).ok()?;
                route.command()
            });
            let Some(command) = route else {
                left += connected.missing_on(net);
                break;
            };
            found += 1;
            history.apply(&command).unwrap();
            connected.update(history.board());
            rules = Arc::new(rules.after(history.board()));
        }
    }
    (history.board().clone(), found, left)
}

/// The report of KiCad, for a board with its own rule file.
fn by_kicad(trial: &Trial, board: &Board, name: &str) -> BTreeMap<String, usize> {
    let saved = trial.save(board, name);
    let text = board.custom_rules.as_deref().unwrap_or("(version 1)\n");
    std::fs::write(saved.with_extension("kicad_dru"), text).unwrap();
    faults(&saved)
}

#[test]
#[ignore = "needs KiCad and the corpus"]
fn nets_with_settings_are_laid_by_them_and_nothing_is_too_close() {
    let mut necks = 0;
    let trials = Trial::all().into_iter().flat_map(|trial| {
        let trial = Arc::new(trial);
        [2, 3].map(|wider| (trial.clone(), wider))
    });
    for (trial, wider) in trials {
        let name = trial.path.file_stem().unwrap().to_string_lossy().into_owned();
        let nets = nets(&trial.loaded.board);
        let bare = without(&trial.loaded.board, &nets);
        let (asking, asked) = with_settings(&trial, &bare, &nets, wider);
        let checked = |board: &Board| {
            let rules = Rules::new(&trial.filled(board), &trial.settings, draw);
            Checked::new(rules, &Progress::default()).unwrap().findings()
        };
        let (done, found, left) = lay(&trial, &asking, &nets);
        let of_nets = |t: &&Track| nets.contains(&t.net);
        let new: Vec<&Track> = done.tracks.iter().filter(of_nets).collect();
        let narrow = new.iter().filter(|t| t.width == asked.neck.width).count();
        let vias: Vec<&Via> = done.vias.iter().filter(|v| nets.contains(&v.net)).collect();
        println!(
            "{name}, {wider} times as wide: {} nets, {found} connections laid and {left} not; {} tracks, {narrow} of them neck-downs, {} vias",
            nets.len(),
            new.len(),
            vias.len()
        );
        assert!(new.iter().all(|t| [asked.usual, asked.neck.width].contains(&t.width)));
        assert!(vias.iter().all(|v| (v.size, v.drill) == asked.via));
        let is_kept_off = |t: &&&Track| asked.kept_off.contains(&t.net) && t.layer == asked.off;
        assert_eq!(new.iter().filter(is_kept_off).count(), 0);
        let ours = more(&by_kind(checked(&asking)), &by_kind(checked(&done)));
        let theirs = more(&by_kicad(&trial, &asking, "before"), &by_kicad(&trial, &done, "after"));
        println!("  new faults: ours {ours:?}, KiCad {theirs:?}");
        assert!(ours.is_empty(), "{ours:?}");
        // KiCad lets a neck-down through at the courtyard of a part, and has none for a part without.
        let kinds: Vec<&String> = theirs.keys().filter(|kind| *kind != "track_width").collect();
        assert!(kinds.is_empty(), "{kinds:?}");
        assert!(theirs.get("track_width").is_none_or(|count| *count <= narrow));
        necks += narrow;
    }
    assert!(necks > 20 || std::env::var("ROUTE_BOARD").is_ok(), "{necks}");
}

/// Lays tracks between pads that others join already, once with the old way going and once with it staying.
#[test]
#[ignore = "needs the corpus"]
fn the_old_way_goes_or_stays_as_the_net_asks() {
    let (mut tried, mut gone) = (0, 0);
    for trial in Trial::all() {
        let board = &trial.loaded.board;
        let world = |board: &Board| Arc::new(World::new(Arc::new(Rules::new(board, &trial.settings, draw))));
        let plain = world(board);
        let connected = Connectivity::new(board);
        for net in nets(board) {
            let ends = pads_of(board, &connected, net);
            let [from, to, ..] = ends[..] else { continue };
            let layer = board.copper().next().unwrap();
            let laid = |world: Arc<World>| -> Option<Command> {
                let mut route = Route::start(world, from, Options::on(layer)).ok()?;
                route.move_to(to);
                (route.fix() == Fixed::Arrived).then(|| route.command()).flatten()
            };
            let mut keeping = board.clone();
            let own = NetRouting {
                keeps_loops: true,
                ..NetRouting::default()
            };
            Arc::make_mut(&mut keeping.net_routing).insert(board.nets[net.0 as usize].name.clone(), own);
            let (Some(usual), Some(kept)) = (laid(plain.clone()), laid(world(&keeping))) else {
                continue;
            };
            let removed = |command: &Command| match command {
                Command::Route { remove, .. } => remove.len(),
                _ => 0,
            };
            assert_eq!(removed(&kept), 0);
            tried += 1;
            gone += usize::from(removed(&usual) > 0);
            // Nothing comes apart either way.
            for command in [&usual, &kept] {
                let after = trial.after(command);
                assert!(Connectivity::new(&after).missing_on(net) <= connected.missing_on(net));
            }
        }
    }
    println!("{tried} laid again, the old way gone from {gone}, and kept in all where the net asks for it");
    assert!(gone > 10);
}

/// Middles of the pads of a net that copper joins.
fn pads_of(board: &Board, connected: &Connectivity, net: NetId) -> Vec<Point> {
    let pads = connected.clusters(net).flatten().filter_map(|id| match id {
        Copper::Pad { footprint, pad } => {
            let part = &board.footprints[footprint];
            Some(part.place.apply(part.pads[pad].at))
        }
        _ => None,
    });
    pads.collect()
}
