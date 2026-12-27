//! Placing test points by clicks, as far as the file.

use ecad_model::{NetId, PadUse, Point, Side, mm};
use gpui::TestAppContext;

use super::*;
use crate::editing::boxes::Figure;

/// The reference, side, net, place and width of what the clicks have added.
fn placed(view: &Entity<Workspace>, cx: &VisualTestContext, before: usize) -> Vec<(String, Side, String, Point, i64)> {
    view.read_with(cx, |this, _| {
        let board = &this.design.board;
        let new = board.footprints[before..].iter();
        new.map(|f| {
            let net = this.design.net_name(f.pads[0].net).to_owned();
            // Along a track it goes where the pointer is, which is on whole pixels.
            let at = Point::new((f.place.at.x + 50) / 100 * 100, f.place.at.y);
            (f.reference().to_owned(), f.side, net, at, f.pads[0].size.0)
        })
        .collect()
    })
}

#[gpui::test]
fn a_test_point_takes_the_net_that_is_clicked_or_the_last_one(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let before = view.read_with(cx, |this, _| this.design.board.footprints.len());
    run(&view, cx, "testpoint");
    // On nothing, with no net to go by.
    click(&view, cx, 135., 90.);
    assert_eq!(placed(&view, cx, before), []);
    assert_eq!(
        said(&view, cx),
        "Click a track, via or copper area, or select a net first."
    );
    click(&view, cx, 114., 100.03);
    click(&view, cx, 135., 90.);
    let out = |name: &str, x, y| (name.to_owned(), Side::Top, "OUT".to_owned(), Point::mm(x, y), mm(1.));
    assert_eq!(
        placed(&view, cx, before),
        [out("TP1", 114., 100.), out("TP2", 135., 90.)]
    );
    view.read_with(cx, |this, _| assert_eq!(this.tool, "testpoint"));
    run(&view, cx, "undo");
    assert_eq!(placed(&view, cx, before).len(), 1);
    run(&view, cx, "save");
    let board = file.board();
    let pad = &board.footprints[before].pads[0];
    assert_eq!((pad.used_as, pad.net == NetId::NONE), (PadUse::TestPoint, false));
}

#[gpui::test]
fn its_type_side_and_size_are_chosen_first(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let before = view.read_with(cx, |this, _| this.design.board.footprints.len());
    run(&view, cx, "testpoint");
    let type_in = |cx: &mut VisualTestContext, figure, words: &str| {
        view.update_in(cx, |this, window, cx| this.focus_figure(figure, window, cx));
        cx.simulate_keystrokes(&crate::keys::stroke("Ctrl+A"));
        cx.simulate_input(words);
        cx.simulate_keystrokes("enter");
    };
    type_in(cx, Figure::TestPointSize, "50");
    let size = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.settings.routing.test_point.size);
    assert_eq!(size(cx), mm(1.), "no board has one as wide as that");
    type_in(cx, Figure::TestPointSize, "1.27");
    assert_eq!(size(cx), mm(1.27));
    // The ground area is on the bottom only.
    run(&view, cx, "bottomcopper");
    click(&view, cx, 135., 90.);
    let below = placed(&view, cx, before).pop().unwrap();
    assert_eq!((below.1, &*below.2, below.4), (Side::Bottom, "GND", mm(1.27)));
    view.update(cx, |this, cx| {
        this.settings.routing.test_point.hole = Some(mm(0.7));
        cx.notify();
    });
    cx.run_until_parked();
    type_in(cx, Figure::TestPointHole, "1.27");
    type_in(cx, Figure::TestPointHole, "0.6");
    let saved = view.read_with(cx, |this, _| serde_json::to_string(&this.settings.routing).unwrap());
    let read: crate::routing::RoutingChoices = serde_json::from_str(&saved).unwrap();
    view.read_with(cx, |this, _| assert_eq!(read, this.settings.routing));
    click(&view, cx, 125., 90.);
    let through = view.read_with(cx, |this, _| this.design.board.footprints.last().unwrap().pads[0].drill);
    assert_eq!(through, Some((mm(0.6), mm(0.6))));
}
