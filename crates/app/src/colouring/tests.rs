use ecad_model::{LayerId, LayerKind, Side};
use ecad_render::{Ready, contrast, rgb};
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};

use super::Coloured;
use crate::{
    example,
    overlays::Popover,
    settings_window::SettingsPage,
    theme::BoardColour,
    workspace::{Workspace, tests::open},
};

fn opened(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (view, cx) = open(example::design(), cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.simulate_resize(size(px(1480.), px(1200.)));
    (view, cx)
}

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is shown"));
    cx.simulate_click(at.center(), Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn everything_on_the_board_has_a_colour_to_change_and_to_reset(cx: &mut TestAppContext) {
    let (view, cx) = opened(cx);
    view.update_in(cx, |this, window, cx| {
        this.open_settings(Some(SettingsPage::Appearance), window, cx);
    });
    cx.run_until_parked();
    let drawn = |this: &Workspace| this.flat_theme_now();
    let stock = view.update(cx, |this, _| drawn(this));
    // The small board of the tests has no layers for courtyards and the like.
    let shown = view.update(cx, |this, _| {
        BoardColour::ALL.map(|one| this.board_colour(one.0).map(|_| one))
    });
    assert!(shown[0].is_some() && shown.iter().flatten().count() >= 7, "{shown:?}");
    for (what, name) in shown.into_iter().flatten() {
        let button: &'static str = Box::leak(format!("board colour {name}").into_boxed_str());
        assert!(cx.debug_bounds(button).is_some(), "{name}");
        view.update(cx, |this, cx| {
            let before = this.board_colour(what);
            this.give_colour(&Coloured::Board(what), Some(0x123456), cx);
            assert_eq!(this.board_colour(what), Some(0x123456), "{name}");
            assert_ne!(drawn(this), stock, "{name}");
            this.give_colour(&Coloured::Board(what), None, cx);
            assert_eq!(this.board_colour(what), before, "{name}");
        });
    }
    view.update(cx, |this, _| assert_eq!(drawn(this), stock));
    click("board colour Vias", cx);
    view.update(cx, |this, _| {
        assert!(this.is_colouring(&Coloured::Board(BoardColour::Vias)))
    });
}

#[gpui::test]
fn marks_can_be_read_whatever_the_board_and_its_ground_are(cx: &mut TestAppContext) {
    let (view, cx) = opened(cx);
    view.update(cx, |this, cx| {
        for mode in [crate::theme::Mode::Dark, crate::theme::Mode::Light] {
            this.set_mode_of_window(mode, cx);
            for board in [0x000000, 0xffffff, 0x808080] {
                this.give_colour(&Coloured::Board(BoardColour::Board), Some(board), cx);
                for theme in [this.board_theme(), this.flat_theme_now()] {
                    let found = contrast(theme.ink, rgb(board));
                    assert!(found > 4., "{mode:?} {board:06x}: {found}");
                    let edge = BoardColour::Edge.of(&theme, &this.design.board, LayerId(0));
                    let found = contrast(edge.expect("it has an edge"), rgb(board));
                    assert!(found > 4., "{mode:?} edge on {board:06x}: {found}");
                }
            }
            this.restyle(cx, |looks| looks.reset_colours());
        }
        // A dark board in a light window has the marks of a dark one.
        this.restyle(cx, |looks| looks.start_from(2));
        assert_eq!(this.settings.looks.ready(), Ready::DarkBoard);
        let theme = this.flat_theme_now();
        assert!(contrast(theme.ink, theme.board) > 7.);
    });
}

#[gpui::test]
fn mask_and_printing_are_kept_in_the_board_and_undone(cx: &mut TestAppContext) {
    let (view, cx) = opened(cx);
    let of = |kind, side, cx: &mut VisualTestContext| {
        view.update(cx, |this, _| {
            this.cover_in_file(kind, side).map(|colour| colour.to_string())
        })
    };
    let mask = LayerKind::Mask;
    let was = of(mask, Side::Top, cx);
    view.update_in(cx, |this, window, cx| {
        this.run("d3", window, cx);
        this.open_popover(Popover::View, None, window, cx);
    });
    cx.run_until_parked();
    click("mask both Red", cx);
    assert_eq!(of(mask, Side::Top, cx).as_deref(), Some("Red"));
    assert_eq!(of(mask, Side::Bottom, cx).as_deref(), Some("Red"));
    click("coversapart", cx);
    assert!(cx.debug_bounds("silkscreen bottom Black").is_some());
    click("mask bottom Black", cx);
    assert_eq!(of(mask, Side::Bottom, cx).as_deref(), Some("Black"));
    assert_eq!(of(mask, Side::Top, cx).as_deref(), Some("Red"));
    // A drag through the picker is one step.
    view.update(cx, |this, cx| {
        for colour in [0x111111, 0x222222, 0xffe838] {
            this.give_colour(&Coloured::Cover(mask, Some(Side::Top)), Some(colour), cx);
        }
    });
    assert_eq!(of(mask, Side::Top, cx).as_deref(), Some("#FFE838D4"));
    view.update_in(cx, |this, window, cx| {
        for _ in 0..3 {
            this.run("undo", window, cx);
        }
    });
    assert_eq!(of(mask, Side::Top, cx), was);
}
