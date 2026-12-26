//! Symbols in another style than the files have them in. Their texts can be drawn beside their places then.

use std::sync::Arc;

use ecad_model::Rect;
use ecad_render::{SheetScene, SymbolStyle};

use super::*;

const VALUE: Item = Item::Field(0, 1);

/// The project with the values of both resistors in their boxes, drawn the American way.
fn american(cx: &mut TestAppContext) -> (Project, Window<'_>) {
    let project = Project::new();
    let top = std::fs::read_to_string(project.path()).unwrap();
    let inside = ["50.8", "66.04"].iter().fold(top, |text, y| {
        let beside = format!("(at {} {y} 0)", 50.8 - 5.08);
        assert_eq!(text.matches(&beside).count(), 1);
        text.replace(&beside, &format!("(at 50.8 {y} 0)"))
    });
    project.write("t.kicad_sch", &inside);
    let (view, cx) = window(&project, cx);
    view.update(cx, |this, cx| this.set_symbol_style(SymbolStyle::American, cx));
    cx.run_until_parked();
    (project, (view, cx))
}

/// The sheet as the canvas has it.
fn shown(view: &Entity<Workspace>, cx: &VisualTestContext) -> Arc<SheetScene> {
    view.read_with(cx, |this, cx| {
        this.sheet_canvas.read(cx).drawer().scene().unwrap().clone()
    })
}

fn middle(r: Rect) -> Point {
    Point::new(r.min.x.midpoint(r.max.x), r.min.y.midpoint(r.max.y))
}

/// Where the values of R1 and R2 are in the design, and where they are seen.
fn values(view: &Entity<Workspace>, cx: &VisualTestContext) -> [(Point, Point); 2] {
    let (sheet, shown) = (sheet(view, cx), shown(view, cx));
    [0, 1].map(|n| {
        let own = sheet.symbols[n as usize].properties[1].text.at;
        (own, own + shown.text_shift(Item::Field(n, 1)))
    })
}

fn choose(view: &Entity<Workspace>, cx: &mut VisualTestContext, items: &[Item]) {
    let list = items.iter().map(|item| (0, *item)).collect();
    view.update(cx, |this, cx| this.select(Selection::on_sheets(list), false, cx));
}

#[gpui::test]
fn a_text_is_picked_up_where_it_is_seen(cx: &mut TestAppContext) {
    let (_project, (view, cx)) = american(cx);
    let [(own, seen), _] = values(&view, cx);
    assert_eq!(own, Point::mm(50.8, 50.8));
    assert_ne!(own, seen);
    let from = middle(shown(&view, cx).item_bounds(VALUE));
    let start = shown(&view, cx).item_bounds(VALUE);
    let to = from + Point::mm(20.32, 5.08);
    drag(
        &view,
        cx,
        &[from, from + Point::mm(2.54, 0.), to].map(millimetres),
        NONE,
    );
    assert_eq!(selected(&view, cx), [VALUE]);
    let by = Point::mm(20.32, 5.08);
    let now = shown(&view, cx).item_bounds(VALUE);
    assert_eq!(
        (now.min, now.max),
        (start.min + by, start.max + by),
        "it stays under the pointer"
    );
    let_go(cx);
    // It lands where it was seen to, before and after everything has caught up.
    assert_eq!(values(&view, cx)[0], (seen + by, seen + by));
    view.read_with(cx, |this, _| assert!(!this.drafting.is_behind()));
    run(&view, cx, "undo");
    assert_eq!(values(&view, cx)[0], (own, seen), "one step");
}

#[gpui::test]
fn a_text_that_is_put_back_where_it_was_stays_as_it_is_in_the_file(cx: &mut TestAppContext) {
    let (_project, (view, cx)) = american(cx);
    let before = values(&view, cx);
    let from = middle(shown(&view, cx).item_bounds(VALUE));
    let way = [from, from + Point::mm(5.08, 0.), from].map(millimetres);
    drag(&view, cx, &way, NONE);
    assert_eq!(selected(&view, cx), [VALUE]);
    let_go(cx);
    assert_eq!((values(&view, cx), steps(&view, cx)), (before, 0));
}

