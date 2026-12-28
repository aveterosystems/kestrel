//! The title block and the size of the page, of one sheet and of all.

use std::sync::Arc;

use super::*;

fn titles(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<ecad_model::Title> {
    let of = |sheet: &Arc<ecad_model::Sheet>| sheet.title.clone();
    view.read_with(cx, |this, _| this.design.schematic.sheets.iter().map(of).collect())
}

fn see_the_page(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    let page = ecad_model::Rect::around([Point::ZERO, Point::mm(297., 210.)]);
    view.update(cx, |this, cx| {
        this.move_view(DrawingId::Sheet, cx, |eye| eye.show(page))
    });
}

/// Waits for the section to open, by the clock on the wall.
fn draw_again(cx: &mut VisualTestContext) {
    std::thread::sleep(std::time::Duration::from_millis(300));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

#[gpui::test]
fn a_title_block_is_filled_in_and_put_on_all_sheets(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    cx.update(|window, _| window.activate_window());
    // A page is 297 by 210, and its title block is in the lower right corner.
    see_the_page(&view, cx);
    double_click(&view, cx, (240., 190.));
    draw_again(cx);
    enter(cx, "Divider");
    assert_eq!(&*titles(&view, cx)[0].title, "Divider");
    assert_eq!(&*titles(&view, cx)[1].title, "", "only on this sheet");
    fill(cx, "box Revision", "B");
    click_on(cx, "all sheets Revision");
    assert!(titles(&view, cx).iter().all(|title| &*title.revision == "B"));
    assert!(cx.debug_bounds("all sheets Revision").is_none(), "they all say so now");
    click_on(cx, "today");
    let date = titles(&view, cx)[0].date.clone();
    assert!(date.parse::<jiff::civil::Date>().is_ok(), "{date}");
    assert!(cx.debug_bounds("today").is_none());
    assert!(cx.debug_bounds("box Comment 2").is_none());
    fill(cx, "box Comment 1", "first");
    fill(cx, "box Comment 2", "second");
    assert_eq!(steps(&view, cx), 6);

    // Sideways, and then a size of its own.
    click_on(cx, "Portrait");
    assert_eq!(&*titles(&view, cx)[0].paper, "A4 portrait");
    draw_again(cx);
    let chooser = cx.debug_bounds("page size").unwrap();
    cx.simulate_click(chooser.origin + point(px(12.), px(12.)), NONE);
    press(cx, "end enter");
    fill(cx, "box Width", "8in");
    assert_eq!(&*titles(&view, cx)[0].paper, "User 203.2 297");
    fill(cx, "box Width", "20");
    assert_eq!(&*titles(&view, cx)[0].paper, "User 203.2 297", "too small to be a page");
    press(cx, "escape");

    run(&view, cx, "save");
    let saved: Vec<_> = project.saved().sheets.iter().map(|sheet| sheet.title.clone()).collect();
    assert_eq!(saved, titles(&view, cx));
    for _ in 0..steps(&view, cx) {
        run(&view, cx, "undo");
    }
    assert!(
        titles(&view, cx)
            .iter()
            .all(|title| title.revision.is_empty() && title.date.is_empty())
    );
}

/// What is typed on one sheet stays there when another one is gone to before Enter.
#[gpui::test]
fn what_was_typed_goes_to_the_sheet_it_was_typed_for(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    cx.update(|window, _| window.activate_window());
    run(&view, cx, "titleblock");
    draw_again(cx);
    cx.simulate_input("Top");
    view.update_in(cx, |this, window, cx| {
        this.set_sheet(1, cx);
        this.panes_focus[0].focus(window, cx);
    });
    cx.run_until_parked();
    let [top, below] = &titles(&view, cx)[..] else {
        panic!("two sheets")
    };
    assert_eq!((&*top.title, &*below.title), ("Top", ""));
}

/// One choice for the whole project, kept where KiCad has it.
#[gpui::test]
fn wires_hop_over_each_other_when_that_is_chosen(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    cx.update(|window, _| window.activate_window());
    let hops = |view: &Entity<Workspace>, cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            let drawn = this
                .design
                .sheets
                .iter()
                .flatten()
                .map(|sheet| sheet.schematic.wire_hops);
            let now = this.design.schematic.wire_hops;
            assert!(drawn.into_iter().all(|drawn| drawn == now), "every sheet follows");
            now
        })
    };
    assert_eq!(hops(&view, cx), ecad_model::WireHops::Off);
    run(&view, cx, "titleblock");
    draw_again(cx);
    let chooser = cx.debug_bounds("wire hops").unwrap();
    cx.simulate_click(chooser.origin + point(px(12.), px(12.)), NONE);
    press(cx, "end enter");
    assert_eq!(hops(&view, cx), ecad_model::WireHops::Largest);
    run(&view, cx, "save");
    assert_eq!(project.saved().wire_hops, ecad_model::WireHops::Largest);
    run(&view, cx, "undo");
    assert_eq!(hops(&view, cx), ecad_model::WireHops::Off);
}
