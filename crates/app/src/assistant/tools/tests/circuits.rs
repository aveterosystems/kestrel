//! Building circuits on an empty sheet, and bringing them to a board that has nothing on it.

use std::path::PathBuf;

use ecad_assist::Tools;
use gpui::TestAppContext;
use serde_json::json;

use super::reader_of;
use crate::{
    design::open::open_design,
    parts::{places::Places, tests::Project},
    workspace::{Workspace, tests::open},
};

/// An empty project beside a small library, with that library to use.
pub(super) fn empty(folder: &Project) -> PathBuf {
    let project = ecad_kicad::new_project(&folder.path().join("amplifier")).unwrap();
    let table = |name: &str| std::fs::read_to_string(folder.path().join(name)).unwrap();
    for name in ["sym-lib-table", "fp-lib-table"] {
        folder.write(
            &format!("amplifier/{name}"),
            &table(name).replace("KIPRJMOD}", "KIPRJMOD}/.."),
        );
    }
    project
}

#[gpui::test]
fn what_can_t_be_drawn_is_refused_with_what_can(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = open(open_design(&empty(&folder)).unwrap(), cx);
    view.update(cx, |this, _| this.parts.places = folder.places());
    let (tools, ..) = reader_of(&view, cx);
    let refused = |given| tools.call("draw_circuit", &given).unwrap_err();
    let r1 = json!({ "reference": "R1", "symbol": "Small:R" });
    for (given, why) in [
        (
            json!({}),
            "Say what to draw: parts, nets, notes, title_block, cut, unused or redraw.",
        ),
        (
            json!({ "parts": [{ "reference": "R1", "symbol": "Small:X" }] }),
            "There's no symbol Small:X. Look for it with find_parts.",
        ),
        (json!({ "parts": [r1, r1] }), "R1 is taken. R2 is free."),
        (
            json!({ "parts": [{ "reference": "R1", "symbol": "Small:R", "at": 3 }] }),
            "A new part has no at. It takes reference, symbol, value, footprint, fields, group.",
        ),
        (
            json!({ "parts": [r1], "nets": [{ "name": "A", "pins": ["R1.3"] }] }),
            "R1 has no pin 3. It has 1, 2.",
        ),
        (
            json!({ "parts": [r1], "nets": [{ "name": "A", "pins": ["R1.1"] }, { "pins": ["R1.1", "R1.2"] }] }),
            "R1.1 is in two nets, A and a net without a name. That would join them.",
        ),
        (
            json!({ "parts": [r1], "nets": [{ "name": "A", "pins": ["R1"] }] }),
            "R1 is no pin. Write its part and its number or name, such as U1.4.",
        ),
        (json!({ "parts": [r1], "sheet": "Power" }), "There is no sheet Power."),
    ] {
        let said = refused(given.clone());
        assert!(said.starts_with(why), "{given}: {said}");
    }
}

#[gpui::test]
fn a_whole_sheet_is_arranged(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = open(open_design(&empty(&folder)).unwrap(), cx);
    view.update(cx, |this, _| this.parts.places = folder.places());
    let (tools, ..) = reader_of(&view, cx);
    let r1 = json!({ "reference": "R1", "symbol": "Small:R" });
    let call = |given| tools.call("draw_circuit", &given);
    let refused = call(json!({ "redraw": ["all"] })).unwrap_err();
    assert_eq!(refused, "There are no parts to arrange.");
    call(json!({ "parts": [r1], "nets": [{ "name": "A", "pins": ["R1.1"] }] })).unwrap();
    let refused = call(json!({ "redraw": ["all"], "cut": ["R1.1"] })).unwrap_err();
    assert!(
        refused.starts_with("redraw \"all\" arranges the whole sheet"),
        "{refused}"
    );
    // The assistant may send the lists it has nothing for as well.
    let said = call(json!({ "redraw": ["all"], "parts": [], "nets": [] })).unwrap();
    assert!(
        said.starts_with("Everything stands where it would go.") || said.starts_with("Arranged 1 part."),
        "{said}"
    );
}

