//! Parts of the installed libraries on a real board and on a new sheet, saved, and read again by KiCad.

use std::{collections::BTreeMap, fs, path::Path, process::Command};

use ecad_kicad::KicadFolders;
use ecad_parts::OwnLibrary;
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};

use super::{Project, click, in_the_middle, is_shown};
use crate::{
    design::open::open_design,
    editing::Then,
    parts::places::Places,
    workspace::{View, Workspace, tests::open},
};

/// Parts that are drawn in different ways: many pins, stacked pins, pins through the board, and one of two pads.
const PARTS: [&str; 5] = [
    "STM32G031K8Tx",
    "TPS54302",
    "NE555P",
    "USB_C_Receptacle_USB2.0_16P",
    "R_Small",
];

/// Runs `kicad-cli`. `$KICAD_CLI` can say where it is.
fn kicad(arguments: &[&str], from: &Path, to: &Path) {
    let usual = "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli";
    let program = std::env::var("KICAD_CLI").unwrap_or_else(|_| usual.into());
    let run = Command::new(program)
        .args(arguments)
        .arg("-o")
        .args([to, from])
        .output();
    let run = run.unwrap();
    assert!(run.status.success(), "{run:?}");
}

/// What KiCad's checks say about a board or a schematic, by kind and with the things it is about.
fn checked_by_kicad(file: &Path) -> Vec<(String, String)> {
    let is_board = file.extension().is_some_and(|end| end == "kicad_pcb");
    let check = if is_board { ["pcb", "drc"] } else { ["sch", "erc"] };
    let to = file.with_extension("json");
    kicad(
        &[&check[..], &["--format", "json", "--severity-all"]].concat(),
        file,
        &to,
    );
    let report: serde_json::Value = serde_json::from_slice(&fs::read(to).unwrap()).unwrap();
    let whole = std::slice::from_ref(&report);
    let parts = if is_board {
        whole
    } else {
        report["sheets"].as_array().unwrap()
    };
    let found = parts.iter().flat_map(|part| part["violations"].as_array().unwrap());
    let found = found.map(|one| (one["type"].as_str().unwrap().to_owned(), one["items"].to_string()));
    found.collect()
}

fn kinds(found: &[(String, String)]) -> BTreeMap<&str, usize> {
    let mut kinds = BTreeMap::new();
    for (kind, _) in found {
        *kinds.entry(&**kind).or_default() += 1;
    }
    kinds
}

/// A window on a design, with the libraries of this computer and nothing written among them.
fn window<'a>(
    project: &Project,
    file: &Path,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let (view, cx) = open(open_design(file).unwrap(), cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.simulate_resize(gpui::size(gpui::px(1480.), gpui::px(872.)));
    view.update(cx, |this, _| {
        this.file = Some(file.to_owned());
        this.parts.places = Places {
            folders: KicadFolders::installed().unwrap(),
            own: Some(OwnLibrary::in_folder(&project.0.join("own"))),
            index: project.0.join("index.json"),
        };
    });
    cx.run_until_parked();
    (view, cx)
}

/// Finds a part by its name and takes it in hand.
fn take(view: &Entity<Workspace>, keys: &str, part: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
    assert!(is_shown("parts window", cx), "{part}");
    cx.simulate_input(part);
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert_eq!(this.parts.part.as_ref().unwrap().name(), part);
        assert_eq!(this.why_not_place(), None, "{part}");
    });
    click("place part", cx);
}

