use ecad_model::{Board, Point};
use ecad_nets::{Item, pins};
use gpui::{Entity, Modifiers, MouseButton, MouseDownEvent, TestAppContext, VisualTestContext, point, px, size};

use crate::{
    design::Design,
    drawings::DrawingId,
    workspace::{Selection, View, Workspace, tests::open},
};

/// Shows only the schematic, and gives its canvas a size, as there is no graphics card in a test.
fn settle(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update(cx, |this, cx| {
        this.view = View::Schematic;
        cx.notify();
    });
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        let rect = this.frame.panes[0];
        this.sliding.drawn.panes[0] = rect;
        this.move_view(DrawingId::Sheet, cx, |e| {
            e.still = true;
            e.next([rect.w as u32, rect.h as u32], 1.);
            e.fit();
        });
    });
}

fn at(view: &Entity<Workspace>, cx: &VisualTestContext, p: Point) -> gpui::Point<gpui::Pixels> {
    view.read_with(cx, |this, cx| {
        let ([x, y], r) = (
            this.eye_of(DrawingId::Sheet, cx).unwrap().on_canvas(p),
            this.sliding.drawn.panes[0],
        );
        point(px(x as f32 + r.x), px(y as f32 + r.y))
    })
}

fn click(view: &Entity<Workspace>, cx: &mut VisualTestContext, p: Point) {
    let p = at(view, cx, p);
    cx.simulate_mouse_down(p, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(p, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn the_schematic_and_the_board_select_together(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    // A part selected anywhere opens its sheet.
    view.update(cx, |this, cx| this.select_named(Some("U4".into()), cx));
    settle(&view, cx);
    let (part, middle, pin, gnd) = view.read_with(cx, |this, _| {
        let d = &this.design;
        assert_eq!(d.sheet_name(this.sheet), "Processor");
        let [Item::Symbol(i)] = this.picked_symbols()[..] else {
            panic!("one symbol")
        };
        let y = &this.sheet_scene().unwrap().sheet().symbols[i as usize];
        let part = d.facts.part_of["U4"];
        let pads = &d.board.footprints[part].pads;
        let k = pads.iter().position(|p| d.net_name(p.net) == "GND").unwrap();
        let sheet = this.sheet_scene().unwrap().sheet();
        let pin = pins(sheet, y, 1).nth(k).unwrap();
        // Along the pin, away from the label at its end.
        let way = if pin.angle == 0. { 3 } else { -3 };
        let along = y.apply(pin.at) + Point::new(way * 1_270_000, 0);
        (part, y.place.at, along, pads[k].net)
    });
    view.update(cx, |this, cx| this.select(Selection::Nothing, true, cx));
    click(&view, cx, middle);
    view.read_with(cx, |this, _| assert_eq!(this.selection, Selection::Parts(vec![part])));
    // The pin of a part that is selected already means its net, which lights up on both.
    click(&view, cx, pin);
    view.read_with(cx, |this, cx| {
        assert_eq!(this.selection, Selection::Net(gnd));
        let light = this.sheet_canvas.read(cx).drawer().light.clone().unwrap();
        assert_eq!(this.design.nets.name(light.nets[0]), "GND");
        assert_eq!(this.lit_nets(), [gnd]);
    });
    // Going to another sheet by hand keeps the net lit there.
    view.update(cx, |this, cx| {
        this.set_sheet(1, cx);
        assert!(this.sheet_canvas.read(cx).drawer().light.is_some());
        this.select(Selection::Nothing, true, cx);
        assert!(this.sheet_canvas.read(cx).drawer().light.is_none());
    });
}

#[gpui::test]
fn a_double_click_opens_a_child_sheet_and_a_key_goes_back(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    settle(&view, cx);
    let middle = view.read_with(cx, |this, _| {
        let c = &this.sheet_scene().unwrap().sheet().children[2];
        c.at + Point::new(c.size.0 / 2, c.size.1 / 2)
    });
    click(&view, cx, middle);
    view.read_with(cx, |this, _| {
        assert_eq!(this.selection, Selection::Drawn(vec![(0, Item::Sheet(2))]))
    });
    let e = MouseDownEvent {
        button: MouseButton::Left,
        position: at(&view, cx, middle),
        modifiers: Modifiers::default(),
        click_count: 2,
        first_mouse: false,
    };
    cx.simulate_event(e);
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert_eq!(this.design.sheet_name(this.sheet), "USB and debug");
        assert_eq!(this.selection, Selection::Nothing);
    });
    cx.simulate_keystrokes("alt-backspace");
    view.read_with(cx, |this, _| assert_eq!(this.sheet, 0));
}

/// Without a board the parts and nets come from the schematic, and are the same ones.
#[test]
fn a_schematic_alone_has_the_parts_and_nets_of_the_board() {
    let full = crate::example::design();
    let alone = Design::new(Board::default(), full.schematic.clone());
    assert!(!alone.has_board && full.has_board);
    let list = |d: &Design| {
        let pins = |i: &usize| {
            let f = &d.board.footprints[*i];
            let pads = f.pads.iter();
            let pads: Vec<_> = pads
                .map(|p| {
                    (
                        p.number.to_string(),
                        d.net_name(p.net).replace("No net", "Not connected"),
                    )
                })
                .collect();
            (f.reference().to_owned(), f.value().to_owned(), f.library.clone(), pads)
        };
        let nets: Vec<_> = d.facts.net_list.iter().map(|n| d.net_name(*n)).collect();
        (d.facts.part_list.iter().map(pins).collect::<Vec<_>>(), nets)
    };
    let ((parts, nets), (want, want_nets)) = (list(&alone), list(&full));
    assert_eq!(parts.len(), want.len());
    for (a, b) in parts.iter().zip(&want) {
        assert_eq!(a, b);
    }
    assert_eq!(nets, want_nets);
}
