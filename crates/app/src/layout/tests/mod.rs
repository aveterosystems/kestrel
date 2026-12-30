//! How a layout is arranged. `moving` tests moving its panels about, and `saved` keeping it in the settings.

mod moving;
mod saved;

use serde_json::json;

use crate::layout::{
    BUILT_IN, DropMove, FOOT, Frame, Gap, Layout,
    Panel::{self, *},
    Panes, Part, Rect, Side, TableTab,
    arrange::STATUS,
    built_in,
};

const WIN: (f32, f32) = (1480., 872.);

fn frame(layout: &Layout) -> Frame {
    layout.arrange(WIN, Panes::Both)
}

/// Where the buttons at the edges could be: each 100 long and 4 apart.
fn strip_places(layout: &Layout, f: &Frame) -> Vec<(Panel, Rect)> {
    let mut all = vec![];
    for side in Side::ALL {
        for (i, button) in layout.buttons(side).into_iter().enumerate() {
            let along = 104. * i as f32;
            let place = match side {
                Side::Bottom => Rect::new(6. + along, 845., 100., 23.),
                _ => Rect::new(f.strips[side as usize].x, 42. + along, 26., 100.),
            };
            all.push((button.panel(), place));
        }
    }
    all
}

/// Two open panels on the left, for the tests of moving panels about.
fn two_on_the_left() -> Layout {
    Layout {
        zones: [vec![History, Browse], vec![Props, Simulation], vec![Tables]],
        tabs: [Simulation].into(),
        fold: [].into(),
        fold_simulating: [].into(),
        ..built_in("Two sides")
    }
}

/// A built-in layout as version 3 kept it, when a closed panel was nowhere and not a button at the edge. Before that
/// there was no Assistant panel either.
fn older(name: &str) -> Layout {
    let mut layout = built_in(name);
    let mut gone = vec![History, Versions, Assistant];
    if name == "Routing" {
        gone.push(Browse);
    }
    for panel in gone {
        layout.hidden.insert(panel);
        layout.fold.remove(&panel);
        layout.fold_simulating.remove(&panel);
    }
    layout
}

/// Every panel sits in exactly one place, whatever has been done to the layout.
fn check(layout: &Layout) {
    let mut all: Vec<Panel> = layout.zones.concat();
    all.sort();
    assert_eq!(all, Panel::ALL);
    for z in &layout.zones {
        assert!(z.first().is_none_or(|p| !layout.tabs.contains(p)), "{layout:?}");
    }
    let f = frame(layout);
    for (i, (p, _, a)) in f.panels.iter().enumerate() {
        assert!(a.w > 0. && a.h > 0. && a.right() <= WIN.0 && a.bottom() <= WIN.1 - STATUS + 0.01);
        for (q, _, b) in &f.panels[i + 1..] {
            let apart = a.right() <= b.x || b.right() <= a.x || a.bottom() <= b.y || b.bottom() <= a.y;
            assert!(apart, "{p:?} {a:?} covers {q:?} {b:?}");
        }
    }
}

#[test]
fn the_standard_layout_has_every_panel_on_the_right() {
    let f = frame(&Layout::default());
    // Two share the height, and the rest are closed to their buttons at the edge.
    assert_eq!(f.panel(Browse), Some(Rect::new(1172., 42., 270., 397.)));
    assert_eq!(f.panel(Props), Some(Rect::new(1172., 445., 270., 397.)));
    assert_eq!(f.panel(Simulation), None);
    assert_eq!(f.strips, [Rect::default(), Rect::new(1448., 42., 26., 800.)]);
    assert_eq!((f.stage.x, f.stage.right()), (6., 1166.));
}

