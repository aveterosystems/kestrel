//! Teardrops, stitching, shielding and tidying, chosen in their popovers and done as one step to undo.

use ecad_actions::Place;
use ecad_edit::{Command, New};
use ecad_model::{NetId, Track, TrackShape};
use gpui::Context;

use super::*;

pub(super) fn press(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is on show"));
    cx.simulate_click(at.center(), Modifiers::default());
    cx.run_until_parked();
}

fn teardrops(view: &Entity<Workspace>, cx: &VisualTestContext) -> usize {
    view.read_with(cx, |this, _| {
        this.design.board.zones.iter().filter(|z| z.teardrop).count()
    })
}

fn count(view: &Entity<Workspace>, cx: &VisualTestContext) -> (usize, usize) {
    view.read_with(cx, |this, _| {
        (this.design.board.tracks.len(), this.design.board.vias.len())
    })
}

/// The small board with its ground area on the top as well as the bottom, so that vias can join the two.
fn with_ground_both_sides() -> Copy {
    let file = Copy::new();
    let text = file.text();
    let fill = "\t\t(filled_polygon\n\t\t\t(layer \"B.Cu\")";
    let text = text
        .replacen("(net \"GND\")\n\t\t(layer \"B.Cu\")", "(net \"GND\")\n\t\t(layers \"F.Cu\" \"B.Cu\")", 1)
        .replacen(fill, &format!("{}\n{fill}", fill.replace("B.Cu", "F.Cu") + "\n\t\t\t(pts\n\t\t\t\t(xy 102.125 82.125) (xy 147.875 82.125) (xy 147.875 117.875) (xy 102.125 117.875)\n\t\t\t)\n\t\t)"), 1);
    fs::write(file.path(), text).unwrap();
    file
}

#[gpui::test]
fn teardrops_are_added_where_tracks_leave_pads_and_vias_and_undone(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    run(&view, cx, "tear");
    press(cx, "addtears");
    let added = teardrops(&view, cx);
    assert!(added >= 2, "on the pad and on the via: {added}");
    assert_eq!(said(&view, cx), format!("Added {added} teardrops."));
    run(&view, cx, "undo");
    assert_eq!(teardrops(&view, cx), 0);
    run(&view, cx, "redo");
    run(&view, cx, "tear");
    press(cx, "removetears");
    assert_eq!(teardrops(&view, cx), 0);
}

#[gpui::test]
fn tidying_shows_what_it_will_do_and_does_it_as_one_step(cx: &mut TestAppContext) {
    let file = Copy::new();
    let first = "\t(segment\n\t\t(start 110.825 100)";
    let text = file.text();
    let segment = &text[text.find(first).unwrap()..];
    let segment = &segment[..segment.find("\n\t)\n").unwrap() + 4];
    let twice = segment.replace(
        "40000000-0000-4000-8000-000000000001",
        "40000000-0000-4000-8000-0000000000ff",
    );
    fs::write(file.path(), text.replacen(first, &format!("{twice}{first}"), 1)).unwrap();
    let (view, cx) = window(&file, cx);
    let before = count(&view, cx);
    run(&view, cx, "tidy");
    let shown = view.read_with(cx, |this, _| this.copper_jobs.tidy.as_ref().map(|(_, t)| t.done.len()));
    assert!(shown.is_some_and(|n| n >= 1), "{shown:?}");
    press(cx, "tidynow");
    assert!(count(&view, cx).0 < before.0);
    assert!(said(&view, cx).starts_with("Tidied: "));
    run(&view, cx, "undo");
    assert_eq!(count(&view, cx), before);
}

