//! Names and neck-downs that KiCad's own program reads from our rules, on boards of a few tracks.
//!
//! Run it with `cargo test --release -p ecad-check --test net_rules_kicad_small -- --ignored`.

mod boards;
mod net_trial;

use std::collections::BTreeSet;

use boards::names::Key;
use ecad_model::*;
use ecad_rules::NetRules;
use net_trial::Trial;

/// Names that KiCad's own schematics give, or let one type.
const NAMES: [&str; 12] = [
    "/Power supply/+3V3",
    "it's",
    "say \"hi\"",
    "/MCU/~{RST}",
    "D[0..7]",
    "Größe µ 信号",
    "back\\slash",
    "Net-(U1-Pad(3))",
    "{braces}",
    "$5",
    "50% #1",
    "A && B == 'C'",
];

#[test]
#[ignore = "needs KiCad"]
fn kicad_reads_every_kind_of_name() {
    let folder = std::env::temp_dir().join(format!("ecad-net-names-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("names.kicad_pcb");
    let quoted = |name: &str| name.replace('\\', "\\\\").replace('"', "\\\"");
    let mut text = String::from(
        "(kicad_pcb (version 20241229) (generator \"test\") (general (thickness 1.6))
        (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user)) (net 0 \"\")\n",
    );
    for (n, name) in NAMES.iter().chain(&["plain"]).enumerate() {
        let n = n + 1;
        text += &format!("(net {n} \"{}\")\n", quoted(name));
        text += &format!("(segment (start 0 {n}) (end 5 {n}) (width 0.25) (layer \"F.Cu\") (net {n})");
        text += &format!(" (uuid \"00000000-0000-0000-0000-0000000000{n:02}\"))\n");
    }
    std::fs::write(&path, text + ")").unwrap();
    std::fs::write(path.with_extension("kicad_pro"), "{}").unwrap();
    let trial = Trial::new(&path);
    let rules = trial.rules();
    let nets = (1..=NAMES.len() as u32).map(NetId);
    let settings = nets.map(|net| {
        let mut own = rules.net_rules(net);
        own.track_width.min = Some(mm(0.3));
        (net, own)
    });
    let done = rules.change_nets(&settings.collect::<Vec<_>>()).unwrap();
    let [theirs, ours] = trial.found(done.custom_rules.as_deref(), &done.net_routing);
    let _ = std::fs::remove_dir_all(&folder);
    let widths = |all: BTreeSet<Key>| {
        all.into_iter()
            .filter(|(kind, _)| kind == "track_width")
            .collect::<Vec<_>>()
    };
    let (theirs, ours) = (widths(theirs), widths(ours));
    assert_eq!(theirs, ours);
    assert_eq!(ours.len(), NAMES.len(), "all but the plain one");
}

/// Where KiCad and we differ about neck-downs: it lets each piece through that touches the courtyard of a part, however
/// long, and we let through what is near a pad along the track, whether its part has a courtyard or not.
#[test]
#[ignore = "needs KiCad"]
fn neck_downs_are_told_as_far_as_kicad_can() {
    let folder = std::env::temp_dir().join(format!("ecad-neck-downs-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("necks.kicad_pcb");
    let part = |y: u32, courtyard: &str| {
        format!(
            "(footprint \"P\" (layer \"F.Cu\") (at 0 {y}) (uuid \"10000000-0000-0000-0000-0000000000{y:02}\") {courtyard}
            (pad \"1\" smd circle (at 0 0) (size 1 1) (layers \"F.Cu\") (net 1 \"A\")
                (uuid \"20000000-0000-0000-0000-0000000000{y:02}\")))\n"
        )
    };
    // It reaches 1 mm to each side.
    let courtyard =
        "(fp_rect (start -1 -1) (end 1 1) (stroke (width 0.05) (type solid)) (fill no) (layer \"F.CrtYd\"))";
    let track = |n: u32, y: u32, from: f64, to: f64| {
        format!(
            "(segment (start {from} {y}) (end {to} {y}) (width 0.2) (layer \"F.Cu\") (net 1)
            (uuid \"00000000-0000-0000-0000-0000000000{n:02}\"))\n"
        )
    };
    let text = String::from(
        "(kicad_pcb (version 20241229) (generator \"test\") (general (thickness 1.6))
        (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user) (31 \"F.CrtYd\" user \"F.Courtyard\"))
        (net 0 \"\") (net 1 \"A\")\n",
    ) + &[10, 20, 40].map(|y| part(y, courtyard)).concat()
        + &part(30, "")
        // 1.5 mm from the pad, which is as long as it may be.
        + &track(1, 10, 0.0, 2.0)
        // 5.5 mm from it.
        + &track(2, 20, 0.0, 6.0)
        // At a part without a courtyard.
        + &track(3, 30, 0.0, 2.0)
        // The same as the first in two pieces, of which the second is past the courtyard.
        + &track(4, 40, 0.0, 1.4)
        + &track(5, 40, 1.4, 2.0)
        // At no part.
        + &track(6, 50, 0.0, 1.0)
        + ")";
    std::fs::write(&path, text).unwrap();
    std::fs::write(path.with_extension("kicad_pro"), "{}").unwrap();
    let trial = Trial::new(&path);
    let rules = trial.rules();
    let mut own = rules.net_rules(NetId(1));
    own.track_width.min = Some(mm(0.4));
    let told = |own: &NetRules| {
        let done = rules.change_nets(&[(NetId(1), own.clone())]).unwrap();
        let kinds = ["track_width", "neck_down_length"];
        trial.found(done.custom_rules.as_deref(), &done.net_routing).map(|all| {
            let ours = all.into_iter().filter(|(kind, _)| kinds.contains(&kind.as_str()));
            let track = |names: Vec<String>| {
                names
                    .into_iter()
                    .find_map(|name| name.strip_prefix("00000000-")?[24..].parse::<u32>().ok())
            };
            ours.filter_map(|(_, names)| track(names)).collect::<BTreeSet<u32>>()
        })
    };
    // Without a neck-down all are too narrow.
    let all = BTreeSet::from([1, 2, 3, 4, 5, 6]);
    assert_eq!(told(&own), [all.clone(), all]);
    own.routing.neck = Some(NeckDown {
        width: mm(0.2),
        longest: mm(1.5),
    });
    assert_eq!(told(&own), [BTreeSet::from([3, 5, 6]), BTreeSet::from([2, 6])]);
    let _ = std::fs::remove_dir_all(&folder);
}
