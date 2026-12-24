//! Child sheets and their pins.

use super::*;

#[gpui::test]
fn a_new_sheet_gets_a_file_and_pins(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    press(cx, "p s");
    click(&view, cx, (63.5, 60.96));
    click(&view, cx, (88.9, 69.85));
    enter(cx, "Power supply");
    assert_eq!(said(&view, cx), "Added the sheet Power supply. Double-click opens it.");
    let made = sheet(&view, cx).children[1].clone();
    assert_eq!((&*made.name, &*made.file), ("Power supply", "power_supply.kicad_sch"));
    assert_eq!(view.read_with(cx, |this, _| this.design.sheets.len()), 3);
    // Its first pin has to be asked for, as nothing on it leads up yet.
    click(&view, cx, (63.5, 64.77));
    enter(cx, "VIN");
    press(cx, "escape");
    double_click(&view, cx, (76.2, 65.));
    settle(&view, cx);
    let shown = view.read_with(cx, |this, _| this.design.schematic.sheets[2].file.clone());
    assert_eq!(&*shown, "power_supply.kicad_sch");
    assert!(sheet(&view, cx).symbols.is_empty(), "the new sheet is on show");
    run(&view, cx, "save");
    assert!(project.0.join("power_supply.kicad_sch").exists());
    let saved = project.saved();
    assert_eq!(
        (saved.sheets.len(), &*saved.sheets[0].children[1].pins[0].text),
        (3, "VIN")
    );
}

#[gpui::test]
fn the_edge_takes_the_names_that_lead_up(cx: &mut TestAppContext) {
    let project = Project::new();
    project.write("below.kicad_sch", &{
        let text = std::fs::read_to_string(project.0.join("below.kicad_sch")).unwrap();
        let label = r#"(hierarchical_label "OUT" (shape output) (at 58.42 50.8 0)
            (effects (font (size 1.27 1.27))) (uuid "10000000-0000-4000-8000-000000000099"))"#;
        text.replace("(embedded_fonts no)", &format!("{label} (embedded_fonts no)"))
    });
    let (view, cx) = window(&project, cx);
    press(cx, "p s");
    click(&view, cx, (127.2, 60.9));
    let pin = sheet(&view, cx).children[0].pins[1].clone();
    assert_eq!((&*pin.text, millimetres(pin.at)), ("OUT", (127., 60.96)));
    assert_eq!(
        pin.kind,
        ecad_model::LabelKind::Hierarchical(ecad_model::PortShape::Output)
    );
    run(&view, cx, "undo");
    assert_eq!(sheet(&view, cx).children[0].pins.len(), 1);
}

#[gpui::test]
fn a_file_name_uses_a_sheet_once_more(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    press(cx, "p s");
    click(&view, cx, (63.5, 60.96));
    click(&view, cx, (88.9, 69.85));
    enter(cx, "gone.kicad_sch");
    assert_eq!(said(&view, cx), "There is no gone.kicad_sch in this project.");
    press(cx, ALL);
    enter(cx, "below.kicad_sch");
    view.read_with(cx, |this, _| {
        let schematic = &this.design.schematic;
        assert_eq!((schematic.sheets.len(), schematic.instances.len()), (2, 3));
    });
    run(&view, cx, "undo");
    assert_eq!(view.read_with(cx, |this, _| this.design.schematic.instances.len()), 2);
}