#[gpui::test]
fn an_area_on_both_sides_is_stitched_and_a_track_shielded(cx: &mut TestAppContext) {
    let file = with_ground_both_sides();
    let (view, cx) = window(&file, cx);
    let before = count(&view, cx);
    view.update(cx, |this, cx| this.select(Selection::of([Item::Zone(0)]), false, cx));
    run(&view, cx, "stitch");
    press(cx, "placerows");
    let stitched = count(&view, cx).1 - before.1;
    assert!(stitched > 20, "{stitched} vias, {}", said(&view, cx));
    view.read_with(cx, |this, _| {
        let ground = this.design.board.zones[0].net;
        assert!(this.design.board.vias[before.1..].iter().all(|via| via.net == ground));
    });
    run(&view, cx, "undo");
    assert_eq!(count(&view, cx), before);
    // Its net stands for the area.
    view.update(cx, |this, cx| {
        let ground = this.design.board.zones[0].net;
        this.select(Selection::Net(ground), false, cx);
    });
    run(&view, cx, "stitch");
    press(cx, "placerows");
    assert_eq!(count(&view, cx).1 - before.1, stitched, "{}", said(&view, cx));
    run(&view, cx, "undo");
    view.update(cx, |this, cx| {
        let net = this.design.board.tracks[0].net;
        this.select(Selection::Net(net), false, cx);
    });
    run(&view, cx, "shield");
    // The net is chosen in the palette, which then opens the popover again.
    view.update_in(cx, |this, window, cx| {
        this.copper_jobs.choosing_net = Some(crate::overlays::Popover::Shield);
        this.open_palette(Some(crate::overlays::FoundKind::ViaNet), window, cx);
    });
    cx.run_until_parked();
    cx.simulate_input("GND");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let ground = view.read_with(cx, |this, _| this.design.board.zones[0].net);
    assert_eq!(view.read_with(cx, |this, _| this.copper_jobs.net), Some(ground));
    press(cx, "placerows");
    assert!(count(&view, cx).1 > before.1, "{}", said(&view, cx));
}

#[gpui::test]
fn stitching_asks_for_an_area_and_places_nothing_that_would_join_one_layer(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let before = count(&view, cx);
    run(&view, cx, "stitch");
    press(cx, "placerows");
    assert_eq!(said(&view, cx), "Select a copper area, closed shape or net first.");
    view.update(cx, |this, cx| this.select(Selection::of([Item::Zone(0)]), false, cx));
    run(&view, cx, "stitch");
    press(cx, "placerows");
    assert!(said(&view, cx).starts_with("No vias fit"), "{}", said(&view, cx));
    assert_eq!(count(&view, cx), before);
}

/// From one place to another, in millimetres from the middle of the connector's pad.
type Wall = ((f64, f64), (f64, f64));
/// Across three of its four spokes.
const WALLS: [Wall; 2] = [((1.3, -3.), (1.3, 3.)), ((-2., 1.3), (1.3, 1.3))];

/// Lays tracks of another net beside that pad.
fn starve(this: &mut Workspace, walls: &[Wall], locked: bool, cx: &mut Context<Workspace>) {
    let board = this.editing.history().board().clone();
    let part = &board.footprints[1];
    let (at, own) = (part.place.apply(part.pads[0].at), part.pads[0].net);
    let layer = board.copper().last().unwrap();
    let track = |from: (f64, f64), to: (f64, f64)| {
        let place = |(x, y): (f64, f64)| at + Point::mm(x, y);
        New::Track(Track {
            shape: TrackShape::Line {
                start: place(from),
                end: place(to),
            },
            width: mm(0.2),
            layer,
            net: NetId(if own == NetId(1) { 2 } else { 1 }),
            locked,
            src: None,
        })
    };
    let walls = walls.iter().map(|&(from, to)| track(from, to)).collect();
    this.edit(&Command::Add(walls), cx);
}

#[gpui::test]
fn pads_get_vias_of_their_own_as_one_step(cx: &mut TestAppContext) {
    let file = with_ground_both_sides();
    let (view, cx) = window(&file, cx);
    let before = count(&view, cx);
    run(&view, cx, "padvias");
    press(cx, "addpadvias");
    let vias = count(&view, cx).1 - before.1;
    assert!(vias > 0 && said(&view, cx).starts_with("Added "), "{}", said(&view, cx));
    view.read_with(cx, |this, _| {
        assert_eq!(&*this.command_title("undo"), "Undo add vias at pads");
    });
    run(&view, cx, "padvias");
    press(cx, "addpadvias");
    assert_eq!(count(&view, cx).1 - before.1, vias, "each has its own now");
    run(&view, cx, "undo");
    assert_eq!(count(&view, cx), before);
}