/// A chip comes with a word on its datasheet, as its values are chosen next. A resistor needs none.
#[gpui::test]
fn parts_whose_datasheet_was_not_read_are_named(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = open(open_design(&empty(&folder)).unwrap(), cx);
    view.update(cx, |this, _| this.parts.places = folder.places());
    let (tools, known, _) = reader_of(&view, cx);
    let draw = |parts: serde_json::Value| tools.call("draw_circuit", &json!({ "parts": parts })).unwrap();
    let resistor = draw(json!([{ "reference": "R1", "symbol": "Small:R" }]));
    assert!(!resistor.contains("Datasheets not read"), "{resistor}");
    let amplifiers = ["U1", "U2"].map(|reference| json!({ "reference": reference, "symbol": "Small:AMP4" }));
    let said = draw(json!(amplifiers));
    assert!(said.contains("Datasheets not read yet: U1 (AMP4). Read them"), "{said}");
    let unread = || tools.bench.lock().unwrap().offer().unwrap().unread;
    assert_eq!(unread(), ["U1"], "the card names it");
    known.documents.note(&known.document("Small:AMP4", None).unwrap());
    let said = draw(json!([{ "reference": "U3", "symbol": "Small:AMP4" }]));
    assert!(!said.contains("Datasheets not read"), "{said}");
    assert!(unread().is_empty());
}

#[gpui::test]
fn a_new_project_gets_a_circuit_and_a_board(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = open(open_design(&empty(&folder)).unwrap(), cx);
    view.update(cx, |this, _| this.parts.places = folder.places());
    let (tools, ..) = reader_of(&view, cx);
    let call = |name: &str, given| tools.call(name, &given).unwrap_or_else(|why| panic!("{name}: {why}"));

    let refused = tools.call("route_nets", &json!({ "nets": "*" })).unwrap_err();
    assert!(refused.contains("update_board"), "{refused}");
    call(
        "draw_circuit",
        json!({
            "parts": [
                { "reference": "U1", "symbol": "Small:AMP4" },
                { "reference": "R1", "symbol": "Small:R", "value": "10k", "footprint": "Small:R_0402" },
            ],
            "nets": [
                { "name": "SENSE", "pins": ["R1.1", "U1.IN"] },
                { "name": "OUT", "pins": ["R1.2", "U1.OUT"] },
            ],
        }),
    );
    let said = call("update_board", json!({}));
    assert!(
        said.starts_with("Added R1, U1, to the right of the board.\nDraft with 2 steps: 3 connections"),
        "{said}"
    );
    let again = call("update_board", json!({}));
    assert!(again.starts_with("The board has nothing to take"), "{again}");

    let stand = |cx: &gpui::VisualTestContext| {
        view.read_with(cx, |this, _| {
            let design = &this.design;
            let parts = design.has_board.then_some(design.board.footprints.len());
            (
                parts,
                design.facts.symbols.len(),
                design.schematic.sheets[0].symbols.len(),
            )
        })
    };
    let offer = tools.bench.lock().unwrap().offer().unwrap();
    view.update(cx, |this, cx| this.propose(offer, cx));
    cx.run_until_parked();
    assert_eq!(stand(cx), (Some(2), 2, 2));
    view.update(cx, |this, cx| this.show_proposal(false, cx));
    cx.run_until_parked();
    assert_eq!(stand(cx), (None, 0, 0));
    view.update(cx, |this, cx| this.accept_proposal(cx));
    cx.run_until_parked();
    assert_eq!(stand(cx), (Some(2), 2, 2));
    view.update(cx, |this, cx| this.step_both(true, false, cx));
    cx.run_until_parked();
    assert_eq!(stand(cx), (Some(0), 0, 0));
    view.update(cx, |this, cx| this.step_both(false, false, cx));
    cx.run_until_parked();
    assert_eq!(stand(cx), (Some(2), 2, 2));
}

