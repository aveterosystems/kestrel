//! Working on a schematic in the window, with real clicks and keys, on a project small enough to know by heart.
//!
//! This file holds the window and the hand that works in it.
//!
//! - `project`: the files
//! - `moving`: dragging, turning and nudging; `changing`: copying, pasting and deleting
//! - `placing`: parts, power symbols and bus entries that follow the pointer; `wiring`: wires, buses and open pins
//! - `naming`: labels and texts; `frames`: child sheets and their pins; `odd_order`: what nobody means to do
//! - `framing`: a frame with a title and notes around parts
//! - `repeating`: drawing the last thing once more; `finding`: looking for texts and replacing them
//! - `blocks`: pieces of a sheet saved, and placed again
//! - `typing`: what things say, in the panel; `numbering`: the numbers of the parts
//! - `circuit`: a whole design from an empty project, which KiCad has to read as we do
//! - `demos`: KiCad's own demos, worked on and compared, and how long that takes; `kicad`: asking KiCad
//! - `saving`: the files, asking before anything is lost, and what other programs do meanwhile
//! - `styles`: symbols and their texts in another style than the files have them in; `title_block`: the pages; `shapes`: lines and shapes;
//!   `texts`: texts and their boxes; `pictures`: pictures from files and other programs;
//!   `tables`: tables and their cells
//! - `undoing`: steps back and forth, next to those of the board; `selecting`: clicks, boxes and Tab
//! - `proposing`: what the assistant proposes; `arranging`: a whole sheet, or some of its parts, put in better places

mod arranging;
mod blocks;
mod changing;
mod circuit;
mod demos;
mod finding;
mod frames;
mod framing;
mod kicad;
mod moving;
mod naming;
mod numbering;
mod odd_order;
mod pictures;
mod placing;
mod project;
mod proposing;
mod repeating;
mod saving;
mod selecting;
mod shapes;
mod styles;
mod tables;
mod texts;
mod title_block;
mod typing;
mod undoing;
mod wiring;

use std::path::PathBuf;

use ecad_model::{Point, mm};
use ecad_nets::Item;
use gpui::{Entity, Modifiers, MouseButton, MouseDownEvent, TestAppContext, VisualTestContext, point, px, size};

use crate::{
    design::open::open_design,
    drawings::DrawingId,
    editing::recovery::Recovery,
    layout::built_in,
    workspace::{
        Selection, View, Workspace,
        tests::{ALL, open},
    },
};
use project::Project;

const NONE: Modifiers = Modifiers {
    control: false,
    alt: false,
    shift: false,
    platform: false,
    function: false,
};
const SHIFT: Modifiers = Modifiers { shift: true, ..NONE };
const LEFT: MouseButton = MouseButton::Left;

type Window<'a> = (Entity<Workspace>, &'a mut VisualTestContext);

/// A window with the schematic of a project and nothing else in it.
fn window<'a>(project: &Project, cx: &'a mut TestAppContext) -> Window<'a> {
    window_on(project, project.path(), cx)
}

/// The same with another file in the project's folder.
fn window_on<'a>(project: &Project, file: PathBuf, cx: &'a mut TestAppContext) -> Window<'a> {
    let (view, cx) = open(open_design(&file).unwrap(), cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.simulate_resize(size(px(1480.), px(872.)));
    view.update(cx, |this, cx| {
        this.file = Some(file);
        this.editing.recovery = Recovery::new(Some(project.0.join("recovery")));
        this.view = View::Schematic;
        // The properties at their full height, so that every row can be clicked without scrolling.
        this.settings.layout = built_in("Two sides");
        cx.notify();
    });
    cx.run_until_parked();
    settle(&view, cx);
    (view, cx)
}

/// Gives the canvas its size, as there is no graphics card in a test.
fn settle(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update(cx, |this, cx| {
        let r = this.frame.panes[0];
        this.sliding.drawn.panes[0] = r;
        this.move_view(DrawingId::Sheet, cx, |e| {
            e.still = true;
            e.next([r.w as u32, r.h as u32], 1.);
            e.fit();
        });
    });
}