#[gpui::test]
fn every_command_that_moves_a_text_begins_where_it_is_seen(cx: &mut TestAppContext) {
    let (_project, (view, cx)) = american(cx);
    let before = values(&view, cx);
    let [(own, first), (_, second)] = before;
    let step = Point::new(crate::drawings::schematic::GRID, 0);
    let two = [VALUE, Item::Field(1, 1)];
    // The keys go to the drawing once it has been clicked.
    click(&view, cx, (80., 66.));
    choose(&view, cx, &[VALUE]);
    for id in ["rotate", "rotateback"] {
        run(&view, cx, id);
        assert_eq!(values(&view, cx)[0].0, first, "{id}");
        run(&view, cx, "undo");
        assert_eq!(values(&view, cx), before);
    }
    press(cx, "right");
    assert_eq!(values(&view, cx)[0].0, first + step);
    press(cx, "right right left");
    assert_eq!(values(&view, cx)[0].0, first + step + step);
    run(&view, cx, "undo");
    assert_eq!(values(&view, cx), before, "one step");

    // One that does not have to move stays at its place in the file.
    let other = Item::Field(1, 0);
    choose(&view, cx, &[VALUE, other]);
    run(&view, cx, "al-top");
    assert_eq!(values(&view, cx)[0].0, own);
    assert_eq!(sheet(&view, cx).symbols[1].properties[0].text.at.y, first.y);
    run(&view, cx, "undo");
    run(&view, cx, "al-bottom");
    let at = sheet(&view, cx).symbols[1].properties[0].text.at;
    assert_eq!(values(&view, cx)[0].0, Point::new(first.x, at.y));
    run(&view, cx, "undo");

    // Both go about the middle between them.
    choose(&view, cx, &two);
    run(&view, cx, "mirrorup");
    let after = values(&view, cx);
    assert_eq!([after[0].0.x, after[1].0.x], [first.x, second.x]);
    assert_eq!(after[0].0.y - after[1].0.y, second.y - first.y);
    run(&view, cx, "undo");
    assert_eq!(values(&view, cx), before);
}

#[gpui::test]
fn what_is_carried_keeps_the_style_and_its_texts(cx: &mut TestAppContext) {
    let (_project, (view, cx)) = american(cx);
    let part = Item::Symbol(0);
    let before = shown(&view, cx);
    let (body, value) = (before.item_bounds(part), before.item_bounds(VALUE));
    let own = view.read_with(cx, |this, _| this.design.schematic.clone());
    drag(&view, cx, &[(50.8, 50.8), (60., 50.8), (71.12, 45.72)], NONE);
    let by = Point::mm(20.32, -5.08);
    let now = shown(&view, cx);
    assert_eq!(now.style.symbols, SymbolStyle::American);
    assert!(!Arc::ptr_eq(now.whole(), &now));
    let moved = |r: Rect| (r.min + by, r.max + by);
    let bounds = |item| {
        let area = now.item_bounds(item);
        (area.min, area.max)
    };
    assert_eq!((bounds(part), bounds(VALUE)), (moved(body), moved(value)));
    // Turned on the way, its texts still keep off it.
    for _ in 0..3 {
        press(cx, "space");
        let now = shown(&view, cx);
        assert!(!now.item_bounds(VALUE).intersects(&now.item_bounds(part)));
    }
    press(cx, "space");
    let_go(cx);
    view.read_with(cx, |this, _| {
        let shift = |s: &ecad_model::Schematic| {
            let symbol = &s.sheets[0].symbols[0];
            symbol.properties[1].text.at - symbol.place.at
        };
        assert_eq!(
            shift(&this.design.schematic),
            shift(&own),
            "nothing of it gets into the design"
        );
    });
    let last = shown(&view, cx);
    assert!(Arc::ptr_eq(last.whole(), &last));
    let anew = SheetScene::styled(&last.schematic, 0, &last.nets, last.style.clone());
    assert_eq!(last.counts(), anew.unwrap().counts());
}

#[gpui::test]
fn a_new_part_comes_in_the_style(cx: &mut TestAppContext) {
    let (_project, (view, cx)) = american(cx);
    choose(&view, cx, &[Item::Symbol(0)]);
    run(&view, cx, "duplicate");
    hover(&view, cx, (90., 90.));
    let now = shown(&view, cx);
    let new = now.sheet().symbols.len() as u32 - 1;
    let (body, value) = (now.item_bounds(Item::Symbol(new)), now.item_bounds(Item::Field(new, 1)));
    assert!(!value.is_empty() && !value.intersects(&body));
    click(&view, cx, (90., 90.));
    view.read_with(cx, |this, _| {
        let sheets = this.design.sheets.iter().flatten();
        assert!(sheets.clone().all(|sheet| sheet.style.symbols == SymbolStyle::American));
        assert!(sheets.clone().all(|sheet| Arc::ptr_eq(sheet.whole(), sheet)));
    });
}
