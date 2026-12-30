//! Moving panels between sides, tabs and buttons, and dragging the gaps.

use super::*;

#[test]
fn tabs_share_a_spot_and_only_the_front_one_shows() {
    let mut layout = two_on_the_left();
    layout.join(Browse, History);
    assert_eq!(layout.groups(Side::Left), [vec![History, Browse]]);
    assert!(layout.is_seen(Browse) && !layout.is_seen(History));
    layout.bring_up(History);
    assert_eq!(layout.fronts(Side::Left), [History]);
    // The leader leaves, and the next one leads in its place.
    layout.move_to(History, Side::Right, 0);
    assert_eq!(layout.groups(Side::Left), [vec![Browse]]);
    assert_eq!(layout.fronts(Side::Right), [History, Props]);
    layout.join(History, Props);
    layout.take_out(Props);
    assert_eq!(layout.groups(Side::Right), [vec![Simulation, History], vec![Props]]);
}

#[test]
fn panels_move_along_a_side_with_their_tabs() {
    let mut layout = two_on_the_left();
    layout.join(Props, Browse);
    assert_eq!(layout.groups(Side::Left), [vec![History], vec![Browse, Props]]);
    layout.nudge(Props, false);
    assert_eq!(layout.groups(Side::Left), [vec![Browse, Props], vec![History]]);
    layout.nudge(Browse, false);
    assert_eq!(layout.groups(Side::Left), [vec![Browse, Props], vec![History]]);
}

#[test]
fn gaps_stop_at_their_limits_and_a_side_closes_when_pushed_past() {
    let layout = built_in("Two sides");
    let f = frame(&layout);
    let left = Gap::Side(Side::Left);
    assert_eq!(layout.resized(left, &f, 40., 0.).size[0], 310.);
    assert_eq!(layout.resized(left, &f, 900., 0.).size[0], 460.);
    assert_eq!(layout.resized(left, &f, -100., 0.).size[0], 190.);
    assert!(layout.resized(left, &f, -170., 0.).off[0]);
    let shut = Layout {
        off: [true, false, false],
        ..layout.clone()
    };
    assert!(!shut.resized(left, &frame(&shut), 120., 0.).off[0]);
    assert_eq!(layout.resized(Gap::Split, &f, 9000., 0.).split, 0.85);

    let two = two_on_the_left();
    let grown = two.resized(Gap::Panel(Browse), &frame(&two), 0., -500.);
    let g = frame(&grown);
    assert_eq!(g.panel(History).map(|r| r.h.round()), Some(132.));
    assert_eq!(g.panel(Browse).map(|r| r.h.round()), Some(662.));
    let mut back = grown;
    back.reset(Gap::Panel(Browse));
    assert_eq!(frame(&back), frame(&two));
}

#[test]
fn a_header_joins_an_edge_inserts_and_the_middle_does_nothing() {
    let layout = two_on_the_left();
    let f = frame(&layout);
    let head = layout.spot(Browse, &f, &[], 1300., 60.).expect("over a header");
    assert_eq!((head.join, head.go), (true, DropMove::Join(Props)));
    let under = layout.spot(Browse, &f, &[], 1300., 830.).expect("under the panel");
    // Behind the two there.
    assert_eq!((under.join, under.go), (false, DropMove::To(Side::Right, 2)));
    assert_eq!(layout.spot(Browse, &f, &[], 700., 400.), None);
    // Nothing is at the bottom yet, so the whole strip lights up.
    let low = layout.spot(Browse, &f, &[], 700., 820.).expect("the bottom");
    assert_eq!((low.rect.h, low.go), (180., DropMove::To(Side::Bottom, usize::MAX)));
    // Its own place is no move at all.
    assert_eq!(layout.spot(Browse, &f, &[], 100., 830.), None);
}

#[test]
fn a_button_dragged_among_the_buttons_takes_its_place_there() {
    let layout = Layout::default();
    let f = frame(&layout);
    let places = strip_places(&layout, &f);
    // The buttons of the right side are 100 high here, one under the other from 42 on.
    let spot = |panel, x, y| layout.spot(panel, &f, &places, x, y);
    assert_eq!(
        spot(Versions, 1460., 50.).map(|d| d.go),
        Some(DropMove::To(Side::Right, 0))
    );
    assert_eq!(
        spot(Browse, 1460., 280.).map(|d| d.go),
        Some(DropMove::To(Side::Right, 1))
    );
    assert_eq!(spot(Browse, 1460., 60.), None, "where it already is");
    // Below the drawings it goes among the buttons of the status bar, before or behind the three tables.
    assert_eq!(
        spot(Props, 20., 860.).map(|d| d.go),
        Some(DropMove::To(Side::Bottom, 0))
    );
    assert_eq!(
        spot(Props, 600., 860.).map(|d| d.go),
        Some(DropMove::To(Side::Bottom, 1))
    );
    // Closed or open, it can go to a side that has nothing yet.
    assert_eq!(
        spot(Simulation, 30., 400.).map(|d| d.go),
        Some(DropMove::To(Side::Left, usize::MAX))
    );
}

#[test]
fn a_panel_keeps_open_or_closed_when_it_moves() {
    let mut layout = Layout::default();
    layout.move_to(Simulation, Side::Left, 0);
    layout.move_to(Props, Side::Bottom, 0);
    assert!(!layout.is_seen(Simulation) && layout.is_seen(Props));
    let f = frame(&layout);
    assert!(f.strips[0].w > 0. && f.panel(Props).is_some());
}

#[test]
fn a_button_of_a_side_put_away_opens_its_panel_alone() {
    let mut layout = built_in("Focus");
    layout.show(Simulation, true);
    assert_eq!(
        layout
            .fronts(Side::Right)
            .into_iter()
            .filter(|p| layout.is_seen(*p))
            .collect::<Vec<_>>(),
        [Simulation]
    );
    // A table that is asked for is the one that opens, whichever was there before.
    let mut layout = Layout {
        dock: Some(TableTab::Tracks),
        ..Layout::default()
    };
    layout.off[Side::Bottom as usize] = true;
    layout.show(Tables, true);
    assert_eq!(layout.dock, Some(TableTab::Tracks));
    // The shortcut brings back what was there.
    let mut layout = Layout::default();
    layout.off[1] = true;
    layout.off[1] = false;
    assert!(layout.is_seen(Browse) && layout.is_seen(Props));
}
