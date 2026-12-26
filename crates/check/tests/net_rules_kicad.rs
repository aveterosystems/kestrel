//! What KiCad's own program finds once a net has settings, beside what we find: for each setting just inside and just
//! past what the board has. Only what the settings bring is compared, as the boards have faults of their own.
//!
//! Run it with `cargo test --release -p ecad-check --test net_rules_kicad -- --ignored --nocapture`.

mod boards;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use boards::names::{Key, Words, key, name_in_report, name_of};
use boards::{corpus, draw};
use ecad_check::drc::{Checked, Finding, Kind, Progress};
use ecad_connect::Connectivity;
use ecad_kicad::{LoadedBoard, load_board, load_settings};
use ecad_model::*;
use ecad_rules::{NetRange, NetRules, Rules};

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

struct Trial {
    folder: PathBuf,
    path: PathBuf,
    loaded: LoadedBoard,
    settings: DesignSettings,
    plain: [BTreeSet<Key>; 2],
}

impl Drop for Trial {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Trial {
    fn new(path: &Path) -> Self {
        let loaded = load_board(path).unwrap();
        let settings = load_settings(path, &loaded).unwrap();
        let folder = std::env::temp_dir().join(format!("ecad-net-rules-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let copy = folder.join("board.kicad_pcb");
        std::fs::copy(path, &copy).unwrap();
        std::fs::copy(path.with_extension("kicad_pro"), folder.join("board.kicad_pro")).unwrap();
        let mut trial = Self {
            folder,
            path: copy,
            loaded,
            settings,
            plain: Default::default(),
        };
        let plain = trial.found(None, &trial.loaded.board.net_routing.clone());
        trial.plain = plain;
        trial
    }

    fn rules(&self) -> Rules {
        Rules::new(&self.loaded.board, &self.settings, draw)
    }

    /// Everything that KiCad finds and that we find with this rule file.
    fn found(
        &self,
        text: Option<&str>,
        routing: &std::sync::Arc<std::collections::BTreeMap<std::sync::Arc<str>, NetRouting>>,
    ) -> [BTreeSet<Key>; 2] {
        let text = text.unwrap_or("(version 1)\n");
        std::fs::write(self.path.with_extension("kicad_dru"), text).unwrap();
        let board = Board {
            custom_rules: Some(text.into()),
            net_routing: routing.clone(),
            ..self.loaded.board.clone()
        };
        let checked = Checked::new(Rules::new(&board, &self.settings, draw), &Progress::default()).unwrap();
        assert_eq!(checked.rules().problems(), []);
        let findings = checked.findings().into_iter();
        let ours = findings.filter(|f| f.severity != Severity::Ignore);
        [self.by_kicad(), ours.map(|f| self.key(&f)).collect()]
    }

    fn by_kicad(&self) -> BTreeSet<Key> {
        let report = self.path.with_extension("json");
        let run = Command::new("/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli")
            .args(["pcb", "drc", "--format", "json", "--severity-all", "--all-track-errors"])
            .args(["--units", "mm", "-o"])
            .arg(&report)
            .arg(&self.path)
            .output()
            .unwrap();
        assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
        let json: serde_json::Value = serde_json::from_slice(&std::fs::read(report).unwrap()).unwrap();
        let text = String::from_utf8_lossy(&self.loaded.tree.to_bytes()).into_owned();
        let words = Words::of(&text);
        let of = |one: &serde_json::Value| {
            let kind = one["type"].as_str().unwrap();
            let items = one["items"].as_array().unwrap().iter();
            let names = match is_about_net(kind) {
                true => items.map(boards::names::nets_in_report).collect(),
                false => items.map(|item| name_in_report(item, &words)).collect(),
            };
            key(kind, names)
        };
        json["violations"].as_array().unwrap().iter().map(of).collect()
    }

    fn key(&self, finding: &Finding) -> Key {
        let kind = finding.kind.key();
        let items = finding.items.iter();
        let names = match is_about_net(kind) {
            true => items.map(|&id| boards::names::net_of(&self.loaded, id)).collect(),
            false => items.map(|&id| name_of(&self.loaded, id)).collect(),
        };
        key(kind, names)
    }

    /// What KiCad and we find of a kind that is not found without the settings.
    fn brought(&self, net: NetId, kind: Kind, change: impl FnOnce(&mut NetRules)) -> [BTreeSet<Key>; 2] {
        let rules = self.rules();
        let mut settings = rules.net_rules(net);
        change(&mut settings);
        let done = rules.change_nets(&[(net, settings)]).unwrap();
        let found = self.found(done.custom_rules.as_deref(), &done.net_routing);
        let mut new = found.into_iter().zip(&self.plain).map(|(found, plain)| {
            let new = found.difference(plain).filter(|(k, _)| k == kind.key());
            new.cloned().collect::<BTreeSet<Key>>()
        });
        [new.next().unwrap(), new.next().unwrap()]
    }

    /// How long KiCad says a net is, once a limit makes it say so.
    fn length_by_kicad(&self, net: NetId) -> Nm {
        self.brought(net, Kind::Length, |own| own.length.max = Some(1));
        let report = std::fs::read(self.path.with_extension("json")).unwrap();
        let json: serde_json::Value = serde_json::from_slice(&report).unwrap();
        let mut all = json["violations"].as_array().unwrap().iter();
        let one = all.find(|one| one["type"] == Kind::Length.key()).unwrap();
        let said = one["description"].as_str().unwrap();
        let figure = said.split("actual ").nth(1).and_then(|rest| rest.split(' ').next());
        mm(figure.unwrap_or_else(|| panic!("{said}")).parse().unwrap())
    }

    /// The net with the most tracks that also has vias, if the board has vias, but no more of either than KiCad tells.
    fn net(&self) -> NetId {
        let board = &self.loaded.board;
        let count = |net: NetId| {
            let tracks = board.tracks.iter().filter(|t| t.net == net).count();
            (tracks, board.vias.iter().filter(|v| v.net == net).count())
        };
        let nets = (1..board.nets.len() as u32).map(NetId);
        let fits = nets.filter(|net| count(*net).0 < 150 && !board.zones.iter().any(|z| z.net == *net));
        fits.max_by_key(|net| (count(*net).1.min(1), count(*net).0)).unwrap()
    }
}

fn is_about_net(kind: &str) -> bool {
    [Kind::Length, Kind::ViaCount].iter().any(|k| k.key() == kind)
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
    let mut told = 0;
    for name in BOARDS {
        let trial = Trial::new(&corpus().join("kicad/demos").join(name));
        let (board, net) = (&trial.loaded.board, trial.net());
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
        let limits: [(&str, Kind, Pick, [Option<Nm>; 2], Nm, Nm); 5] = [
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
        let (board, net) = (&trial.loaded.board, trial.net());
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
