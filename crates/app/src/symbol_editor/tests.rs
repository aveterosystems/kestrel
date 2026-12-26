//! The symbol editor in a window.

use ecad_check::symbol::Finding;
use ecad_edit::symbol::{Command, Item, SymbolSetting};
use ecad_kicad::parse_symbols;
use ecad_model::{Board, PinKind, Point, Schematic, ShapeKind};
use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};

use crate::{
    design::Design,
    library_editor::PartEditor,
    panels::browse::{BrowseKind, BrowseList},
    symbol_editor::SymbolEditor,
    workspace::{View, tests::open},
};

fn empty() -> Design {
    Design::new(Board::default(), Schematic::default())
}

fn scratch(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("ecad-symbol-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder.join("Mine.kicad_sym")
}

/// A symbol made in the editor gets pins numbered on of the chosen type, a body, a way back for each step, findings
/// that go when they are put right, and a library KiCad's reader takes, with a second unit.
#[gpui::test]
fn a_new_symbol_is_drawn_checked_and_saved(cx: &mut TestAppContext) {
    let (view, cx) = open(empty(), cx);
    view.update_in(cx, |this, window, cx| {
        this.run("newsym", window, cx);
        assert_eq!(this.view, View::Symbol);
        this.run("sym-rect", window, cx);
        this.symbol_tool_clicked(Point::mm(-5.08, -5.08), false, cx);
        this.symbol_tool_clicked(Point::mm(5.08, 5.08), false, cx);
        this.run("sym-pin", window, cx);
        this.symbol.open.as_mut().unwrap().pin.kind = PinKind::Output;
        this.symbol_tool_clicked(Point::mm(-7.62, 0.), false, cx);
        // Off the 50 mil grid, which the checks find.
        this.symbol_tool_clicked(Point::mm(-7.62, 2.), false, cx);
        let s = this.symbol.open.as_ref().unwrap().history.symbol().clone();
        let pins = &s.units[0].pins;
        assert_eq!(
            (pins[0].number.as_ref(), pins[1].number.as_ref(), pins[1].kind),
            ("1", "2", PinKind::Output)
        );
        assert_eq!(s.units[0].shapes.len(), 1);
        this.run("undo", window, cx);
        assert_eq!(
            this.symbol.open.as_ref().unwrap().history.symbol().units[0].pins.len(),
            1
        );
        this.run("redo", window, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |this, _, cx| {
        let found: Vec<&Finding> = this.symbol.open.as_ref().unwrap().findings.iter().collect();
        assert!(found.iter().any(|f| f.text.contains("grid")), "{found:?}");
        let command = Command::Set {
            items: vec![Item::Pin(0, 1)],
            to: ecad_edit::symbol::Setting::Y(2_540_000),
        };
        this.apply_to_symbol(&command, cx).unwrap();
        this.apply_to_symbol(&Command::AddUnit { copy: Some(1) }, cx).unwrap();
        // The new unit is shown, so its selected pins can be seen.
        assert_eq!(this.symbol.open.as_ref().unwrap().unit, 2);
        this.apply_to_symbol(&Command::Symbol(SymbolSetting::Name("Buffer".into())), cx)
            .unwrap();
    });
    cx.run_until_parked();
    let path = scratch("new");
    view.update_in(cx, |this, window, cx| {
        assert!(this.symbol.open.as_ref().unwrap().findings.is_empty());
        this.write_symbol_file(path.clone(), Some(ecad_kicad::new_symbol_library()), None, window, cx);
    });
    cx.run_until_parked();
    let read = parse_symbols(std::fs::read(&path).unwrap(), &path).unwrap();
    let s = &read.symbols[0];
    let value = s
        .properties
        .iter()
        .find(|p| &*p.name == "Value")
        .map(|p| p.text.text.to_string());
    assert_eq!((&*s.id, value.as_deref()), ("Mine:Buffer", Some("Buffer")));
    assert_eq!(
        s.units
            .iter()
            .filter(|u| u.unit == 2)
            .map(|u| u.pins.len())
            .sum::<usize>(),
        2
    );
    view.update(cx, |this, _| assert!(!this.symbol.open.as_ref().unwrap().has_changes()));
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

/// Saving an edited symbol leaves the other symbols of its library as they were, byte for byte.
#[gpui::test]
fn the_rest_of_the_library_stays_as_it_was(cx: &mut TestAppContext) {
    let path = scratch("rest");
    let (view, cx) = open(empty(), cx);
    view.update_in(cx, |this, window, cx| this.new_symbol(window, cx));
    view.update_in(cx, |this, window, cx| {
        this.write_symbol_file(path.clone(), Some(ecad_kicad::new_symbol_library()), None, window, cx)
    });
    cx.run_until_parked();
    // A second symbol, written by hand as KiCad would, after the first.
    let first = std::fs::read_to_string(&path).unwrap();
    view.update_in(cx, |this, window, cx| {
        this.new_symbol(window, cx);
        this.apply_to_symbol(&Command::Symbol(SymbolSetting::Name("Other".into())), cx)
            .unwrap();
        this.write_symbol_file(path.clone(), Some(first.clone()), None, window, cx);
    });
    cx.run_until_parked();
    let both = std::fs::read_to_string(&path).unwrap();
    view.update_in(cx, |this, window, cx| {
        this.open_symbol_file(path.clone(), Some("New_symbol".into()), window, cx)
    });
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        assert_eq!(this.symbol.open.as_ref().unwrap().names, ["New_symbol", "Other"]);
        this.apply_to_symbol(
            &Command::Move {
                items: vec![Item::Field(0)],
                by: Point::new(1_270_000, 0),
            },
            cx,
        )
        .unwrap();
        this.run("save", window, cx);
    });
    cx.run_until_parked();
    let after = std::fs::read_to_string(&path).unwrap();
    let other = |text: &str| text[text.find("(symbol \"Other\"").unwrap()..].to_owned();
    assert_eq!(other(&after), other(&both));
    assert_ne!(after, both);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

/// While the symbol is in front, the browser lists what the unit on show holds, and schematic commands wait.
#[gpui::test]
fn the_browser_lists_the_symbol_and_the_schematic_waits(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    view.update_in(cx, |this, window, cx| {
        this.browser.list = BrowseList::Sheets;
        this.run("newsym", window, cx);
        this.run("sym-pin", window, cx);
        this.symbol_tool_clicked(Point::ZERO, false, cx);
        this.run("select", window, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        assert_eq!(
            (this.browser.kind, this.browser.list),
            (BrowseKind::Symbol, BrowseList::Design)
        );
        let rows = this.symbol_rows();
        assert_eq!(this.browser.rows.len(), rows.len());
        assert_eq!(this.symbol_row_text(rows[0]), Some(("Pin 1".into(), "Input".into())));
        this.choose_library_row(1, false, cx);
        assert_eq!(this.symbol.open.as_ref().unwrap().selection, [rows[1]]);
        assert!(this.why_not_on_symbol("wire").flatten().is_some());
        let symbol = this.symbol.open.as_mut().unwrap();
        symbol.saved = symbol.history.version();
        this.run("sym-close", window, cx);
        assert_eq!((this.view, this.browser.kind), (View::Schematic, BrowseKind::Parts));
    });
}

/// A click on the drawing picks what is under it, from what is on show.
#[gpui::test]
fn what_is_drawn_maps_back_to_the_symbol(cx: &mut TestAppContext) {
    let (view, cx) = open(empty(), cx);
    view.update_in(cx, |this, window, cx| {
        this.run("newsym", window, cx);
        this.run("sym-pin", window, cx);
        this.symbol_tool_clicked(Point::mm(-2.54, 0.), false, cx);
        this.apply_to_symbol(&Command::AddUnit { copy: None }, cx).unwrap();
    });
    view.update(cx, |this, _| {
        let editor = this.symbol.open.as_ref().unwrap();
        let shown = editor.shown();
        let every = shown.every_item(editor.history.symbol());
        for item in &every {
            assert_eq!(shown.drawn_as(*item).and_then(|d| shown.item_of(d)), Some(*item));
        }
        assert!(every.contains(&Item::Pin(0, 0)));
    });
}

/// The first clicks after the editor opens land where they are made, through the window's own pointer: the first
/// rectangle has both its corners, and the first click with the select tool picks what it is on.
#[gpui::test]
fn the_first_clicks_land_where_they_are_made(cx: &mut TestAppContext) {
    let (view, cx) = open(empty(), cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.simulate_resize(size(px(1480.), px(872.)));
    view.update_in(cx, |this, window, cx| {
        this.run("newsym", window, cx);
        // The view comes at once, as a drawing that grows while the pane slides in moves from under a click.
        assert!(this.sliding.next.is_none());
    });
    cx.run_until_parked();
    // There is no graphics card in a test, so the canvas is told its size as its first picture would.
    view.update(cx, |this, cx| {
        let r = this.frame.panes[1];
        this.sliding.drawn.panes[1] = r;
        this.move_part_view::<SymbolEditor>(cx, |eye| _ = eye.next([r.w as u32, r.h as u32], 1.));
    });
    let at = |cx: &mut VisualTestContext, p: Point| {
        view.read_with(cx, |this, cx| {
            let [x, y] = this.symbol.open.as_ref().unwrap().canvas_eye(cx).on_canvas(p);
            let r = this.sliding.drawn.panes[1];
            point(px(r.x + x as f32), px(r.y + y as f32))
        })
    };
    let click = |cx: &mut VisualTestContext, p| {
        cx.simulate_mouse_move(p, None, Modifiers::default());
        cx.simulate_mouse_down(p, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(p, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
    };
    view.update_in(cx, |this, window, cx| this.run("sym-rect", window, cx));
    let (a, b) = (Point::mm(-5.08, -5.08), Point::mm(5.08, 2.54));
    let (pa, pb) = (at(cx, a), at(cx, b));
    click(cx, pa);
    click(cx, pb);
    view.read_with(cx, |this, _| {
        let s = this.symbol.open.as_ref().unwrap().history.symbol();
        let shapes = &s.units[0].shapes;
        assert_eq!(shapes.len(), 1);
        let ShapeKind::Rect { a: from, b: to, .. } = shapes[0].kind else {
            panic!("not a rectangle");
        };
        assert_eq!((from, to), (a, b));
    });
    view.update_in(cx, |this, window, cx| this.run("select", window, cx));
    let edge = at(cx, Point::mm(-5.08, 0.));
    click(cx, edge);
    view.read_with(cx, |this, _| {
        assert_eq!(this.symbol.open.as_ref().unwrap().selection, [Item::Shape(0, 0)]);
    });
}

/// The foot of the window shows the symbol's grid, 50 mil, and choosing another moves what the pointer keeps to.
#[gpui::test]
fn the_foot_shows_and_changes_the_symbols_grid(cx: &mut TestAppContext) {
    let (view, cx) = open(empty(), cx);
    view.update_in(cx, |this, window, cx| {
        assert_eq!(this.symbol_grid(), None);
        this.run("newsym", window, cx);
        assert_eq!(this.symbol_grid(), Some(1_270_000));
        let lines = this.grid_lines();
        assert_eq!(lines.len(), 4);
        this.set_symbol_grid(2_540_000, cx);
        assert_eq!(<SymbolEditor as PartEditor>::grid(this), 2_540_000);
        this.set_view(View::Board, cx);
        assert_eq!(this.symbol_grid(), None);
    });
}

/// A hidden pin is a dashed line that still picks its pin, and goes from the drawing when hidden pins are not shown.
#[gpui::test]
fn hidden_pins_are_dashed_and_can_be_left_out(cx: &mut TestAppContext) {
    use ecad_edit::symbol::Setting;
    use ecad_model::LineStyle;

    use super::picture::schematic_of;
    let (view, cx) = open(empty(), cx);
    view.update_in(cx, |this, window, cx| {
        this.run("newsym", window, cx);
        this.run("sym-pin", window, cx);
        this.symbol_tool_clicked(Point::mm(-7.62, 0.), false, cx);
        this.symbol_tool_clicked(Point::mm(-7.62, 2.54), false, cx);
        let hide = Command::Set {
            items: vec![Item::Pin(0, 1)],
            to: Setting::Visible(false),
        };
        this.apply_to_symbol(&hide, cx).unwrap();
        let editor = this.symbol.open.as_mut().unwrap();
        let shown = editor.shown();
        let drawn = shown.drawn_as(Item::Pin(0, 1)).unwrap();
        assert_eq!(shown.item_of(drawn), Some(Item::Pin(0, 1)));
        let sheet = &schematic_of(editor.history.symbol(), 1, 1, true).sheets[0];
        assert_eq!(sheet.library[0].units[0].pins.len(), 1);
        assert!(matches!(sheet.shapes.last(), Some(s) if s.style == LineStyle::Dash));
        editor.show_hidden = false;
        assert_eq!(editor.shown().drawn_as(Item::Pin(0, 1)), None);
        let sheet = &schematic_of(editor.history.symbol(), 1, 1, false).sheets[0];
        assert!(sheet.shapes.is_empty());
    });
}

/// Adding or removing a pin's other function keeps the pin selected, so its panel stays open.
#[gpui::test]
fn the_pin_stays_selected_while_its_functions_change(cx: &mut TestAppContext) {
    let (view, cx) = open(empty(), cx);
    view.update_in(cx, |this, window, cx| {
        this.run("newsym", window, cx);
        this.run("sym-pin", window, cx);
        this.symbol_tool_clicked(Point::mm(-7.62, 0.), false, cx);
        this.symbol.open.as_mut().unwrap().selection = vec![Item::Pin(0, 0)];
        this.apply_to_symbol(&Command::AddAlternate("1".into()), cx).unwrap();
        this.apply_to_symbol(&Command::RemoveAlternate(0), cx).unwrap();
        assert_eq!(this.symbol.open.as_ref().unwrap().selection, [Item::Pin(0, 0)]);
    });
}
