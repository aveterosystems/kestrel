//! A room drawn for the selected parts.

use ecad_model::Rect;
use ecad_needs::{Ask, Corrections};

use super::*;

/// The areas on the board, and whether each is firm.
fn rooms(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<(Rect, bool)> {
    let needs = view.read_with(cx, |this, _| Corrections::on(&this.design.board).needs);
    let rooms = needs.into_iter().filter_map(|need| match need.ask {
        Ask::Within { area, firm, .. } => Some((area, firm)),
        _ => None,
    });
    rooms.collect()
}

#[gpui::test]
fn a_room_is_drawn_for_the_selected_parts(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    run(&view, cx, "partroom");
    assert_eq!(said(&view, cx), "Select the parts first, then draw their room.");
    let marks = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.room_marks(&this.design.board).len());
    assert_eq!(marks(cx), 0);
    let draw = |cx: &mut VisualTestContext, corners: [(f64, f64); 2]| {
        view.update(cx, |this, cx| this.select(Selection::Parts(vec![0, 1]), false, cx));
        run(&view, cx, "partroom");
        for (x, y) in corners {
            click(&view, cx, x, y);
        }
    };
    draw(cx, [(120., 85.), (120., 95.)]);
    assert_eq!(said(&view, cx), "The room needs a width and a height.");
    click(&view, cx, 140., 100.);
    let area = |a: (f64, f64), b: (f64, f64)| Rect::around([Point::mm(a.0, a.1), Point::mm(b.0, b.1)]);
    assert_eq!(rooms(&view, cx), [(area((120., 85.), (140., 100.)), true)]);
    view.read_with(cx, |this, _| assert_eq!(this.tool, "select"));
    let is_kept = |this: &Workspace, _: &gpui::App| this.settings.layout.last_tools.contains("partroom");
    assert!(!view.read_with(cx, is_kept), "the button still opens the parts");
    // Four sides and the names of the parts.
    assert_eq!(marks(cx), 5);
    // Drawn again it is the same room in another place.
    draw(cx, [(100., 85.), (125., 105.)]);
    assert_eq!(rooms(&view, cx), [(area((100., 85.), (125., 105.)), true)]);

    view.update(cx, |this, _| this.board_shows.extras.remove("rooms"));
    assert_eq!(marks(cx), 0);
}