/// Where a place on the sheet is in the window.
fn spot(view: &Entity<Workspace>, cx: &VisualTestContext, (x, y): (f64, f64)) -> gpui::Point<gpui::Pixels> {
    view.read_with(cx, |this, cx| {
        let eye = &this.sheet_canvas.read(cx).drawer().eye;
        let on = eye.on_canvas(Point::new(mm(x), mm(y)));
        let r = this.sliding.drawn.panes[0];
        point(px(r.x + on[0] as f32), px(r.y + on[1] as f32))
    })
}

fn hover(view: &Entity<Workspace>, cx: &mut VisualTestContext, at: (f64, f64)) {
    let at = spot(view, cx, at);
    cx.simulate_mouse_move(at, None, NONE);
    cx.run_until_parked();
}

fn click(view: &Entity<Workspace>, cx: &mut VisualTestContext, at: (f64, f64)) {
    click_with(view, cx, at, NONE);
}

fn click_with(view: &Entity<Workspace>, cx: &mut VisualTestContext, at: (f64, f64), held: Modifiers) {
    let at = spot(view, cx, at);
    cx.simulate_mouse_move(at, None, held);
    cx.simulate_mouse_down(at, LEFT, held);
    cx.simulate_mouse_up(at, LEFT, held);
    cx.run_until_parked();
}

