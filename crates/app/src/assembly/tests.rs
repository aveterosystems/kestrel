use std::sync::Arc;

use ecad_model::{Group, Point, Rect, Side};
use ecad_render::Item;
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use serde_json::json;

use super::showing::surroundings;
use crate::{
    design::Design,
    settings::Settings,
    workspace::{Selection, Workspace, tests::open},
};

/// The example with its sockets on the bottom and one capacitor that is not fitted.
fn design() -> Design {
    let example = crate::example::design();
    let mut board = example.board.clone();
    for part in Arc::make_mut(&mut board.footprints) {
        let part = Arc::make_mut(part);
        if part.reference().starts_with('J') {
            part.side = Side::Bottom;
        }
        part.flags.do_not_fit = part.reference() == "C1";
    }
    Design::new(board, example.schematic)
}

/// A window in which the board is being built.
fn building(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (view, cx) = open(design(), cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.simulate_resize(size(px(1480.), px(1200.)));
    view.update_in(cx, |this, window, cx| {
        // A button has the keyboard, as after a click.
        this.tables_focus.focus(window, cx);
        this.run("assemble", window, cx);
        assert!(this.focus.is_focused(window));
    });
    cx.run_until_parked();
    (view, cx)
}

fn line(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> usize {
    view.update(cx, |this, _| this.line_at().expect("a line is worked on"))
}

fn progress(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> (usize, usize) {
    view.update(cx, |this, _| this.placed().count(&this.design.board, &this.bom.list))
}

fn part(this: &Workspace, reference: &str) -> usize {
    let mut parts = this.design.board.footprints.iter();
    parts
        .position(|part| part.reference() == reference)
        .expect("the example has it")
}

#[gpui::test]
fn keys_go_through_the_lines_and_tick_them_off(cx: &mut TestAppContext) {
    let (view, cx) = building(cx);
    assert_eq!(line(&view, cx), 0);
    let all = view.update(cx, |this, _| {
        let sides = this.bom.list.lines.iter().flat_map(|line| &line.parts);
        let mut footprints = sides.map(|part| &this.design.board.footprints[*part as usize]);
        assert!(footprints.all(|part| part.side == Side::Top && !part.flags.do_not_fit));
        this.bom.list.lines.iter().map(|line| line.parts.len()).sum::<usize>()
    });
    cx.simulate_keystrokes("down down up");
    assert_eq!(line(&view, cx), 1);
    let second = view.update(cx, |this, _| this.bom.list.lines[1].parts.len());
    cx.simulate_keystrokes("space");
    assert_eq!((line(&view, cx), progress(&view, cx)), (2, (second, all)));
    // Going back to a line that is done and ticking again takes the ticks away, and stays there.
    cx.simulate_keystrokes("up space");
    assert_eq!((line(&view, cx), progress(&view, cx)), (1, (0, all)));
    // It has not been rotated, and nothing else has changed either.
    view.update(cx, |this, _| assert!(!this.has_changes()));
    view.update_in(cx, |this, window, cx| this.run("assemble", window, cx));
    cx.run_until_parked();
    view.update(cx, |this, _| {
        assert!(this.assembly.is_none());
        let has = |reference: &str| {
            this.bom
                .list
                .lines
                .iter()
                .any(|line| line.references.contains(&reference.into()))
        };
        assert!(has("J1") && has("C1") && has("U1"));
    });
}

#[gpui::test]
fn one_part_of_a_line_is_ticked_and_goes_dark(cx: &mut TestAppContext) {
    let (view, cx) = building(cx);
    view.update(cx, |this, cx| {
        let line = this.bom.list.lines.iter().find(|line| line.parts.len() > 2).unwrap();
        let parts = line.parts.clone();
        this.select(Selection::Parts(vec![parts[1] as usize]), false, cx);
        assert_eq!(this.parts_to_light(), parts);
        assert_eq!(this.outlined(), [Item::Footprint(parts[1])]);
        this.tick_selected(cx);
        assert_eq!(this.placed().left(&this.design.board, &parts).len(), parts.len() - 1);
        assert!(!this.parts_to_light().contains(&parts[1]));
    });
}

#[gpui::test]
fn the_side_follows_the_board_and_a_part_that_is_picked(cx: &mut TestAppContext) {
    let (view, cx) = building(cx);
    let side = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        cx.run_until_parked();
        view.update(cx, |this, cx| {
            let assembly = this.assembly.as_ref().unwrap();
            let is_below = assembly.side == Side::Bottom;
            assert_eq!(this.sees_bottom(cx), is_below);
            // The 3D view may be out of sight, and still shows that side when it is opened.
            assert_eq!(this.board_3d.canvas.read(cx).drawer().eye.below(), is_below);
            let part = this.bom.list.lines[this.line_at().unwrap()].parts[0];
            assert_eq!(this.design.board.footprints[part as usize].side, assembly.side);
            assembly.side
        })
    };
    assert_eq!(side(&view, cx), Side::Top);
    view.update_in(cx, |this, window, cx| this.run("flip", window, cx));
    assert_eq!(side(&view, cx), Side::Bottom);
    view.update(cx, |this, cx| {
        let part = part(this, "U1");
        this.select(Selection::Parts(vec![part]), false, cx);
    });
    assert_eq!(side(&view, cx), Side::Top);
    let bottom = cx.debug_bounds("Bottom").expect("the panel has both sides").center();
    cx.simulate_click(bottom, Modifiers::default());
    assert_eq!(side(&view, cx), Side::Bottom);
}

#[gpui::test]
fn a_part_of_a_group_is_picked_by_itself(cx: &mut TestAppContext) {
    let (view, cx) = open(design(), cx);
    view.update_in(cx, |this, window, cx| {
        let mut board = this.design.board.clone();
        let parts = [part(this, "U1"), part(this, "C2")];
        for (source, at) in (900_000..).zip(parts) {
            Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[at]).src = Some(source);
        }
        Arc::make_mut(&mut board.groups).push(Group {
            generated: None,
            name: "Pair".into(),
            members: vec![900_000, 900_001],
            has_more: false,
            locked: false,
            src: Some(900_002),
        });
        this.set_design(Design::new(board, this.design.schematic.clone()), None, cx);
        let click = |this: &mut Workspace, cx: &mut gpui::Context<Workspace>| {
            this.select(Selection::Nothing, false, cx);
            let item = Item::Footprint(parts[1] as u32);
            this.board_click(Point::ZERO, Some(item), false, false, cx);
            this.selected_parts().to_vec()
        };
        assert_eq!(click(this, cx).len(), 2);
        this.run("assemble", window, cx);
        assert_eq!(click(this, cx), [parts[1]]);
        let line = &this.bom.list.lines[this.line_at().unwrap()];
        assert!(line.references.contains(&"C2".into()));
    });
}

#[gpui::test]
fn the_box_of_a_row_ticks_its_line_and_keeps_the_place(cx: &mut TestAppContext) {
    let (view, cx) = building(cx);
    let button = cx.debug_bounds("placed 2").expect("the row has a box").center();
    cx.simulate_click(button, Modifiers::default());
    cx.run_until_parked();
    let third = view.update(cx, |this, _| this.bom.list.lines[2].parts.len());
    assert_eq!(line(&view, cx), 0);
    assert_eq!(progress(&view, cx).0, third);
}

#[gpui::test]
fn what_is_left_is_said_at_the_end_of_a_side(cx: &mut TestAppContext) {
    let (view, cx) = building(cx);
    let lines = view.update(cx, |this, _| this.bom.list.lines.len());
    for _ in 0..lines {
        cx.simulate_keystrokes("space");
    }
    let (done, all) = progress(&view, cx);
    assert_eq!(done, all);
    view.update(cx, |this, _| {
        let left = this
            .design
            .board
            .footprints
            .iter()
            .filter(|part| part.side == Side::Bottom)
            .count();
        let words = format!("Every part on the top is placed. {left} are left on the bottom.");
        assert_eq!(this.what_is_left(), words);
    });
}

#[gpui::test]
fn ticks_are_kept_over_a_restart(cx: &mut TestAppContext) {
    let (view, cx) = building(cx);
    cx.simulate_keystrokes("space");
    let file = std::env::temp_dir().join(format!("ecad-placed-{}.json", std::process::id()));
    let ticked = progress(&view, cx);
    assert!(ticked.0 > 0);
    let settings = view.update(cx, |this, cx| {
        this.settings.save(&file).unwrap();
        this.set_design(design(), None, cx);
        assert!(this.assembly.is_none());
        let (settings, note) = Settings::load(&file);
        assert_eq!((&settings.placed, note), (&this.settings.placed, None));
        settings
    });
    std::fs::remove_file(&file).unwrap();
    view.update_in(cx, |this, window, cx| {
        this.settings = settings;
        this.run("assemble", window, cx);
        assert_ne!(this.line_at(), Some(0), "the first line is done");
    });
    cx.run_until_parked();
    view.update(cx, |this, _| {
        assert_eq!(this.tables.line_to_show, None, "its row has been brought into view")
    });
    assert_eq!(progress(&view, cx), ticked);
}

#[test]
fn a_part_is_shown_with_the_board_round_it() {
    let area = |a: (f64, f64), b: (f64, f64)| Rect::around([Point::mm(a.0, a.1), Point::mm(b.0, b.1)]);
    let board = area((0., 0.), (100., 50.));
    let middle = surroundings(area((40., 20.), (42., 21.)), board);
    assert_eq!(middle, area((28., 8.), (54., 33.)));
    let corner = surroundings(area((1., 1.), (2., 2.)), board);
    assert_eq!(corner, area((0., 0.), (14., 14.)));
    let off = area((200., 1.), (201., 2.));
    assert_eq!(surroundings(off, board), off);
}

#[test]
fn damaged_ticks_cost_only_themselves() {
    let read = |value| Settings::read(&json!({ "placed": value })).placed;
    assert!(read(json!(7)).is_empty());
    let some = read(json!({"a": {"R1": "1k"}, "b": 4, "c": {"R1": 2}, "d": {}}));
    assert_eq!(some.keys().collect::<Vec<_>>(), ["a"]);
}

#[gpui::test]
fn a_design_without_a_board_or_parts_is_not_built(cx: &mut TestAppContext) {
    let example = crate::example::design();
    let (view, cx) = open(Design::new(Default::default(), example.schematic.clone()), cx);
    let mut board = example.board.clone();
    Arc::make_mut(&mut board.footprints).clear();
    for design in [None, Some(Design::new(board, ecad_model::Schematic::default()))] {
        view.update_in(cx, |this, window, cx| {
            if let Some(design) = design {
                this.set_design(design, None, cx);
            }
            this.run("assemble", window, cx);
            assert!(this.assembly.is_none());
        });
        cx.run_until_parked();
    }
}
