//! What looking less closely at a real board gives away, and what it saves. Needs the corpus:
//! `cargo test --release -p ecad-sim --lib impedance::tests::care -- --ignored --nocapture`.

use std::time::Instant;

use ecad_model::NetId;

use super::along::demo;
use crate::Control;
use crate::impedance::net::Care;
use crate::impedance::{Follower, Piece, Stackup, is_line};

const JETSON: &str = "jetson-agx-thor-baseboard/jetson-agx-thor-baseboard.kicad_pcb";
const MINIMA: &str = "cm5_minima/CM5_MINIMA_3.kicad_pcb";

/// So close a look that a closer one changes next to nothing.
const STRICT: Care = Care {
    reach: 16.0,
    level: 16.0,
    detail: 0.02,
    step: 0.001,
    fineness: 1.0,
};

/// Nets and their partners.
type Nets = &'static [(&'static str, Option<&'static str>)];

const ON_MINIMA: Nets = &[
    ("/CM5/USB2P.D_P", Some("/CM5/USB2P.D_N")),
    ("/CM5/ETH_PI.TRD0_P", Some("/CM5/ETH_PI.TRD0_N")),
    ("/CM5/PCIE_PI.TX_P", Some("/CM5/PCIE_PI.TX_N")),
    ("/CM5/DC_GPI25", None),
];
const ON_JETSON: Nets = &[
    ("/M.2/PCIe_{C1x1}.TX0+", Some("/M.2/PCIe_{C1x1}.TX0-")),
    ("/USB Hub/USBC4_CONN_TX1_P", Some("/USB Hub/USBC4_CONN_TX1_N")),
    ("/SoM_IO/I2C3_SCL_1V8", None),
    ("/CSI/CAM2.CSI4_D0-", None),
    ("/USB DP Alt mode/USBC1_CONN_TX1_N", None),
    ("/SoM_IO/UART3_DEBUG_TX_1V8", None),
    ("/SoM_IO/SFP_LEDG_1V8", None),
    ("/SoM_IO2/DP2.AUX_C-", None),
];

/// Goes along two lists of pieces for the same tracks, and gives both wherever either changes, with
/// the length in millimetres for which they hold.
fn side_by_side<'a>(ours: &'a [Piece], theirs: &'a [Piece]) -> Vec<(&'a Piece, &'a Piece, f64)> {
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    let mut from = ours[0].from;
    while let (Some(a), Some(b)) = (ours.get(i), theirs.get(j)) {
        assert_eq!(a.track, b.track);
        let ends = [from.distance(a.to), from.distance(b.to)];
        out.push((a, b, ends[0].min(ends[1]) * 1e-6));
        let to = if ends[0] < ends[1] { a.to } else { b.to };
        (i, j) = (i + usize::from(a.to == to), j + usize::from(b.to == to));
        from = if to == a.to && to == b.to {
            ours.get(i).map_or(to, |p| p.from)
        } else {
            to
        };
    }
    assert_eq!([i, j], [ours.len(), theirs.len()]);
    out
}

#[test]
#[ignore = "needs the corpus, and takes about a minute"]
fn the_usual_care_is_close_to_the_strictest() {
    // How far off a figure is, in per cent, and for how many millimetres.
    let mut misses: Vec<(f64, f64)> = Vec::new();
    for (file, nets) in [(MINIMA, ON_MINIMA), (JETSON, ON_JETSON)] {
        let board = demo(file);
        let stack = Stackup::new(&board).unwrap();
        let mut both = [Follower::new(stack.clone()), Follower::with(stack, STRICT)];
        for (net, partner) in nets {
            let [net, partner] = [Some(*net), *partner].map(|name| name.map(|n| board.net(n).unwrap()));
            let mut follow = |i: usize| {
                let found = both[i].along_net(&board, net.unwrap(), partner, &Control::default());
                found.unwrap().pieces
            };
            let [ours, theirs] = [follow(0), follow(1)];
            for (a, b, length) in side_by_side(&ours, &theirs) {
                for (a, b) in [(a.impedance, b.impedance), (a.differential, b.differential)] {
                    assert_eq!(a.is_some(), b.is_some());
                    misses.extend(a.zip(b).map(|(a, b)| ((a / b - 1.0).abs() * 100.0, length)));
                }
            }
        }
        let [usual, strict] = both.map(|f| f.solved());
        println!("{file}: {usual} sections, {strict} with the strictest care");
    }
    misses.sort_by(|a, b| a.0.total_cmp(&b.0));
    let length = |over: f64| misses.iter().filter(|m| m.0 > over).map(|m| m.1).sum::<f64>();
    let all = length(-1.0);
    let within = |share: f64| {
        misses
            .iter()
            .map(|m| m.0)
            .find(|m| length(*m) <= (1.0 - share) * all)
            .unwrap()
    };
    let worst = misses[misses.len() - 1].0;
    println!(
        "Figures for {all:.0} mm: half within {:.3} %, 99 % within {:.3} %",
        within(0.5),
        within(0.99)
    );
    println!("Worst {worst:.2} %, and {:.2} mm off by more than 0.5 %", length(0.5));
    // Measured: 0.27 % and 2.01 %, the worst over 0.05 mm at a net's own hole.
    assert!(within(0.99) < 0.5 && worst < 2.5);
}

#[test]
#[ignore = "needs the corpus, and only means something on a quiet machine"]
fn one_net_at_a_time() {
    let board = demo(JETSON);
    let stack = Stackup::new(&board).unwrap();
    for (name, partner) in ON_JETSON {
        let mut follower = Follower::new(stack.clone());
        let partner = partner.map(|n| board.net(n).unwrap());
        let net = board.net(name).unwrap();
        let mut follow = || {
            let start = Instant::now();
            follower.along_net(&board, net, partner, &Control::default()).unwrap();
            start.elapsed()
        };
        let [first, again] = [follow(), follow()];
        println!(
            "{name}: {} sections in {first:.0?}, again in {again:.0?}",
            follower.solved()
        );
    }
}

#[test]
#[ignore = "needs the corpus, and only its counts mean something on a busy machine"]
fn a_whole_board() {
    for file in [MINIMA, JETSON] {
        let board = demo(file);
        let mut nets: Vec<NetId> = board
            .tracks
            .iter()
            .map(|t| t.net)
            .filter(|n| *n != NetId::NONE)
            .collect();
        nets.sort();
        nets.dedup();
        let all = nets.len();
        let start = Instant::now();
        nets.retain(|n| is_line(&board, *n));
        println!(
            "{file}: {} of {all} nets are lines, told in {:.0?}",
            nets.len(),
            start.elapsed()
        );
        let mut follower = Follower::new(Stackup::new(&board).unwrap());
        let (start, mut slowest, mut pieces) = (Instant::now(), (0.0, 0, NetId::NONE), 0);
        for &net in &nets {
            let (begin, before) = (Instant::now(), follower.solved());
            pieces += follower
                .along_net(&board, net, None, &Control::default())
                .unwrap()
                .pieces
                .len();
            let took = (begin.elapsed().as_secs_f64(), follower.solved() - before, net);
            if took.1 > slowest.1 {
                slowest = took;
            }
        }
        println!(
            "{pieces} pieces, {} sections in {:.0?}",
            follower.solved(),
            start.elapsed()
        );
        let (seconds, sections, net) = slowest;
        println!(
            "Most work: {}, {sections} new sections in {seconds:.1} s",
            board.nets[net.0 as usize].name
        );
    }
}