/// Notes, the title block and a second sheet go into the draft, and all of it comes and goes in one step.
#[gpui::test]
fn a_block_has_a_note_and_goes_on_on_another_sheet(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = open(open_design(&empty(&folder)).unwrap(), cx);
    view.update(cx, |this, _| this.parts.places = folder.places());
    let (tools, ..) = reader_of(&view, cx);
    let part = |name: &str, group: &str| json!({ "reference": name, "symbol": "Small:R", "group": group });
    let call = |given| tools.call("draw_circuit", &given);
    let said = call(json!({
        "parts": [part("R1", "Divider"), part("R2", "Divider")],
        "nets": [{ "name": "MID", "pins": ["R1.2", "R2.1"], "all_sheets": true }],
        "notes": { "Divider": "Halves the supply." },
        "title_block": { "title": "Divider", "revision": "A" },
    }))
    .unwrap();
    assert!(said.contains("wrote 1 note, filled in the title block"), "{said}");
    let refused = call(json!({ "notes": { "Output": "5 V" } })).unwrap_err();
    assert_eq!(refused, "There's no block called “Output” on this sheet.");
    let refused = call(json!({ "title_block": { "author": "me" } })).unwrap_err();
    assert!(
        refused.starts_with("The title block has no author. It takes title"),
        "{refused}"
    );
    let load = json!({
        "sheet": "Load", "new_sheet": true,
        "parts": [part("R3", "Load")],
        "nets": [{ "name": "MID", "pins": ["R3.1"], "all_sheets": true }],
    });
    let said = call(load).unwrap();
    assert!(said.contains("Added R3") && said.contains("on Load"), "{said}");
    let again = json!({ "sheet": "Load", "new_sheet": true, "parts": [part("R4", "Load")] });
    let refused = call(again).unwrap_err();
    assert!(refused.starts_with("There's a sheet Load already."), "{refused}");
    let nets = tools.call("read_nets", &json!({ "nets": ["MID"] })).unwrap();
    assert!(nets.contains("R1.2") && nets.contains("R3.1"), "{nets}");

    let texts = |cx: &gpui::VisualTestContext| {
        view.read_with(cx, |this, _| {
            let schematic = &this.design.schematic;
            let title = schematic.sheets[0].title.title.to_string();
            (schematic.sheets.len(), schematic.sheets[0].texts.len(), title)
        })
    };
    let offer = tools.bench.lock().unwrap().offer().unwrap();
    view.update(cx, |this, cx| this.propose(offer, cx));
    view.update(cx, |this, cx| this.accept_proposal(cx));
    cx.run_until_parked();
    // The titles of both blocks of the first sheet, and the note.
    assert_eq!(texts(cx), (2, 3, "Divider".to_owned()));
    view.update(cx, |this, cx| this.step_both(true, true, cx));
    cx.run_until_parked();
    assert_eq!(texts(cx).1, 0);
    view.update(cx, |this, cx| this.step_both(false, true, cx));
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        this.save(crate::editing::Then::Nothing, window, cx)
    });
    cx.run_until_parked();
    let saved = open_design(&folder.path().join("amplifier/amplifier.kicad_pro")).unwrap();
    assert_eq!(saved.schematic.sheets[1].symbols.len(), 1);
}

/// The board changes before the sheets do, with the old sheets still there.
#[gpui::test]
fn layers_and_a_second_sheet_come_in_one_step(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = open(open_design(&empty(&folder)).unwrap(), cx);
    view.update(cx, |this, _| this.parts.places = folder.places());
    let (tools, ..) = reader_of(&view, cx);
    let part = |name: &str| json!({ "reference": name, "symbol": "Small:R", "group": name });
    tools.call("set_layers", &json!({ "copper_layers": 4 })).unwrap();
    tools.call("draw_circuit", &json!({ "parts": [part("R1")] })).unwrap();
    let second = json!({ "sheet": "Load", "new_sheet": true, "parts": [part("R2")] });
    tools.call("draw_circuit", &second).unwrap();
    let stands = |this: &Workspace| (this.design.schematic.sheets.len(), this.design.facts.copper.len());
    let offer = tools.bench.lock().unwrap().offer().unwrap();
    view.update(cx, |this, cx| this.propose(offer, cx));
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |this, _| stands(this)), (2, 4));
    view.update(cx, |this, cx| this.show_proposal(false, cx));
    cx.run_until_parked();
    let is_as_before = |this: &Workspace| this.design.schematic.sheets.len() == 1 && !this.design.has_board;
    assert!(view.read_with(cx, |this, _| is_as_before(this)));
}

