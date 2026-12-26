//! Areas round the pads of a net that asks for its own way of joining them, by hand and beside KiCad's filling of
//! real boards.
//!
//! `cargo test --release -p ecad-fill --test net_settings -- --ignored --nocapture`

mod small_board;
mod support;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ecad_model::*;
use ecad_rules::{ItemId, NetRange, NetRules};
use small_board::*;
use support::compare::{difference, paths};
use support::{Case, corpus, refill_by_kicad};

fn figure(min: Option<f64>, usual: Option<f64>) -> NetRange {
    NetRange {
        min: min.map(mm),
        usual: usual.map(mm),
        max: None,
    }
}

/// A pad of net 1 in an area of its net, and one of net 2 in an area of its own, once net 1 has its settings.
fn filled(change: impl FnOnce(&mut NetRules)) -> (ecad_fill::Filled, [ItemId; 2]) {
    let mut small = SmallBoard::new();
    for (n, net) in Arc::make_mut(&mut small.board.nets).iter_mut().enumerate().skip(1) {
        net.name = n.to_string().into();
    }
    let areas = [(1, 2.0), (2, 11.0)].map(|(net, x)| {
        small.add_pads(vec![pad(net, Point::mm(x + 3.0, 5.0), 2.0)]);
        small.add_area(Zone {
            clearance: CLEARANCE,
            ..area(net, 0, square((x, 2.0), (x + 6.0, 18.0)))
        })
    });
    let rules = small.rules();
    let mut settings = rules.net_rules(NetId(1));
    change(&mut settings);
    small.board.custom_rules = rules.change_nets(&[(NetId(1), settings)]).unwrap().custom_rules;
    (small.fill(), areas)
}

#[test]
fn a_net_has_its_own_way_to_join_pads_and_others_stay() {
    // Between the spokes, 0.25 mm from each pad.
    let near = |(filled, [own, other]): &(ecad_fill::Filled, [ItemId; 2])| {
        [has(filled, *own, 6.25, 5.0), has(filled, *other, 15.25, 5.0)]
    };
    assert_eq!(near(&filled(|_| {})), [false, false]);
    assert_eq!(near(&filled(|net| net.join = Some(PadJoin::Solid))), [true, false]);
    assert_eq!(
        near(&filled(|net| net.spoke_gap = figure(Some(0.2), None))),
        [true, false]
    );
    // From the middle of the pads along a spoke, and beside its middle line.
    let on_spoke = |(filled, [own, other]): &(ecad_fill::Filled, [ItemId; 2]), off: f64| {
        let has = |id, x: f64| has(filled, id, x + 0.8839 - off, 5.0 + 0.8839 + off);
        [has(*own, 5.0), has(*other, 14.0)]
    };
    // At 1.1 mm, nearer to the pad than its clearance of 0.2 mm, there is only the spoke.
    let at_pad = |(filled, [own, other]): &(ecad_fill::Filled, [ItemId; 2])| {
        let has = |id, x: f64| has(filled, id, x + 0.7778, 5.7778);
        [has(*own, 5.0), has(*other, 14.0)]
    };
    assert_eq!(at_pad(&filled(|_| {})), [true, true]);
    assert_eq!(at_pad(&filled(|net| net.join = Some(PadJoin::None))), [false, true]);
    let wide = filled(|net| net.spoke_width = figure(None, Some(1.0)));
    assert_eq!(on_spoke(&wide, 0.35), [true, false]);
    assert_eq!(on_spoke(&wide, 0.36), [false, false]);
}

const BOARDS: [&str; 3] = [
    "pic_programmer/pic_programmer.kicad_pcb",
    "kit-dev-coldfire-xilinx_5213/kit-dev-coldfire-xilinx_5213.kicad_pcb",
    "video/video.kicad_pcb",
];

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A copy of a board with rules, filled again by KiCad.
fn refilled(folder: &Folder, board: &Path, name: &str, rules: &str) -> Case {
    let copy = folder.0.join(name).with_extension("kicad_pcb");
    std::fs::copy(board, &copy).unwrap();
    std::fs::copy(board.with_extension("kicad_pro"), copy.with_extension("kicad_pro")).unwrap();
    std::fs::write(copy.with_extension("kicad_dru"), rules).unwrap();
    refill_by_kicad(&copy);
    Case::read(&copy).unwrap()
}

/// The copper of the areas of a net: KiCad's, ours, and what only one of them has, in square millimetres.
fn compared(case: &Case, net: NetId) -> [f64; 3] {
    let ours = case.fill();
    let mut sum = [0.0; 3];
    for (n, zone) in case.board.zones.iter().enumerate().filter(|(_, z)| z.net == net) {
        for layer in zone.layers.iter() {
            let on = |fill: &&ZoneFill| fill.layer == layer;
            let own = ours.fills(ItemId::Zone(n as u32));
            let found = difference(&paths(own.iter().filter(on)), &paths(zone.fills.iter().filter(on)));
            let areas = [found.theirs, found.ours, found.apart];
            sum.iter_mut().zip(areas).for_each(|(sum, area)| *sum += area / 1e12);
        }
    }
    sum
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn areas_are_filled_as_kicad_fills_them_by_the_settings_of_a_net() {
    type Change = fn(&mut NetRules);
    let changes: [(&str, Change); 5] = [
        ("as it was", |_| {}),
        ("solid", |net| net.join = Some(PadJoin::Solid)),
        ("none", |net| net.join = Some(PadJoin::None)),
        ("gap 0.9", |net| net.spoke_gap = figure(Some(0.9), None)),
        ("spokes 0.8", |net| net.spoke_width = figure(Some(0.2), Some(0.8))),
    ];
    for name in BOARDS {
        let board = corpus().join("kicad/demos").join(name);
        let folder = Folder(std::env::temp_dir().join(format!("ecad-fill-nets-{}", std::process::id())));
        std::fs::create_dir_all(&folder.0).unwrap();
        let before = Case::read(&board).unwrap();
        let areas = before.board.zones.iter().filter(|z| z.keepout.is_none());
        let pads = |net| {
            let all = before.board.footprints.iter().flat_map(|f| &f.pads);
            all.filter(|pad| pad.net == net).count()
        };
        let net = areas.map(|z| z.net).max_by_key(|net| pads(*net)).unwrap();
        let mut plain = [0.0; 2];
        for (n, (what, change)) in changes.iter().enumerate() {
            let rules = before.rules();
            let mut settings = rules.net_rules(net);
            change(&mut settings);
            let done = rules.change_nets(&[(net, settings)]).unwrap();
            let text = done.custom_rules.as_deref().unwrap_or("(version 1)\n");
            let case = refilled(&folder, &board, &format!("board{n}"), text);
            let [theirs, ours, apart] = compared(&case, net);
            let name = &before.board.nets[net.0 as usize].name;
            println!("{name}, {what}: KiCad {theirs:.3} mm², ours {ours:.3}, apart {apart:.4}");
            assert!(apart < theirs * 0.002, "{what}");
            // Boards differ a little without any setting. What one changes has to be the same.
            if n == 0 {
                plain = [theirs, ours];
                continue;
            }
            let [by_kicad, by_us] = [theirs - plain[0], ours - plain[1]];
            assert!(by_kicad.abs() > 1.0, "{what} changes nothing");
            assert!(
                (by_kicad - by_us).abs() < 0.03 * by_kicad.abs(),
                "{what}: {by_kicad} {by_us}"
            );
        }
    }
}
