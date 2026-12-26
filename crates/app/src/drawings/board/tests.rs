use std::{sync::Arc, time::Instant};

use ecad_model::{Layer, LayerId, LayerKind, Point, Side};
use gpui::{Context, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};

use crate::{
    drawings::{
        DrawingId,
        board::{BoardDraw, BoardLook, SharedBoardOnCard},
    },
    workspace::{Selection, Workspace},
};

#[test]
fn a_board_turning_over_changes_sides_half_way() {
    let mut b = BoardDraw::new(crate::example::design().scene, SharedBoardOnCard::default());
    let size = [800, 600];
    b.next(size, 1.);
    let below = |b: &BoardDraw| BoardLook {
        flipped: true,
        active: LayerId(3),
        ..b.look.clone()
    };
    let look = below(&b);
    b.look_at(look.clone());
    assert!(b.next(size, 1.));
    assert_eq!((b.view().active, b.view().camera.flipped), (LayerId(0), false));
    // It is drawn again on the way, and even so it gets there.
    let from = Instant::now();
    let mut last = 1.;
    while !b.view().camera.flipped {
        assert!(from.elapsed().as_secs() < 5 && b.view().width <= last);
        last = b.view().width;
        // One picture is of one moment, however long it takes.
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert_eq!(b.view().width, last);
        b.look_at(look.clone());
        b.next(size, 1.);
    }
    assert_eq!(b.view().active, LayerId(3));
    while b.next(size, 1.) {
        assert!(from.elapsed().as_secs() < 5);
        b.look_at(look.clone());
    }
    assert_eq!((b.view().width, b.view().camera.flipped), (1., true));
    // With reduced motion it is over at once.
    b.look_at(BoardLook {
        flipped: false,
        still: true,
        ..look
    });
    assert_eq!((b.view().width, b.view().camera.flipped), (1., false));
}

/// Dimensions and notes are on layers of the user, which are of no side.
#[gpui::test]
fn drawings_and_notes_show_when_asked_for(cx: &mut TestAppContext) {
    let mut design = crate::example::design();
    let notes = LayerId(design.board.layers.len() as u8);
    Arc::make_mut(&mut design.board.layers).push(Layer {
        name: "Dwgs.User".into(),
        title: None,
        kind: LayerKind::User,
        side: Side::Top,
    });
    let (view, cx) = crate::workspace::tests::open(design, cx);
    view.update(cx, |this, cx| {
        assert!(!this.board_look(cx).visible.contains(notes));
        this.board_shows.extras.insert("notes");
        assert!(this.board_look(cx).visible.contains(notes));
        this.board_shows.flipped = true;
        assert!(this.board_look(cx).visible.contains(notes));
    });
}