#[gpui::test]
#[ignore = "needs the corpus and KiCad with its libraries, run without --release"]
fn parts_of_the_installed_libraries_end_up_on_a_board_as_kicad_has_them(cx: &mut TestAppContext) {
    let project = Project::new();
    let home = std::env::var("HOME").unwrap();
    let root = std::env::var("ECAD_CORPUS").unwrap_or(format!("{home}/.cache/ecad-corpus"));
    let demo = Path::new(&root).join("kicad/demos/pic_programmer");
    for end in ["kicad_pcb", "kicad_pro", "kicad_sch"] {
        let name = format!("pic_programmer.{end}");
        fs::copy(demo.join(&name), project.0.join(&name)).unwrap();
    }
    let file = project.0.join("pic_programmer.kicad_pcb");
    let before = checked_by_kicad(&file);
    let (view, cx) = window(&project, &file, cx);
    let count = view.read_with(cx, |this, _| this.design.board.footprints.len());
    for (n, part) in PARTS.into_iter().enumerate() {
        take(&view, "p c", part, cx);
        view.read_with(cx, |this, _| assert!(this.editing.carried.is_some(), "{part}"));
        let pane = view.read_with(cx, |this, _| this.sliding.drawn.panes[1]);
        let at = gpui::point(gpui::px(pane.x + 60. + 80. * n as f32), gpui::px(pane.y + 90.));
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
        view.read_with(cx, |this, _| {
            assert!(this.editing.carried.is_none(), "{part}");
            assert_eq!(this.design.board.footprints.len(), count + n + 1, "{part}");
        });
    }
    view.read_with(cx, |this, _| {
        assert_eq!(this.design.board.footprints.len(), count + PARTS.len())
    });
    view.update_in(cx, |this, window, cx| this.save(Then::Nothing, window, cx));
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert!(!this.has_changes()));
    let after = checked_by_kicad(&file);
    println!("before {:?}\nafter  {:?}", kinds(&before), kinds(&after));
    let placed: Vec<String> = view.read_with(cx, |this, _| {
        let new = this.design.board.footprints[count..].iter();
        new.map(|footprint| format!("Footprint {}", footprint.reference()))
            .collect()
    });
    let differs = |(kind, items): &&(String, String)| {
        kind.starts_with("lib_footprint") && placed.iter().any(|name| items.contains(&format!("{name}\"")))
    };
    let differing: Vec<_> = after.iter().filter(differs).collect();
    assert!(differing.is_empty(), "{differing:#?}");
}

#[gpui::test]
#[ignore = "needs KiCad with its libraries, run without --release"]
fn parts_of_the_installed_libraries_end_up_in_a_schematic_as_kicad_has_them(cx: &mut TestAppContext) {
    let project = Project::new();
    let file = ecad_kicad::new_project(&project.0.join("new")).unwrap();
    let top = file.with_extension("kicad_sch");
    let (view, cx) = window(&project, &file, cx);
    view.update(cx, |this, cx| this.set_view(View::Schematic, cx));
    cx.run_until_parked();
    let mut chosen = vec![];
    for (n, part) in PARTS.into_iter().enumerate() {
        take(&view, "p p", part, cx);
        chosen.push(view.read_with(cx, |this, _| {
            this.parts.part.as_ref().unwrap().footprint.clone().unwrap()
        }));
        in_the_middle(&view, 160. * n as f32 - 320., cx);
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        view.read_with(cx, |this, _| {
            assert_eq!(this.design.schematic.sheets[0].symbols.len(), n + 1, "{part}")
        });
    }
    view.update_in(cx, |this, window, cx| this.save(Then::Nothing, window, cx));
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert!(!this.has_changes()));
    let found = checked_by_kicad(&top);
    println!("{:?}", kinds(&found));
    // KiCad compares each symbol with the one in its library, and looks for its footprint.
    let differing: Vec<_> = found
        .iter()
        .filter(|(kind, _)| kind.starts_with("lib_") || kind.starts_with("footprint"))
        .collect();
    assert!(differing.is_empty(), "{differing:#?}");
    let list = top.with_extension("net");
    kicad(&["sch", "export", "netlist"], &top, &list);
    let list = fs::read_to_string(list).unwrap();
    for footprint in chosen {
        assert!(list.contains(&format!("(footprint \"{footprint}\")")), "{footprint}");
    }
}