/// Two clicks soon after each other.
fn double_click(view: &Entity<Workspace>, cx: &mut VisualTestContext, at: (f64, f64)) {
    click(view, cx, at);
    let position = spot(view, cx, at);
    cx.simulate_event(MouseDownEvent {
        button: LEFT,
        position,
        modifiers: NONE,
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_mouse_up(position, LEFT, NONE);
    cx.run_until_parked();
}

fn right_click(view: &Entity<Workspace>, cx: &mut VisualTestContext, at: (f64, f64)) {
    let at = spot(view, cx, at);
    cx.simulate_mouse_down(at, MouseButton::Right, NONE);
    cx.simulate_mouse_up(at, MouseButton::Right, NONE);
    cx.run_until_parked();
}

/// Types into the box that has the keyboard, and Enter.
fn enter(cx: &mut VisualTestContext, words: &str) {
    cx.simulate_input(words);
    press(cx, "enter");
}

/// The sheet on show as it is now.
fn sheet(view: &Entity<Workspace>, cx: &VisualTestContext) -> std::sync::Arc<ecad_model::Sheet> {
    view.read_with(cx, |this, _| {
        let schematic = &this.design.schematic;
        schematic.sheets[schematic.instances[this.sheet].sheet].clone()
    })
}

/// Takes another one of the resistors of the design in hand, as the part browser does with a part of a library.
fn take_a_resistor(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    let sheet = sheet(view, cx);
    let def = sheet.library.iter().find(|def| def.id.ends_with(":R")).unwrap().clone();
    view.update_in(cx, |this, window, cx| this.place_symbol(def, window, cx));
    cx.run_until_parked();
}

/// The free part of the page, right of the parts, near enough to hit a corner.
fn see_free_space(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    let free = ecad_model::Rect::around([Point::mm(120., 40.), Point::mm(220., 100.)]);
    view.update(cx, |this, cx| {
        this.move_view(DrawingId::Sheet, cx, |eye| eye.show(free))
    });
}

/// How many steps can be undone.
fn steps(view: &Entity<Workspace>, cx: &VisualTestContext) -> usize {
    view.read_with(cx, |this, _| this.drafting.history().depth())
}

/// Presses at the first place and moves to the last by way of the others, without letting go.
fn drag(view: &Entity<Workspace>, cx: &mut VisualTestContext, way: &[(f64, f64)], held: Modifiers) {
    let way: Vec<_> = way.iter().map(|&at| spot(view, cx, at)).collect();
    cx.simulate_mouse_move(way[0], None, NONE);
    cx.simulate_mouse_down(way[0], LEFT, NONE);
    for to in &way[1..] {
        cx.simulate_mouse_move(*to, LEFT, held);
        cx.run_until_parked();
    }
}

/// Clicks something in a panel by the name it has for tests. A release build keeps no such names.
fn click_on(cx: &mut VisualTestContext, name: &'static str) {
    // Panels open by the clock on the wall.
    std::thread::sleep(std::time::Duration::from_millis(300));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let place = cx.debug_bounds(name).unwrap_or_else(|| panic!("“{name}” is not shown"));
    cx.simulate_mouse_move(place.center(), None, NONE);
    cx.simulate_click(place.center(), NONE);
    cx.run_until_parked();
}

/// Types into a box of a panel instead of what is there, and Enter.
fn fill(cx: &mut VisualTestContext, name: &'static str, words: &str) {
    click_on(cx, name);
    press(cx, ALL);
    enter(cx, words);
}

fn let_go(cx: &mut VisualTestContext) {
    cx.simulate_mouse_up(point(px(700.), px(400.)), LEFT, NONE);
    cx.run_until_parked();
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

fn run(view: &Entity<Workspace>, cx: &mut VisualTestContext, id: &'static str) {
    view.update_in(cx, |this, window, cx| this.run(id, window, cx));
    cx.run_until_parked();
}

fn said(view: &Entity<Workspace>, cx: &VisualTestContext) -> String {
    view.read_with(cx, |this, _| {
        this.toast.as_ref().map_or(String::new(), |t| t.text.to_string())
    })
}

/// The symbols of the sheet on show: their references, places in millimetres and angles.
fn symbols(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<(String, (f64, f64), f64)> {
    view.read_with(cx, |this, _| {
        let schematic = &this.design.schematic;
        let instance = &schematic.instances[this.sheet];
        let named = |s: &ecad_model::Symbol| {
            let names = &s.instances;
            let own = names.iter().find(|i| i.path == instance.path).or(names.first());
            own.map_or(String::new(), |i| i.reference.to_string())
        };
        let symbols = schematic.sheets[instance.sheet].symbols.iter();
        symbols
            .map(|s| (named(s), millimetres(s.place.at), s.place.angle))
            .collect()
    })
}

fn place_of(view: &Entity<Workspace>, cx: &VisualTestContext, name: &str) -> (f64, f64) {
    let all = symbols(view, cx);
    let found = all.iter().find(|s| s.0 == name);
    found.unwrap_or_else(|| panic!("no {name} in {all:?}")).1
}

fn millimetres(p: Point) -> (f64, f64) {
    (p.x as f64 / 1e6, p.y as f64 / 1e6)
}

/// The pins that the net with this name joins, such as "R1.2".
fn joined(view: &Entity<Workspace>, cx: &VisualTestContext, net: &str) -> Vec<String> {
    view.read_with(cx, |this, _| {
        assert!(!this.drafting.is_behind(), "the nets have not caught up");
        let design = &this.design;
        let nets = design.facts.net_list.iter();
        let Some(net) = nets.copied().find(|n| design.net_name(*n) == net) else {
            return vec![];
        };
        let pins = design.net(net).pins.iter();
        let name = |&(part, pad): &(usize, usize)| {
            let part = &design.board.footprints[part];
            format!("{}.{}", part.reference(), part.pads[pad].number)
        };
        let mut pins: Vec<_> = pins.map(name).collect();
        pins.sort();
        pins
    })
}

/// What is selected on the sheets.
fn selected(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<Item> {
    view.read_with(cx, |this, _| match &this.selection {
        Selection::Drawn(list) => list.iter().map(|i| i.1).collect(),
        _ => vec![],
    })
}

/// Whatever is shown has to be what comes of the schematic as a whole.
fn all_has_caught_up(view: &Entity<Workspace>, cx: &VisualTestContext) {
    view.read_with(cx, |this, _| {
        assert!(!this.drafting.is_behind());
        let design = &this.design;
        let anew = crate::design::Design::new(ecad_model::Board::default(), design.schematic.clone());
        let nets = |d: &crate::design::Design| -> Vec<String> {
            d.facts.net_list.iter().map(|n| d.net_name(*n).to_string()).collect()
        };
        assert_eq!(nets(design), nets(&anew));
        for (shown, whole) in design.sheets.iter().zip(&anew.sheets) {
            let (shown, whole) = (shown.as_ref().unwrap(), whole.as_ref().unwrap());
            assert!(std::sync::Arc::ptr_eq(shown.whole(), shown));
            assert_eq!(shown.sheet().symbols, whole.sheet().symbols);
        }
    });
}