#[test]
fn a_side_with_every_panel_closed_takes_no_more_than_its_buttons() {
    let mut layout = Layout::default();
    layout.close(Browse);
    layout.close(Props);
    let f = frame(&layout);
    assert!(f.panels.is_empty());
    assert_eq!((f.stage.x, f.stage.right()), (6., 1442.));
    // Nothing is open there, so there is nothing to pull wider.
    assert!(!f.gaps.iter().any(|(gap, _)| *gap == Gap::Side(Side::Right)));
    // One that opens gets the whole height.
    layout.show(History, true);
    assert_eq!(frame(&layout).panel(History).map(|r| r.h), Some(800.));
}

#[test]
fn two_sides_stand_inside_the_buttons_at_the_edges() {
    // At 1480 by 872, with both sides the same width. The two drawings share the middle panel, a line apart.
    let f = frame(&built_in("Two sides"));
    assert_eq!(f.panel(Browse), Some(Rect::new(38., 42., 270., 800.)));
    assert_eq!(f.panel(Props), Some(Rect::new(1172., 42., 270., 800.)));
    assert_eq!(
        f.panes,
        [Rect::new(314., 78., 425.5, 764.), Rect::new(740.5, 78., 425.5, 764.)]
    );
    assert_eq!(f.panel(Tables), None);
}

#[test]
fn each_drawing_gives_up_the_bottom_of_itself_for_its_strip() {
    let mut f = frame(&built_in("Two sides"));
    f.make_feet([true, true]);
    assert_eq!(
        f.feet,
        [
            Rect::new(314., 842. - FOOT, 425.5, FOOT),
            Rect::new(740.5, 842. - FOOT, 425.5, FOOT)
        ]
    );
    assert_eq!(f.panes[0], Rect::new(314., 78., 425.5, 764. - FOOT));
    // The line between them runs on down between the strips.
    let line = f.gaps.iter().find(|(g, _)| *g == Gap::Split).map(|(_, r)| r.bottom());
    assert_eq!(line, Some(842.));
}

#[test]
fn stacked_drawings_each_keep_their_strip_under_them_and_one_without_gives_nothing() {
    let mut f = Layout {
        stack: true,
        ..Layout::default()
    }
    .arrange(WIN, Panes::Both);
    let upper = f.panes[0];
    f.make_feet([false, true]);
    assert_eq!((f.panes[0], f.feet[0]), (upper, Rect::default()));
    assert_eq!(f.panes[1].bottom(), f.feet[1].y);
    assert_eq!(f.feet[1].bottom(), 842.);
}

#[test]
fn a_side_that_is_off_gives_its_room_to_the_drawings() {
    let f = frame(&built_in("Focus"));
    assert!(f.panels.is_empty());
    assert_eq!((f.stage.x, f.stage.right()), (6., 1442.));
}

#[test]
fn random_moves_never_lose_a_panel_or_overlap() {
    let mut seed = 7u32;
    let mut roll = |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as usize % n
    };
    let mut layout = Layout::default();
    for _ in 0..4000 {
        let p = Panel::ALL[roll(Panel::ALL.len())];
        match roll(9) {
            0 | 1 => layout.move_to(p, Side::ALL[roll(3)], roll(6)),
            2 | 3 => {
                let to = Panel::ALL[roll(Panel::ALL.len())];
                if to != p {
                    layout.join(p, to);
                }
            }
            4 => layout.take_out(p),
            5 => layout.nudge(p, roll(2) == 0),
            6 => layout.show(p, roll(3) > 0),
            7 => layout.close(p),
            _ => {
                let f = frame(&layout);
                let (x, y) = (roll(1480) as f32, roll(872) as f32);
                if let Some(d) = layout.spot(p, &f, &strip_places(&layout, &f), x, y) {
                    layout.apply(p, d.go);
                }
            }
        }
        check(&layout);
    }
}

#[test]
fn a_small_window_keeps_room_for_the_drawings() {
    let l = Layout {
        size: [460., 520., 900.],
        dock: Some(TableTab::Nets),
        ..Default::default()
    };
    let f = l.arrange((900., 560.), Panes::Both);
    assert!(f.stage.w >= 299. && f.panes[0].h >= 100., "{f:?}");
}