/// A frame with nothing in it says nothing.
#[gpui::test]
fn a_block_goes_with_its_last_part(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = open(open_design(&empty(&folder)).unwrap(), cx);
    view.update(cx, |this, _| this.parts.places = folder.places());
    let (tools, ..) = reader_of(&view, cx);
    let part = |name: &str| json!({ "reference": name, "symbol": "Small:R", "group": name });
    let given = json!({ "parts": [part("R1"), part("R2")], "notes": { "R1": "Spare" } });
    tools.call("draw_circuit", &given).unwrap();
    tools.call("remove_from_sheet", &json!({ "parts": ["R1"] })).unwrap();
    let offer = tools.bench.lock().unwrap().offer().unwrap();
    view.update(cx, |this, cx| this.propose(offer, cx));
    cx.run_until_parked();
    let left = view.read_with(cx, |this, _| {
        let sheet = &this.design.schematic.sheets[0];
        (sheet.texts.len(), sheet.shapes.len())
    });
    assert_eq!(left, (1, 1));
}

/// A name that isn't on the sheet would make a second net the next time.
#[gpui::test]
fn a_later_step_joins_a_net_by_its_name_alone(cx: &mut TestAppContext) {
    let folder = Project::new();
    // A wire needs pins on the grid.
    let library = std::fs::read_to_string(folder.path().join("Small.kicad_sym")).unwrap();
    let library = library.replace("(at 0 5 270)", "(at 0 5.08 270)");
    folder.write("Small.kicad_sym", &library.replace("(at 0 -5 90)", "(at 0 -5.08 90)"));
    let (view, cx) = open(open_design(&empty(&folder)).unwrap(), cx);
    view.update(cx, |this, _| this.parts.places = folder.places());
    let (tools, ..) = reader_of(&view, cx);
    let part = |name: &str| json!({ "reference": name, "symbol": "Small:R", "group": "Divider" });
    let given = json!({ "parts": [part("R1"), part("R2")], "nets": [{ "name": "MID", "pins": ["R1.2", "R2.1"] }] });
    let said = tools.call("draw_circuit", &given).unwrap();
    assert!(
        !said.contains("No room for") && !said.contains("without a name"),
        "{said}"
    );
    let more = json!({ "parts": [part("R3")], "nets": [{ "name": "MID", "pins": ["R3.1"] }] });
    tools.call("draw_circuit", &more).unwrap();
    let nets = tools.call("read_parts", &json!({ "parts": ["R3"] })).unwrap();
    assert!(nets.contains("MID"), "{nets}");
    let net = tools.call("read_nets", &json!({ "nets": ["MID"] })).unwrap();
    assert!(["R1.2", "R2.1", "R3.1"].iter().all(|pin| net.contains(pin)), "{net}");
}

#[gpui::test]
fn open_pins_of_drawn_parts_are_marked_and_counted(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = open(open_design(&empty(&folder)).unwrap(), cx);
    view.update(cx, |this, _| this.parts.places = folder.places());
    let (tools, ..) = reader_of(&view, cx);
    let part = |reference: &str| json!({ "reference": reference, "symbol": "Small:R" });
    let drawn = json!({ "parts": [part("R1"), part("R2")], "nets": [{ "name": "MID", "pins": ["R1.2", "R2.1"] }] });
    tools.call("draw_circuit", &drawn).unwrap();
    let errors = || tools.call("run_checks", &json!({ "of": "schematic" })).unwrap();
    assert!(errors().contains("Pin not connected (error): 2"), "{}", errors());

    let joined = tools.call("draw_circuit", &json!({ "unused": ["R1.1", "R1.2"] }));
    assert!(joined.unwrap_err().starts_with("R1.2 is on MID, so it can't be marked"));
    let said = tools.call("draw_circuit", &json!({ "unused": ["R1.1"] })).unwrap();
    assert!(said.starts_with("Marked 1 pin as open."), "{said}");
    let said = tools
        .call("draw_circuit", &json!({ "unused": ["R1.1", "R2.2"] }))
        .unwrap();
    assert!(said.starts_with("Marked 1 pin as open."), "{said}");
    assert!(said.contains("Marked as open already: R1.1"), "{said}");
    let said = tools.call("draw_circuit", &json!({ "unused": ["R1.1"] })).unwrap();
    assert!(said.starts_with("Nothing to do."), "{said}");
    assert!(errors().starts_with("0 errors"), "{}", errors());
}

