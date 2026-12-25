//! Copper areas, rule areas and the board's outline drawn by clicks, and their corners dragged.

use ecad_model::{LayerId, ShapeKind, TrackShape};
use gpui::MouseButton;

use super::{refilling::with_area, *};

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

fn zones(view: &Entity<Workspace>, cx: &VisualTestContext) -> usize {
    view.read_with(cx, |this, _| this.design.board.zones.len())
}

/// Draws a square round the pad of R1 on the ground net.
fn square(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    for (x, y) in [(104., 96.), (112., 96.), (112., 104.), (104., 104.)] {
        click(view, cx, x, y);
    }
}

#[gpui::test]
fn a_copper_area_is_drawn_filled_undone_and_saved(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    let before = zones(&view, cx);
    press(cx, "p g");
    view.update(cx, |this, cx| {
        assert_eq!(this.tool, "zone");
        let gnd = this.design.board.net("GND").unwrap();
        this.give_area_net(gnd, cx);
    });
    square(&view, cx);
    assert_eq!(zones(&view, cx), before, "nothing is on the board before it is closed");
    click(&view, cx, 104., 96.);
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        let board = &this.design.board;
        let zone = board.zones.last().unwrap();
        assert_eq!(board.zones.len(), before + 1);
        assert_eq!(
            (zone.net, zone.layers.iter().collect::<Vec<_>>()),
            (board.net("GND").unwrap(), vec![LayerId(0)])
        );
        assert_eq!(
            zone.outline[0],
            [(104., 96.), (112., 96.), (112., 104.), (104., 104.)].map(|(x, y)| Point::mm(x, y))
        );
        assert!(!zone.fills.is_empty(), "it is filled at once");
        assert_eq!(
            this.selection,
            Selection::of([Item::Zone(board.zones.len() as u32 - 1)])
        );
        assert_eq!(this.command_title("undo"), "Undo add");
    });
    run(&view, cx, "undo");
    assert_eq!(zones(&view, cx), before);
    run(&view, cx, "redo");
    run(&view, cx, "save");
    if cx.has_pending_prompt() {
        cx.simulate_prompt_answer("Save as it is");
        cx.run_until_parked();
    }
    let saved = file.board();
    assert_eq!(saved.zones.len(), before + 1);
    assert!(!saved.zones.last().unwrap().fills.is_empty());
}

#[gpui::test]
fn corners_are_taken_back_and_an_outline_that_crosses_itself_is_refused(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let before = zones(&view, cx);
    run(&view, cx, "rulearea");
    for (x, y) in [(104., 96.), (112., 96.), (104., 104.), (112., 104.)] {
        click(&view, cx, x, y);
    }
    press(cx, "enter");
    assert_eq!(said(&view, cx), "The outline crosses itself.");
    assert_eq!(zones(&view, cx), before);
    press(cx, "backspace");
    press(cx, "enter");
    view.read_with(cx, |this, _| {
        let zone = this.design.board.zones.last().unwrap();
        assert_eq!(this.design.board.zones.len(), before + 1);
        assert_eq!(zone.outline[0].len(), 3);
        assert!(zone.keepout.is_some_and(|k| k.tracks && k.vias && !k.footprints));
    });
    click(&view, cx, 120., 85.);
    press(cx, "escape");
    view.read_with(cx, |this, _| assert!(!this.outlines.is_busy()));
    assert_eq!(zones(&view, cx), before + 1);
    // A rule area has no net and no fill, and is picked by its edge as in KiCad.
    run(&view, cx, "select");
    let area = Selection::of([Item::Zone(before as u32)]);
    click(&view, cx, 120., 85.);
    click(&view, cx, 104., 100.);
    view.read_with(cx, |this, _| assert_eq!(this.selection, area));
    click(&view, cx, 120., 85.);
    click(&view, cx, 105.5, 98.);
    view.read_with(cx, |this, _| assert_ne!(this.selection, area));
}

#[gpui::test]
fn a_box_for_the_outline_and_a_corner_dragged_on_it(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let shapes = view.read_with(cx, |this, _| this.design.board.shapes.len());
    run(&view, cx, "outline");
    // A rectangle is finished by its second click, so the help speaks of corners and not of closing.
    let help = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        view.read_with(cx, |this, _| (this.outline_note(), this.outline_keys().count()))
    };
    assert_eq!(help(&view, cx), (Some("Click two opposite corners."), 2));
    click(&view, cx, 120., 85.);
    assert_eq!(help(&view, cx), (Some("Click the opposite corner."), 2));
    click(&view, cx, 120., 95.);
    assert_eq!(
        said(&view, cx),
        "A rectangle needs two corners that are apart both ways."
    );
    click(&view, cx, 140., 95.);
    let added = view.read_with(cx, |this, _| {
        let board = &this.design.board;
        assert_eq!(board.shapes.len(), shapes + 1);
        let a = Point::mm(120., 85.);
        let b = Point::mm(140., 95.);
        assert_eq!(board.shapes.last().unwrap().kind, ShapeKind::Rect { a, b, radius: 0 });
        this.selection.things()
    });
    // The first Esc lets go of the new rectangle, the second puts the tool away.
    press(cx, "escape");
    press(cx, "escape");
    view.update(cx, |this, cx| this.select(Selection::of(added), false, cx));
    drag(&view, cx, &[(140., 95.), (142., 97.), (145., 100.)], NONE);
    let_go(cx);
    view.read_with(cx, |this, _| {
        let kind = &this.design.board.shapes.last().unwrap().kind;
        let (a, b) = (Point::mm(145., 100.), Point::mm(120., 85.));
        assert_eq!(*kind, ShapeKind::Rect { a, b, radius: 0 });
        assert_eq!(this.command_title("undo"), "Undo change shape");
    });
}

#[gpui::test]
fn a_right_click_on_a_corner_over_a_track_keeps_the_area_and_offers_to_take_the_corner_away(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    // The middle of a straight track that runs along a grid line, so the snapped corner stays on its copper.
    let on_track = view.read_with(cx, |this, _| {
        let along_grid = |t: &ecad_model::Track| match t.shape {
            TrackShape::Line { start, end } if start.x == end.x || start.y == end.y => {
                Some(Point::new((start.x + end.x) / 2, (start.y + end.y) / 2))
            }
            _ => None,
        };
        this.design.board.tracks.iter().find_map(along_grid).unwrap()
    });
    let (x, y) = (on_track.x as f64 / 1e6, on_track.y as f64 / 1e6);
    run(&view, cx, "rulearea");
    for (dx, dy) in [(0., 0.), (6., 0.), (6., 6.), (0., 6.)] {
        click(&view, cx, x + dx, y + dy);
    }
    press(cx, "enter");
    let (area, corner) = view.read_with(cx, |this, _| {
        let last = this.design.board.zones.len() - 1;
        (
            Selection::of([Item::Zone(last as u32)]),
            this.design.board.zones[last].outline[0][0],
        )
    });
    run(&view, cx, "select");
    view.update(cx, |this, cx| this.select(area.clone(), false, cx));
    let at = spot(&view, cx, corner.x as f64 / 1e6, corner.y as f64 / 1e6);
    cx.simulate_mouse_move(at, None, NONE);
    cx.simulate_mouse_down(at, MouseButton::Right, NONE);
    cx.simulate_mouse_up(at, MouseButton::Right, NONE);
    cx.run_until_parked();
    view.read_with(cx, |this, cx| {
        assert_eq!(this.selection, area);
        assert!(this.corner_menu_line(corner, cx).is_some());
    });
}