#[gpui::test]
fn missing_thermal_spokes_are_added_as_one_step(cx: &mut TestAppContext) {
    // The connector is joined to the area.
    let file = super::refilling::with_area();
    let area = |net: &str| format!("(net \"{net}\")\n\t\t(layer \"B.Cu\")");
    fs::write(file.path(), file.text().replacen(&area("GND"), &area("OUT"), 1)).unwrap();
    let (view, cx) = window(&file, cx);
    run(&view, cx, "spokes");
    press(cx, "addspokes");
    assert_eq!(said(&view, cx), "No pads lack thermal spokes.");
    view.update(cx, |this, cx| starve(this, &WALLS, false, cx));
    cx.run_until_parked();
    let before = count(&view, cx);
    run(&view, cx, "spokes");
    press(cx, "addspokes");
    assert_eq!(said(&view, cx), "Mended 1 pad.");
    assert_eq!(count(&view, cx), (before.0 + 1, before.1));
    view.read_with(cx, |this, _| {
        assert_eq!(&*this.command_title("undo"), "Undo add missing thermal spokes");
    });
    // Searching for it again has to find it, not the undoing of it.
    cx.update(|window, cx| view.update(cx, |this, cx| this.open_palette(None, window, cx)));
    cx.simulate_input("thermal spokes");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    press(cx, "addspokes");
    assert_eq!(said(&view, cx), "No pads lack thermal spokes.");
    run(&view, cx, "undo");
    assert_eq!(count(&view, cx), before);
}

#[gpui::test]
fn a_pad_without_room_is_listed_until_that_is_closed_and_a_click_goes_to_it(cx: &mut TestAppContext) {
    let file = super::refilling::with_area();
    let area = |net: &str| format!("(net \"{net}\")\n\t\t(layer \"B.Cu\")");
    fs::write(file.path(), file.text().replacen(&area("GND"), &area("OUT"), 1)).unwrap();
    let (view, cx) = window(&file, cx);
    // One spoke stays, and nothing fits beside it.
    let walls = [
        ((-1.25, -0.35), (-1.6, 0.)),
        ((-0.35, -1.25), (0., -1.6)),
        ((-1.6, 0.), (0., 1.6)),
        ((0., 1.6), (1.6, 0.)),
        ((1.6, 0.), (0., -1.6)),
    ];
    view.update(cx, |this, cx| starve(this, &walls, true, cx));
    cx.run_until_parked();
    let before = count(&view, cx);
    run(&view, cx, "spokes");
    press(cx, "addspokes");
    assert_eq!(count(&view, cx), before);
    let report = view.read_with(cx, |this, _| {
        this.report.as_ref().map(|report| report.places[0].clone())
    });
    let place = report.unwrap_or_else(|| panic!("{}", said(&view, cx)));
    assert!(place.text.ends_with("no room for more spokes"), "{}", place.text);
    view.update(cx, |this, cx| {
        this.move_view(DrawingId::Board, cx, |eye| eye.still = true)
    });
    press(cx, "reportline0");
    view.read_with(cx, |this, cx| {
        let middle = this.board_canvas.read(cx).drawer().eye.middle();
        assert!(middle.distance(place.at) < mm(1.) as f64, "{middle:?} {:?}", place.at);
    });
    press(cx, "closereport");
    assert!(view.read_with(cx, |this, _| this.report.is_none()));
    assert!(cx.debug_bounds("report").is_none());
}

#[gpui::test]
fn what_an_action_reports_goes_once_it_is_undone(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    view.update(cx, |this, cx| {
        starve(this, &WALLS, false, cx);
        let place = Place {
            text: "Neck".into(),
            at: Point::ZERO,
            layer: None,
        };
        this.report("Routed.".into(), vec![place], cx);
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("report").is_some());
    run(&view, cx, "undo");
    assert!(cx.debug_bounds("report").is_none());
}

#[gpui::test]
fn a_board_without_areas_can_t_lack_thermal_spokes(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    view.update(cx, |this, cx| {
        this.edit(
            &Command::Delete {
                items: vec![Item::Zone(0)],
            },
            cx,
        );
        assert_eq!(
            this.why_not("spokes").as_deref(),
            Some("No copper areas on this board.")
        );
        assert!(!this.is_available("spokes"));
    });
}