#[gpui::test]
#[ignore = "needs KiCad"]
fn a_supply_is_drawn_on_an_empty_sheet(cx: &mut TestAppContext) {
    let folder = Project::new();
    let project = ecad_kicad::new_project(&folder.path().join("supply")).unwrap();
    let (view, cx) = open(open_design(&project).unwrap(), cx);
    view.update(cx, |this, _| this.parts.places = Places::usual());
    let (tools, ..) = reader_of(&view, cx);
    let call = |name: &str, given| {
        let answer = tools.call(name, &given);
        println!("== {name}\n{}\n", answer.as_ref().unwrap_or_else(|why| why));
        answer
    };
    let part = |reference: &str, symbol: &str, value: &str| json!({ "reference": reference, "symbol": symbol, "value": value, "group": "3.3 V supply" });
    let supply = json!({
        "parts": [
            part("U1", "Regulator_Linear:AP2112K-3.3", "AP2112K-3.3"),
            part("C1", "Device:C", "1u"),
            part("C2", "Device:C", "1u"),
            part("J1", "Connector_Generic:Conn_01x02", "5 V in"),
            part("FLG1", "power:PWR_FLAG", "PWR_FLAG"),
            part("FLG2", "power:PWR_FLAG", "PWR_FLAG"),
        ],
        "nets": [
            { "name": "+5V", "pins": ["J1.1", "U1.VIN", "U1.EN", "C1.1", "FLG1.1"] },
            { "name": "+3V3", "pins": ["U1.VOUT", "C2.1"] },
            { "name": "GND", "pins": ["J1.2", "U1.GND", "C1.2", "C2.2", "FLG2.1"] },
        ],
        "unused": ["U1.4"],
    });
    let said = call("draw_circuit", supply.clone()).unwrap();
    assert!(said.contains("U1"), "{said}");
    let nets = call("read_nets", json!({ "nets": ["+3V3", "GND"] })).unwrap();
    assert!(nets.contains("2 pins: C2.1, U1.5 (VOUT)"), "{nets}");
    assert!(nets.contains("4 pins: C1.2, C2.2, J1.2 (Pin_2), U1.2 (GND)"), "{nets}");
    call("find", json!({ "words": "" })).unwrap();
    let checks = call("run_checks", json!({ "of": "schematic" })).unwrap();
    assert!(checks.contains("0 errors"), "{checks}");
    let brought = call("update_board", json!({})).unwrap();
    assert!(brought.starts_with("Added C1, C2, J1, U1"), "{brought}");
    let again = call("draw_circuit", supply).unwrap_err();
    assert!(again.starts_with("U1 is taken. U2 is free."), "{again}");
    call(
        "draw_circuit",
        json!({ "cut": ["U1.EN"], "parts": [part("R1", "Device:R", "100k")], "nets": [
        { "name": "+5V", "pins": ["R1.1"] }, { "name": "EN", "pins": ["R1.2", "U1.EN"] } ] }),
    )
    .unwrap();
    call("read_parts", json!({ "parts": ["U1", "R1"] })).unwrap();
    call("remove_from_sheet", json!({ "parts": ["R1"] })).unwrap();
    let nets = call("read_nets", json!({ "nets": ["+5V"] })).unwrap();
    assert!(nets.contains("3 pins: C1.1, J1.1 (Pin_1), U1.1 (VIN)"), "{nets}");
    call("update_board", json!({ "remove_extra": true })).unwrap();
    call(
        "set_outline",
        json!({ "width_mm": 30, "height_mm": 20, "radius_mm": 1 }),
    )
    .unwrap();
    call("place_parts", json!({})).unwrap();
    call("read_layout_needs", json!({})).unwrap();
    call("add_area", json!({ "net": "GND", "layers": ["B.Cu"] })).unwrap();
    let routed = call("route_nets", json!({})).unwrap();
    assert!(routed.contains(" 0 connections to route"), "{routed}");
    let checks = call("run_checks", json!({ "of": "board" })).unwrap();
    assert!(checks.contains("0 errors"), "{checks}");
}