#[gpui::test]
fn the_pointer_selects_moves_and_measures(cx: &mut TestAppContext) {
    let (view, cx) = crate::workspace::tests::open(crate::example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    view.update(cx, |this, cx| {
        this.board_shows.filter = [true; 5];
        // Not by its command, as the drawings would still be sliding when they are clicked.
        this.view = crate::workspace::View::Board;
        cx.notify();
    });
    cx.run_until_parked();
    // There is no graphics card in a test, so the canvas is told its size.
    let to = |this: &mut Workspace, cx: &mut Context<Workspace>| {
        let r = this.frame.panes[1];
        this.sliding.drawn.panes[1] = r;
        this.move_view(DrawingId::Board, cx, |e| {
            e.next([r.w as u32, r.h as u32], 1.);
        });
    };
    view.update(cx, to);
    let at = |view: &Entity<Workspace>, cx: &mut VisualTestContext, p: Point| {
        view.read_with(cx, |this, cx| {
            let b = this.board_canvas.read(cx).drawer();
            let [x, y] = b.eye.on_canvas(p);
            let r = this.sliding.drawn.panes[1];
            point(px(r.x + x as f32), px(r.y + y as f32))
        })
    };
    let click = |cx: &mut VisualTestContext, p, held| {
        cx.simulate_mouse_move(p, None, held);
        cx.simulate_mouse_down(p, MouseButton::Left, held);
        cx.simulate_mouse_up(p, MouseButton::Left, held);
        cx.run_until_parked();
    };
    let none = Modifiers::default();

    // A pad gives its part, then its net, which lights up.
    let d = view.read_with(cx, |this, _| this.design.clone());
    let (part, pad) = d
        .facts
        .net_list
        .iter()
        .find_map(|n| d.net(*n).pins.first().copied())
        .unwrap();
    let f = &d.board.footprints[part];
    let place = f.place.apply(f.pads[pad].at);
    let p = at(&view, cx, place);
    click(cx, p, none);
    view.read_with(cx, |this, cx| {
        assert_eq!(this.selection, Selection::Parts(vec![part]));
        assert!(this.board_canvas.read(cx).drawer().light.is_none());
    });
    click(cx, p, none);
    view.read_with(cx, |this, cx| {
        assert_eq!(this.selection, Selection::Net(f.pads[pad].net));
        let light = this.board_canvas.read(cx).drawer().light.clone().unwrap();
        assert_eq!(light.what.nets, [f.pads[pad].net]);
    });

    // Nothing is outside the board. The view does not move by any of this.
    let still = view.read_with(cx, |this, cx| this.board_canvas.read(cx).drawer().eye.camera());
    let edge = view.read_with(cx, |this, _| this.sliding.drawn.panes[1]);
    click(cx, point(px(edge.x + 6.), px(edge.y + 60.)), none);
    view.read_with(cx, |this, cx| {
        assert_eq!(this.selection, Selection::Nothing);
        assert!(this.board_canvas.read(cx).drawer().light.is_none());
        assert_eq!(this.board_canvas.read(cx).drawer().eye.camera(), still);
    });

    // A box over everything, and with Shift a part taken out again.
    let (a, b) = (
        point(px(edge.x + 6.), px(edge.y + 6.)),
        point(px(edge.x + edge.w - 6.), px(edge.y + edge.h - 6.)),
    );
    let left = MouseButton::Left;
    cx.simulate_mouse_down(a, left, none);
    cx.simulate_mouse_move(p, left, none);
    cx.simulate_mouse_move(b, left, none);
    cx.simulate_mouse_up(b, left, none);
    cx.run_until_parked();
    let parts = |this: &Workspace, _: &gpui::App| {
        let things = this.selection.things();
        things
            .iter()
            .filter(|i| matches!(i, ecad_edit::Item::Footprint(_)))
            .count()
    };
    let all = view.read_with(cx, parts);
    assert_eq!(all, d.board.footprints.len());
    let shift = Modifiers { shift: true, ..none };
    click(cx, p, shift);
    assert_eq!(view.read_with(cx, parts), all - 1);

    // The right button drags the board along with the pointer, and opens no menu.
    let right = MouseButton::Right;
    cx.simulate_mouse_down(p, right, none);
    cx.simulate_mouse_move(p + point(px(20.), px(0.)), right, none);
    cx.simulate_mouse_move(p + point(px(50.), px(30.)), right, none);
    cx.simulate_mouse_up(p + point(px(50.), px(30.)), right, none);
    let now = at(&view, cx, place) - p;
    assert!(
        (f32::from(now.x) - 50.).abs() < 0.1 && (f32::from(now.y) - 30.).abs() < 0.1,
        "{now:?}"
    );
    view.read_with(cx, |this, _| assert!(this.overlay.is_none() && this.drag.is_none()));
    // Without a drag it opens one.
    cx.simulate_mouse_down(p, right, none);
    cx.simulate_mouse_up(p, right, none);
    view.read_with(cx, |this, _| assert!(this.overlay.is_some()));
    cx.simulate_keystrokes("escape");

    // Measuring takes two clicks, and Escape puts it away.
    view.update_in(cx, |this, window, cx| this.run("measure", window, cx));
    cx.run_until_parked();
    view.update(cx, to);
    for x in [10., 40.] {
        let p = at(&view, cx, Point::mm(x, 10.));
        click(cx, p, none);
    }
    view.read_with(cx, |this, _| {
        let (a, b) = this.pointer.measured.unwrap();
        assert!((a.distance(b.unwrap()) - 30e6).abs() < 1e5);
    });
}
