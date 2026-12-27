//! Parts selected on the schematic, placed one after the other or gathered.

use ecad_nets::Item as Drawn;

use super::*;
use crate::board_update::tests::sheet;

/// The small board beside a schematic of J1, R1 and X9, of which the last isn't on the board.
fn with_schematic() -> Copy {
    let file = Copy::new();
    let free = file.text().replacen("(locked yes)", "", 1);
    fs::write(file.path(), free).unwrap();
    let sheet = sheet(&[("J1", "1"), ("R1", "10k"), ("X9", "9")]);
    fs::write(file.path().with_extension("kicad_sch"), sheet).unwrap();
    file
}

/// Selects symbols on the schematic, in this order, and runs a command there.
fn run_on(symbols: &[u32], id: &'static str, view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update(cx, |this, cx| {
        this.on_sheet = true;
        let symbols = symbols.iter().map(|&n| (0, Drawn::Symbol(n))).collect();
        this.select(Selection::Drawn(symbols), false, cx);
    });
    run(view, cx, id);
}

fn carried(view: &Entity<Workspace>, cx: &VisualTestContext) -> Option<Vec<usize>> {
    view.read_with(cx, |this, _| {
        this.editing.carried.as_ref()?;
        Some(this.selected_parts())
    })
}

#[gpui::test]
fn parts_are_placed_in_the_order_they_were_selected(cx: &mut TestAppContext) {
    let file = with_schematic();
    let (view, cx) = window(&file, cx);
    run_on(&[1, 2, 0], "placeparts", &view, cx);
    assert_eq!(carried(&view, cx), Some(vec![0]));
    click(&view, cx, 112., 105.);
    assert_eq!(
        (part(&view, cx, "R1"), carried(&view, cx)),
        ((112., 105., 0.), Some(vec![1]))
    );
    // Those that have been placed stay in the list of parts while the next is on its way.
    view.read_with(cx, |this, _| assert_eq!(this.design.facts.part_list.len(), 2));
    cx.simulate_keystrokes("space");
    click(&view, cx, 134., 104.);
    let (x, y, angle) = part(&view, cx, "J1");
    assert_eq!((x, y, angle.abs()), (134., 104., 180.));
    assert_eq!(carried(&view, cx), None);
    all_has_caught_up(&view, cx);
    // Each of them is a step of its own.
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    assert_eq!(
        (part(&view, cx, "J1"), part(&view, cx, "R1")),
        ((130., 100., 90.), (112., 105., 0.))
    );
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    assert_eq!(part(&view, cx, "R1"), (110., 100., 0.));
    view.read_with(cx, |this, _| assert!(!this.has_changes()));
}

#[gpui::test]
fn tab_leaves_a_part_where_it_is_and_escape_stops(cx: &mut TestAppContext) {
    let file = with_schematic();
    let (view, cx) = window(&file, cx);
    run_on(&[1, 0], "placeparts", &view, cx);
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert_eq!(carried(&view, cx), Some(vec![1]));
    click(&view, cx, 134., 104.);
    assert_eq!((part(&view, cx, "J1"), carried(&view, cx)), ((134., 104., 90.), None));
    assert_eq!(part(&view, cx, "R1"), (110., 100., 0.));

    run_on(&[1, 0], "placeparts", &view, cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(carried(&view, cx), None);
    click(&view, cx, 140., 90.);
    assert_eq!((part(&view, cx, "R1"), carried(&view, cx)), ((110., 100., 0.), None));
    view.read_with(cx, |this, _| assert!(!this.has_parts_to_place()));
}

#[gpui::test]
fn gathered_parts_are_placed_as_one_step(cx: &mut TestAppContext) {
    let file = with_schematic();
    let (view, cx) = window(&file, cx);
    run_on(&[1, 0], "gather", &view, cx);
    assert_eq!(part(&view, cx, "R1"), (110., 100., 0.));
    click(&view, cx, 120., 106.);
    all_has_caught_up(&view, cx);
    let (r1, j1) = (part(&view, cx, "R1"), part(&view, cx, "J1"));
    assert!(
        (r1.0 - 120.).hypot(r1.1 - 106.) < 5. && (j1.0 - 120.).hypot(j1.1 - 106.) < 5.,
        "{r1:?} {j1:?}"
    );
    assert_eq!((r1.2, j1.2), (0., 90.));
    view.read_with(cx, |this, _| assert_eq!(this.command_title("undo"), "Undo gather"));
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    assert_eq!(
        (part(&view, cx, "R1"), part(&view, cx, "J1")),
        ((110., 100., 0.), (130., 100., 90.))
    );
}

#[gpui::test]
fn what_cannot_be_placed_is_said(cx: &mut TestAppContext) {
    let file = with_schematic();
    let (view, cx) = window(&file, cx);
    let mut says = |symbols: &[u32], id| {
        run_on(symbols, id, &view, cx);
        assert_eq!(carried(&view, cx), None);
        said(&view, cx)
    };
    assert_eq!(
        says(&[2], "placeparts"),
        "Not on the board yet. Update the board first."
    );
    assert_eq!(says(&[1], "gather"), "Select at least two parts first.");
    run(&view, cx, "none");
    run(&view, cx, "placeparts");
    assert_eq!(said(&view, cx), "Select parts first.");
}

#[gpui::test]
fn a_locked_part_stays(cx: &mut TestAppContext) {
    let file = with_schematic();
    let text = file.text().replacen(
        "(footprint \"Connector:Pin_1x01\"",
        "(footprint \"Connector:Pin_1x01\" (locked yes)",
        1,
    );
    fs::write(file.path(), text).unwrap();
    let (view, cx) = window(&file, cx);
    run_on(&[0, 1], "gather", &view, cx);
    assert_eq!(said(&view, cx), "J1 is locked, so it stayed.");
    click(&view, cx, 112., 105.);
    assert_eq!((part(&view, cx, "J1"), carried(&view, cx)), ((130., 100., 90.), None));
}
