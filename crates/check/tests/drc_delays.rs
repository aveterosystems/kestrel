//! Limits in time, on KiCad's own test board for them. Its rules were made to fit the delay of each net to a
//! hundredth of a picosecond, from the delays of its tuning profiles, which makes them the answer to check against.
//!
//! `cargo test --release -p ecad-check --test drc_delays -- --ignored`

mod boards;

use boards::{corpus, draw};
use ecad_check::drc::{Checked, Kind, Progress};
use ecad_connect::Connectivity;
use ecad_rules::Rules;

/// The class of the nets, and the delay that the board's own rule aims at, in picoseconds. The nets of CLASS2,
/// CLASS5 and CLASS6 take 30, 20 and 30 ps more in pads and vias, by delays that pads and profiles name, which
/// are not counted yet.
const AIMED_AT: [(&str, f64); 3] = [("CLASS1", 29.84), ("CLASS3", 59.69), ("CLASS4", 31.43)];

#[test]
#[ignore = "needs the corpus"]
fn each_net_takes_the_time_its_rule_aims_at() {
    let path = corpus().join("kicad/qa/data/pcbnew/time_calculations.kicad_pcb");
    let loaded = ecad_kicad::load_board(&path).expect("the board");
    let settings = ecad_kicad::load_settings(&path, &loaded).expect("settings");
    let board = &loaded.board;
    let rules = Rules::new(board, &settings, draw);
    let connected = Connectivity::new(board);
    for (class, aimed_at) in AIMED_AT {
        let class = board.classes.iter().position(|c| &*c.name == class).expect("the class") as u32;
        let net = (0..board.nets.len())
            .find(|&n| board.nets[n].class == class)
            .expect("a net");
        let net = ecad_model::NetId(net as u32);
        let track = |track: &ecad_model::Track| rules.track_delay(net, track.layer, track.width);
        let picoseconds = connected.delay_of(net, track, rules.via_delay(net)) / 1e6;
        assert!((picoseconds - aimed_at).abs() < 0.01, "{class}: {picoseconds} ps");
    }
    let checked = Checked::new(rules, &Progress::default()).expect("nobody stops it");
    let lengths = checked.findings().into_iter().filter(|f| f.kind == Kind::Length);
    let short: Vec<f64> = lengths.map(|f| f.found.unwrap_or(0) as f64 / 1e6).collect();
    assert_eq!(
        short,
        [29.845, 29.845, 45.72],
        "only those whose pads and vias add time"
    );
}
