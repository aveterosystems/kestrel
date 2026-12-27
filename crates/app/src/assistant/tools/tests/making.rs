//! Making parts that no library has: the files of the project follow what the user decides, and undo.

use std::{
    collections::BTreeMap,
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
};

use ecad_assist::Tools;
use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::json;

use super::{circuits::empty, reader_of};
use crate::{
    design::open::open_design,
    parts::tests::Project,
    proposals::Offer,
    workspace::{Workspace, tests::open},
};

/// A sensor with three pads, on a sheet and on the board if `is_used`.
fn proposed(view: &Entity<Workspace>, is_used: bool, cx: &mut VisualTestContext) -> Offer {
    let (tools, ..) = reader_of(view, cx);
    let call = |name: &str, given| tools.call(name, &given).unwrap_or_else(|why| panic!("{name}: {why}"));
    let pads = "1, -1, -0.5, 0.6, 0.4\n2, -1, 0.5, 0.6, 0.4\n3, 1, 0, 0.6, 0.4";
    call(
        "make_footprint",
        json!({ "style": "drawn", "name": "SENSOR", "source": "SENSOR datasheet, page 9", "body": [2, 2], "pads": pads }),
    );
    call(
        "make_symbol",
        json!({ "name": "SENSOR", "footprint": "Project_parts:SENSOR", "source": "SENSOR datasheet, page 3",
                "pins": "number, name, type\n1, VDD, power\n2, GND, ground\n3, OUT, output" }),
    );
    if is_used {
        let found = call("find_parts", json!({ "words": "SENSOR" }));
        assert!(found.contains("Project_parts:SENSOR"), "{found}");
        let pins = call("read_symbols", json!({ "symbols": ["Project_parts:SENSOR"] }));
        assert!(
            pins.contains("3 OUT, output") && pins.contains("Project_parts:SENSOR"),
            "{pins}"
        );
        let part = json!({ "reference": "U1", "symbol": "Project_parts:SENSOR" });
        call(
            "draw_circuit",
            json!({ "parts": [part], "nets": [{ "name": "GND", "pins": ["U1.GND"] }] }),
        );
        let brought = call("update_board", json!({}));
        assert!(brought.starts_with("Added U1"), "{brought}");
        let checks = call("run_checks", json!({ "of": "board", "kind": "library" }));
        assert!(!checks.contains("SENSOR"), "{checks}");
    }
    let offer = tools.bench.lock().unwrap().offer().unwrap();
    assert_eq!(offer.made.all().len(), 2);
    offer
}

/// Every file below a folder with what it holds, told in short. The copies from before a save don't count.
fn files(folder: &Path) -> BTreeMap<String, u64> {
    let mut all = BTreeMap::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            all.extend(files(&path));
        } else if !name.ends_with("-bak") {
            let mut held = DefaultHasher::new();
            std::fs::read(&path).unwrap().hash(&mut held);
            all.insert(name, held.finish());
        }
    }
    all
}

fn window<'a>(folder: &Project, cx: &'a mut TestAppContext) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let (view, cx) = open(open_design(&empty(folder)).unwrap(), cx);
    view.update(cx, |this, _| this.parts.places = folder.places());
    (view, cx)
}

fn update(
    view: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    change: impl FnOnce(&mut Workspace, &mut gpui::Context<Workspace>),
) {
    view.update(cx, change);
    cx.run_until_parked();
}

#[gpui::test]
fn made_parts_are_written_once_accepted_and_go_when_undone(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = window(&folder, cx);
    let project = folder.path().join("amplifier");
    let before = files(&project);

    let offer = proposed(&view, true, cx);
    update(&view, cx, |this, cx| this.propose(offer, cx));
    view.read_with(cx, |this, _| {
        assert!(this.is_trying() && this.design.made.all().len() == 2);
        assert_eq!(this.design.board.footprints[0].pads.len(), 3);
    });
    assert_eq!(files(&project), before, "looking at it writes nothing");
    update(&view, cx, |this, cx| this.reject_proposal(cx));
    view.read_with(cx, |this, _| {
        assert!(this.design.made.is_empty() && !this.design.has_board)
    });
    assert_eq!(files(&project), before);

    let offer = proposed(&view, true, cx);
    update(&view, cx, |this, cx| this.propose(offer, cx));
    update(&view, cx, |this, cx| this.accept_proposal(cx));
    let after = files(&project);
    let text = |name: &str| String::from_utf8(std::fs::read(project.join(name)).unwrap()).unwrap();
    assert!(text("Project_parts.kicad_sym").contains("(symbol \"SENSOR\""));
    assert!(text("Project_parts.pretty/SENSOR.kicad_mod").contains("SENSOR datasheet, page 9"));
    for table in ["sym-lib-table", "fp-lib-table"] {
        assert!(text(table).contains("Project_parts"), "{table}");
    }
    let is_found = view.read_with(cx, |this, _| {
        assert!(this.design.made.is_empty());
        let index = &this.libraries().search().index.clone();
        index.find_symbol("Project_parts:SENSOR").is_some() && index.find_footprint("Project_parts:SENSOR").is_some()
    });
    assert!(is_found);

    update(&view, cx, |this, cx| this.step_both(true, true, cx));
    assert_eq!(files(&project), before, "undone");
    assert!(!project.join("Project_parts.pretty").exists());
    update(&view, cx, |this, cx| this.step_both(false, true, cx));
    assert_eq!(files(&project), after, "redone");

    // Someone else has added to the library since.
    std::fs::write(project.join("Project_parts.kicad_sym"), "mine").unwrap();
    update(&view, cx, |this, cx| this.step_both(true, true, cx));
    assert_eq!(text("Project_parts.kicad_sym"), "mine");
    view.read_with(cx, |this, _| {
        let said = this
            .toast
            .as_ref()
            .map(|toast| toast.text.to_string())
            .unwrap_or_default();
        assert!(
            said.starts_with("The new parts stay in the project's library. Project_parts.kicad_sym"),
            "{said}"
        );
    });
}

#[gpui::test]
fn parts_that_nothing_uses_are_kept_by_themselves(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = window(&folder, cx);
    let project = folder.path().join("amplifier");
    let offer = proposed(&view, false, cx);
    update(&view, cx, |this, cx| this.propose(offer, cx));
    update(&view, cx, |this, cx| this.accept_proposal(cx));
    assert!(project.join("Project_parts.kicad_sym").exists());
    let (tools, ..) = reader_of(&view, cx);
    let again =
        json!({ "style": "drawn", "name": "SENSOR", "source": "Page 9", "body": [2, 2], "pads": "1, 0, 0, 1, 1" });
    let again = tools.call("make_footprint", &again).unwrap_err();
    assert_eq!(
        again,
        "The project has a Project_parts:SENSOR already. Give another name."
    );
}

#[gpui::test]
fn parts_that_a_saved_project_needs_stay(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = window(&folder, cx);
    let project = folder.path().join("amplifier");
    let offer = proposed(&view, true, cx);
    update(&view, cx, |this, cx| this.propose(offer, cx));
    update(&view, cx, |this, cx| this.accept_proposal(cx));
    let saving = view.clone();
    cx.update(|window, cx| saving.update(cx, |this, cx| this.run("save", window, cx)));
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert!(!this.has_changes()));
    update(&view, cx, |this, cx| this.step_both(true, true, cx));
    view.read_with(cx, |this, _| assert_eq!(this.design.board.footprints.len(), 0));
    // The project on disk has them still.
    assert!(project.join("Project_parts.kicad_sym").exists());
    assert!(project.join("Project_parts.pretty/SENSOR.kicad_mod").exists());
}
