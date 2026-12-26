//! What KiCad's own program finds once a net has settings, beside what we find: for each setting just inside and just
//! past what the board has. Only what the settings bring is compared, as the boards have faults of their own.
//!
//! Run it with `cargo test --release -p ecad-check --test net_rules_kicad -- --ignored --nocapture`.

mod boards;
mod net_trial;

use boards::corpus;
use ecad_check::drc::{Checked, Finding, Kind, Progress};
use ecad_connect::Connectivity;
use ecad_model::*;
use ecad_rules::{NetRange, NetRules};
use net_trial::Trial;

const BOARDS: [&str; 4] = [
    "pic_programmer/pic_programmer.kicad_pcb",
    "video/video.kicad_pcb",
    "kit-dev-coldfire-xilinx_5213/kit-dev-coldfire-xilinx_5213.kicad_pcb",
    "interf_u/interf_u.kicad_pcb",
];

const MICROMETRE: Nm = 1_000;

/// Which end of a range is set.
#[derive(Clone, Copy, Debug)]
enum End {
    Min,
    Max,
}

/// The net with the most tracks that also has vias, if the board has vias, but no more of either than KiCad tells.
fn net(board: &Board) -> NetId {
    let count = |net: NetId| {
        let tracks = board.tracks.iter().filter(|t| t.net == net).count();
        (tracks, board.vias.iter().filter(|v| v.net == net).count())
    };
    let nets = (1..board.nets.len() as u32).map(NetId);
    let fits = nets.filter(|net| count(*net).0 < 150 && !board.zones.iter().any(|z| z.net == *net));
    fits.max_by_key(|net| (count(*net).1.min(1), count(*net).0)).unwrap()
}

fn set(range: &mut NetRange, end: End, figure: Nm) {
    match end {
        End::Min => range.min = Some(figure),
        End::Max => range.max = Some(figure),
    }
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn limits_of_a_net_are_broken_where_kicad_says() {
    type Pick = fn(&mut NetRules) -> &mut NetRange;
    /// What it is called, what breaks it, where it is set, what there is, the step past that and the board's own least.
    type Limits = (&'static str, Kind, Pick, [Option<Nm>; 2], Nm, Nm);
    let mut told = 0;
    for name in BOARDS {
        let trial = Trial::new(&corpus().join("kicad/demos").join(name));
        let board = &trial.loaded.board;
        let net = net(board);
        let least = &board.limits;
        println!("{name}, {}", board.nets[net.0 as usize].name);
        let widths: Vec<Nm> = board.tracks.iter().filter(|t| t.net == net).map(|t| t.width).collect();
        let vias = || board.vias.iter().filter(|v| v.net == net);
        let sizes: Vec<Nm> = vias().map(|v| v.size).collect();
        let holes: Vec<Nm> = vias().map(|v| v.drill).collect();
        let connected = Connectivity::new(board);
        let length = connected.length_of(net).total();
        let theirs = trial.length_by_kicad(net);
        // KiCad 10.0.0 measures a little otherwise at pads and vias, which `known/boards.rs` tells of.
        println!("  length: KiCad {theirs}, ours {length}");
        let step_of_length = (theirs - length).abs() + 10 * MICROMETRE;
        assert!(step_of_length < length / 100, "{theirs} {length}");
        let count = vias().count() as Nm;
        let ends = |all: &[Nm]| [all.iter().min().copied(), all.iter().max().copied()];
        let limits: [Limits; 5] = [
            (
                "width",
                Kind::TrackWidth,
                |n| &mut n.track_width,
                ends(&widths),
                MICROMETRE,
                least.track_width.unwrap_or(0),
            ),
            (
                "via",
                Kind::ViaDiameter,
                |n| &mut n.via_diameter,
                ends(&sizes),
                MICROMETRE,
                least.via_size.unwrap_or(0),
            ),
            (
                "hole",
                Kind::HoleSize,
                |n| &mut n.via_hole,
                ends(&holes),
                MICROMETRE,
                least.hole.unwrap_or(0),
            ),
            (
                "length",
                Kind::Length,
                |n| &mut n.length,
                [Some(length); 2],
                step_of_length,
                0,
            ),
            ("vias", Kind::ViaCount, |n| &mut n.via_count, [Some(count); 2], 1, 0),
        ];
        for (what, kind, pick, has, step, least) in limits {
            for (end, has) in [End::Min, End::Max].into_iter().zip(has) {
                let Some(has) = has else { continue };
                let sign = if matches!(end, End::Min) { 1 } else { -1 };
                // Just what there is, and a step past it.
                for (figure, is_broken) in [
                    (has - sign * if what == "length" { step } else { 0 }, false),
                    (has + sign * step, true),
                ] {
                    if figure < least {
                        continue;
                    }
                    let [theirs, ours] = trial.brought(net, kind, |own| set(pick(own), end, figure));
                    println!("  {what} {end:?} {figure}: KiCad {}, ours {}", theirs.len(), ours.len());
                    assert_eq!(theirs, ours, "{what} {end:?} {figure}");
                    assert!(
                        is_broken != ours.is_empty() || what == "hole",
                        "{what} {end:?} {figure}"
                    );
                    told += ours.len();
                }
            }
        }
    }
    println!("{told} findings in all, the same from both");
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn clearances_and_layers_of_a_net_are_broken_where_kicad_says() {
    for name in BOARDS {
        let trial = Trial::new(&corpus().join("kicad/demos").join(name));
        let board = &trial.loaded.board;
        let net = net(board);
        println!("{name}, {}", board.nets[net.0 as usize].name);
        let of = |gap: Nm| trial.brought(net, Kind::Clearance, |own| own.clearance.min = Some(gap));
        let nearest = nearest_gap(&trial, net);
        for (gap, is_broken) in [
            (nearest, false),
            (nearest + 2 * MICROMETRE, true),
            (nearest + mm(0.2), true),
        ] {
            let [theirs, ours] = of(gap);
            println!("  clearance {gap}: KiCad {}, ours {}", theirs.len(), ours.len());
            assert_eq!(theirs, ours, "clearance {gap}");
            assert_eq!(!ours.is_empty(), is_broken, "clearance {gap}");
        }
        for layer in board.copper() {
            let tracks = board.tracks.iter().filter(|t| t.net == net && t.layer == layer).count();
            let [theirs, ours] = trial.brought(net, Kind::NotAllowed, |own| own.layers_off.insert(layer));
            println!(
                "  layer {} off: KiCad {}, ours {}, tracks {tracks}",
                layer.0,
                theirs.len(),
                ours.len()
            );
            assert_eq!(theirs, ours);
            assert_eq!(ours.len(), tracks);
        }
    }
}

/// How near anything of another net is to the net, by what our checks measure at a wide clearance.
fn nearest_gap(trial: &Trial, net: NetId) -> Nm {
    let rules = trial.rules();
    let mut own = rules.net_rules(net);
    own.clearance.min = Some(mm(2.0));
    let done = rules.change_nets(&[(net, own)]).unwrap();
    let board = Board {
        custom_rules: done.custom_rules,
        ..trial.loaded.board.clone()
    };
    let checked = Checked::new(rules.after(&board), &Progress::default()).unwrap();
    let is_of_net = |f: &Finding| {
        let nets = f.items.iter().filter_map(|id| id.find(&board)?.net(&board));
        f.kind == Kind::Clearance && nets.into_iter().any(|n| n == net)
    };
    let gaps = checked.findings().into_iter().filter(is_of_net).filter_map(|f| f.found);
    gaps.min().unwrap()
}
