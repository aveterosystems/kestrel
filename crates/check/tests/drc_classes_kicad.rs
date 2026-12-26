//! Net classes changed and written by us: that KiCad opens the project, and that its check then finds as many more
//! faults as ours does. Two filled areas are left out: KiCad 10.0.0 misses some that are too near each other, as
//! `known/boards.rs` says of other boards.
//!
//! It needs the boards of `scripts/corpus.sh` and a `kicad-cli`, installed as usual or named by `KICAD_CLI`. Run it with
//! `cargo test --release -p ecad-check --test drc_classes_kicad -- --ignored --nocapture`.

mod boards;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use boards::names::{Key, Words, key, name_in_report, name_of};
use boards::{corpus, draw};
use ecad_check::drc::{Checked, Kind, Progress};
use ecad_kicad::{load_board, load_settings, read_net_settings, write_net_settings};
use ecad_model::{NetSettings, Nm, mm};
use ecad_rules::{ItemId, Rules};

const CLEARANCE: &str = "clearance";

/// A board in a folder of its own, which goes away with the test.
struct Copy(PathBuf);

impl Copy {
    fn of(name: &str) -> Self {
        let from = corpus().join("kicad").join(name);
        let folder = std::env::temp_dir().join(format!("ecad-classes-kicad-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for ending in ["kicad_pcb", "kicad_pro", "kicad_dru"] {
            let file = from.with_extension(ending);
            if file.exists() {
                std::fs::copy(file, folder.join("t").with_extension(ending)).unwrap();
            }
        }
        Self(folder)
    }

    fn board(&self) -> PathBuf {
        self.0.join("t.kicad_pcb")
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn kicad_cli() -> PathBuf {
    let usual = "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli";
    let found = if Path::new(usual).exists() { usual } else { "kicad-cli" };
    std::env::var("KICAD_CLI").map_or_else(|_| found.into(), PathBuf::from)
}

/// What is too close to what, for KiCad. It tells of a pair once for each layer, which is one fault here.
fn theirs(path: &Path) -> BTreeSet<Key> {
    let report = path.with_extension("json");
    let args = [
        "pcb",
        "drc",
        "--format",
        "json",
        "--severity-all",
        "--all-track-errors",
        "-o",
    ];
    let out = Command::new(kicad_cli())
        .args(args)
        .args([&*report, path])
        .output()
        .expect("kicad-cli runs");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let found: serde_json::Value = serde_json::from_slice(&std::fs::read(report).unwrap()).unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    let words = Words::of(&text);
    let pair = |one: &serde_json::Value| {
        let items = one["items"].as_array().unwrap();
        key(
            CLEARANCE,
            items.iter().map(|item| name_in_report(item, &words)).collect(),
        )
    };
    let all = found["violations"].as_array().unwrap();
    assert!(all.len() < 499, "it stops looking there");
    let is_area = |item: &serde_json::Value| {
        let words = item["description"].as_str().unwrap();
        words.starts_with("Zone") || words.starts_with("Teardrop")
    };
    let is_of_areas = |one: &serde_json::Value| one["items"].as_array().unwrap().iter().all(is_area);
    let found = all.iter().filter(|one| one["type"] == CLEARANCE);
    found.filter(|one| !is_of_areas(one)).map(pair).collect()
}

/// The same for us, by the project as it is on disk.
fn ours(path: &Path) -> BTreeSet<Key> {
    let mut loaded = load_board(path).unwrap();
    loaded.board.net_settings = read_net_settings(&path.with_extension("kicad_pro")).into();
    loaded.board.settle_classes();
    let settings = load_settings(path, &loaded).unwrap();
    let checked = Checked::new(Rules::new(&loaded.board, &settings, draw), &Progress::default()).unwrap();
    let found = checked.findings();
    let is_area = |id: &ItemId| matches!(id, ItemId::Zone(_));
    let found = found.iter().filter(|one| one.kind == Kind::Clearance);
    let found = found.filter(|one| !one.items.iter().all(is_area));
    found
        .map(|one| key(CLEARANCE, one.items.iter().map(|&id| name_of(&loaded, id)).collect()))
        .collect()
}

fn write(path: &Path, change: impl FnOnce(&mut NetSettings)) {
    let project = path.with_extension("kicad_pro");
    let before = read_net_settings(&project);
    let mut after = before.clone();
    change(&mut after);
    write_net_settings(&project, &before, &after).unwrap();
}

#[test]
#[ignore = "needs the KiCad corpus and kicad-cli"]
fn a_clearance_that_is_changed_counts_the_same_for_kicad() {
    for (name, net, clearances) in [
        (
            "demos/royalblue54L_feather/RoyalBlue54L-Feather",
            "/Debugger/nRF52_VDD",
            [mm(0.17), mm(0.25)],
        ),
        ("demos/cm5_minima/CM5_MINIMA_3", "+3V3_PI", [mm(0.17), mm(0.25)]),
    ] {
        let copy = Copy::of(name);
        let board = copy.board();
        let counts = |what: &str| {
            let counts = (theirs(&board), ours(&board));
            println!("{name}, {what}: KiCad {}, ours {}", counts.0.len(), counts.1.len());
            assert_eq!(counts.0, counts.1, "{name}, {what}");
            counts.0.len()
        };
        let as_it_was = counts("as it was");
        for clearance in clearances {
            write(&board, |nets| own_class(nets, net, clearance));
            let now = counts(&format!("{net} in a class with {} mm", clearance as f64 / 1e6));
            assert!(now > as_it_was, "it makes a difference");
        }
    }
}

/// Puts a net in a new class with a clearance and a colour, or gives that class another clearance.
fn own_class(nets: &mut NetSettings, net: &str, clearance: Nm) {
    use ecad_model::{ClassPattern, ClassSettings, NetClass};
    if nets.class("Wide").is_none() {
        let values = NetClass {
            name: "Wide".into(),
            ..NetClass::default()
        };
        nets.classes.push(ClassSettings {
            board_colour: Some(0x2b9fe0),
            ..ClassSettings::new(values, -1)
        });
        nets.patterns.push(ClassPattern {
            pattern: net.into(),
            class: "Wide".into(),
        });
        nets.colours.insert(net.into(), 0xe5484d);
    }
    let mut classes = nets.classes.iter_mut();
    let wide = classes.find(|class| &*class.values.name == "Wide").unwrap();
    wide.values.clearance = Some(clearance);
}
