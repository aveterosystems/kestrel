use std::sync::Arc;

use ecad_model::{Board, NetId, Schematic};
use gpui::{Entity, Focusable, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};

use crate::{
    commands::COMMANDS,
    design::Design,
    drawings::{DrawingId, eye::Eye},
    editing::recovery::Recovery,
    layout::{Panel, Part, Side, TableTab},
    parts::places::Places,
    settings::Settings,
    workspace::{Workspace, selection::Selection, views::View},
};

/// Selects everything in a text box. Ctrl+A goes to its start on a Mac.
pub(crate) const ALL: &str = if cfg!(target_os = "macos") { "cmd-a" } else { "ctrl-a" };

/// A window for tests.
#[cfg(test)]
pub(crate) fn open(design: Design, cx: &mut gpui::TestAppContext) -> (Entity<Workspace>, &mut gpui::VisualTestContext) {
    cx.update(gpui_base::init);
    cx.add_window_view(|window, cx| {
        let mut w = Workspace::new(design, (Settings::default(), None), true, window, cx);
        // So that no test writes to the settings of whoever runs it, or to the copies of their boards.
        w.settings_file.path = None;
        w.editing.recovery = Recovery::new(None);
        w.parts.places = Places::nowhere();
        w
    })
}

/// A board of nothing, a schematic with no board and a full design must all be shown.
#[gpui::test]
fn every_command_draws_with_any_design(cx: &mut TestAppContext) {
    let full = crate::example::design();
    let only_sheets = Design::new(Board::default(), full.schematic.clone());
    let only_board = Design::new(full.board.clone(), Schematic::default());
    let nothing = Design::new(Board::default(), Schematic::default());
    let (view, cx) = open(nothing, cx);
    for (n, d) in [None, Some(only_sheets), Some(only_board), Some(full)]
        .into_iter()
        .enumerate()
    {
        if let Some(d) = d {
            view.update(cx, |this, cx| this.set_design(d, None, cx));
        }
        for wide in [900., 1480.] {
            cx.simulate_resize(size(px(wide), px(560.)));
            for start in ["vsch", "vsplit", "vboard", "simdrop"] {
                // With everything selected, deleting would leave the rest nothing to draw. The test's system cannot show
                // a file, such as a report that whoever runs it has, and no test asks GitHub anything.
                let left_out = ["quit", "open", "csv", "all", "onlayer", "report", "newrelease"];
                // The loops, decoupling and emissions of a whole board take half a minute each time. Small boards are tried in their
                // own tests.
                let is_quick = |id: &str| !["simloops", "simdecoupling", "simemissions"].contains(&id) || n < 2;
                for c in COMMANDS.iter().filter(|c| !left_out.contains(&c.id) && is_quick(c.id)) {
                    view.update_in(cx, |this, window, cx| {
                        this.run(start, window, cx);
                        this.run(c.id, window, cx);
                    });
                    cx.run_until_parked();
                }
            }
        }
        if n == 3 {
            for pick in [
                Selection::Net(NetId(1)),
                Selection::Tracks(vec![0, 1]),
                Selection::Vias(vec![0]),
                Selection::Parts(vec![0]),
                Selection::Parts(vec![0, 1]),
            ] {
                view.update(cx, |this, cx| this.select(pick, false, cx));
                cx.run_until_parked();
            }
        }
    }
}

#[gpui::test]
fn without_a_project_there_is_only_the_start(cx: &mut TestAppContext) {
    let (view, cx) = open(Design::nothing(), cx);
    // The smallest window, and more files than fit.
    cx.simulate_resize(size(px(900.), px(560.)));
    view.update(cx, |this, cx| {
        this.settings.recent = (0..10).map(|i| format!("/gone/{i}.kicad_pro").into()).collect();
        this.settings.layout.dock = Some(TableTab::Nets);
        cx.notify();
    });
    cx.run_until_parked();
    view.update(cx, |this, _| {
        assert!(this.has_nothing_open() && this.frame.panels.is_empty())
    });
    // Nothing around it stands there without a use.
    assert!(cx.debug_bounds("find").is_some() && cx.debug_bounds("views").is_none());
    // None of them is there any more, so all they offer is to go.
    assert!(cx.debug_bounds("open last").is_none() && cx.debug_bounds("recent 1").is_none());
    let remove = cx.debug_bounds("remove 1").expect("the first row fits");
    assert!(remove.bottom() < px(560.), "{remove:?}");
    cx.simulate_click(remove.center(), Modifiers::default());
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        let left: Vec<_> = this.settings.recent.iter().map(|path| path.to_string_lossy()).collect();
        assert_eq!(
            (left.len(), &*left[0], &*left[1]),
            (9, "/gone/0.kicad_pro", "/gone/2.kicad_pro")
        );
        assert!(this.has_nothing_open());
        this.set_design(crate::example::design(), None, cx);
    });
    cx.run_until_parked();
    view.update(cx, |this, _| {
        assert!(!this.has_nothing_open() && !this.frame.panels.is_empty())
    });
}

#[gpui::test]
fn no_menu_is_cut_off(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    let fits = |cx: &mut VisualTestContext, wide: f32| {
        cx.simulate_resize(size(px(wide), px(560.)));
        cx.run_until_parked();
        let help = cx.debug_bounds("menu Help").expect("the last menu");
        let views = cx.debug_bounds("views").expect("the views");
        let find = cx.debug_bounds("find").expect("the search");
        assert!(help.right() <= views.left(), "{wide}: {help:?}, {views:?}");
        assert!(
            views.right() <= find.left() && find.right() <= px(wide),
            "{wide}: {views:?}, {find:?}"
        );
    };
    for wide in [1000., 1099., 1101., 1199., 1201., 1439., 1441., 1700.] {
        fits(cx, wide);
    }
    for editor in ["newfp", "newsym"] {
        view.update_in(cx, |this, window, cx| this.run(editor, window, cx));
        cx.run_until_parked();
    }
    assert!(cx.debug_bounds("Footprint").is_some() && cx.debug_bounds("Symbol").is_some());
    // The letters of tests are wider than the real ones, with which this fits from 1000.
    for wide in [1099., 1199., 1201., 1439., 1441., 1700.] {
        fits(cx, wide);
    }
}

#[gpui::test]
fn a_header_dragged_across_moves_its_panel(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    let at = |x: f32, y: f32| point(px(x), px(y));
    let left = MouseButton::Left;
    cx.simulate_mouse_down(at(60., 59.), left, Modifiers::default());
    cx.simulate_mouse_move(at(700., 300.), left, Modifiers::default());
    cx.simulate_mouse_move(at(1300., 500.), left, Modifiers::default());
    cx.simulate_mouse_up(at(1300., 500.), left, Modifiers::default());
    view.update(cx, |this, _| {
        assert_eq!(this.settings.layout.side_of(Panel::Browse), Side::Right)
    });
}

#[gpui::test]
fn keys_go_to_commands_or_to_what_is_being_typed(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    cx.simulate_keystrokes("r m");
    view.update(cx, |this, _| assert_eq!(this.tool, "measure"));
    cx.simulate_keystrokes("escape");
    view.update(cx, |this, _| assert_eq!(this.tool, "select"));

    view.update_in(cx, |this, window, cx| {
        this.browser.searching = true;
        this.inputs.browse.update(cx, |i, cx| i.focus(window, cx));
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_input("pt");
    view.update(cx, |this, cx| {
        assert_eq!(this.tool, "select");
        assert_eq!(this.inputs.browse.read(cx).value().as_ref(), "pt");
    });
}

#[gpui::test]
fn a_click_on_a_button_leaves_the_keyboard_to_the_drawing(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    // The buttons below a drawing are there once it has its place.
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.simulate_resize(size(px(1480.), px(872.)));
    let click = |cx: &mut VisualTestContext, name: &'static str| {
        let at = cx.debug_bounds(name).expect(name).center();
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
    };
    let keyboard_moved = |cx: &mut VisualTestContext| {
        view.update_in(cx, |this, window, _| {
            let places = [&this.focus, &this.panes_focus[0], &this.panes_focus[1]];
            !places.iter().any(|f| f.is_focused(window))
        })
    };
    for name in ["Schematic", "Board", "Only", "3D", "2D"] {
        click(cx, name);
        assert!(!keyboard_moved(cx), "{name} took the keyboard");
    }
    let middle =
        |cx: &mut VisualTestContext| view.read_with(cx, |this, cx| this.eye_of(DrawingId::Board, cx).map(Eye::middle));
    let before = middle(cx);
    cx.simulate_keystrokes("right");
    assert_ne!(middle(cx), before);

    // A text box does let go, so that what was typed counts.
    view.update_in(cx, |this, window, cx| {
        this.browser.searching = true;
        this.inputs.browse.update(cx, |i, cx| i.focus(window, cx));
        cx.notify();
    });
    cx.run_until_parked();
    click(cx, "Only");
    assert!(keyboard_moved(cx));
    let typing = view.update_in(cx, |this, window, cx| {
        this.inputs.browse.read(cx).focus_handle(cx).is_focused(window)
    });
    assert!(!typing);
}

/// The example with every track taken off one of its nets, and that net.
fn example_with_work_left() -> (Design, NetId) {
    let full = crate::example::design();
    let net = full.board.net("USB.D+").expect("the example has it");
    let mut board = full.board.clone();
    Arc::make_mut(&mut board.tracks).retain(|track| track.net != net);
    (Design::new(board, full.schematic), net)
}

#[gpui::test]
fn what_is_to_route_arrives_and_can_be_listed(cx: &mut TestAppContext) {
    let (design, net) = example_with_work_left();
    let (view, cx) = open(design, cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        let connections = this.connections.clone().expect("it is worked out by now");
        assert!(connections.missing_on(net) > 0);
        assert_eq!(connections.length_of(net).tracks, 0);
        this.run("toroute", window, cx);
    });
    cx.run_until_parked();
    view.update(cx, |this, _| {
        assert_eq!(this.settings.layout.dock, Some(TableTab::Nets));
        let listed: Vec<_> = this
            .tables
            .rows
            .iter()
            .map(|&i| this.design.facts.net_list[i as usize])
            .collect();
        assert!(listed.contains(&net));
        assert_eq!(listed.len(), this.connections.as_ref().unwrap().open_nets());
    });
}

#[gpui::test]
fn one_drawing_is_shown_until_both_are_asked_for(cx: &mut TestAppContext) {
    let full = crate::example::design();
    let only_sheets = Design::new(Board::default(), full.schematic.clone());
    let nothing = Design::new(Board::default(), Schematic::default());
    for (design, first) in [
        (nothing, View::Board),
        (only_sheets, View::Schematic),
        (full, View::Board),
    ] {
        let (view, cx) = open(design, cx);
        view.read_with(cx, |this, _| assert_eq!(this.view, first));
    }
    let (view, cx) = open(crate::example::design(), cx);
    view.update(cx, |this, cx| {
        // A sheet chosen in a list takes the place of the board.
        this.show_sheet(0, cx);
        assert_eq!(this.view, View::Schematic);
        // Whoever shows both keeps both, and the board in 3D makes room for the sheet.
        this.set_view(View::Split, cx);
        this.settings.layout.twin = true;
        this.show_sheet(0, cx);
        assert_eq!(this.view, View::Split);
        assert!(!this.settings.layout.twin);
    });
}

#[gpui::test]
fn figures_are_never_those_of_another_design(cx: &mut TestAppContext) {
    let (cut, net) = example_with_work_left();
    let (view, cx) = open(crate::example::design(), cx);
    cx.run_until_parked();
    let whole = view.read_with(cx, |this, _| this.connections.as_ref().unwrap().missing);
    // One is opened while another is still being worked out, after any number of steps.
    for steps in 0..12 {
        view.update(cx, |this, cx| {
            this.set_design(cut.clone(), None, cx);
            assert!(this.connections.is_none());
        });
        for _ in 0..steps {
            cx.executor().tick();
        }
        view.update(cx, |this, cx| {
            this.set_design(crate::example::design(), None, cx);
            assert!(this.connections.is_none());
        });
        let mut found = None;
        while cx.executor().tick() {
            found = view.read_with(cx, |this, _| this.connections.as_ref().map(|c| c.missing));
            assert!(found.is_none_or(|missing| missing == whole));
        }
        assert_eq!(found, Some(whole));
    }
    view.update(cx, |this, cx| this.set_design(cut, None, cx));
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        let connections = this.connections.as_ref().unwrap();
        assert!(connections.missing > whole && connections.missing_on(net) > 0);
    });
}

#[gpui::test]
fn the_bottom_goes_away_and_comes_back_with_the_same_table(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    // With nothing there before, it holds what was found on the drawing that is worked on.
    for (command, seen, tab) in [
        ("sidebottom", true, TableTab::Drc),
        ("sidebottom", false, TableTab::Drc),
        ("tracks", true, TableTab::Tracks),
        ("sidebottom", false, TableTab::Tracks),
        ("sidebottom", true, TableTab::Tracks),
    ] {
        view.update_in(cx, |this, window, cx| {
            this.run(command, window, cx);
            let layout = &this.settings.layout;
            assert_eq!((layout.is_seen(Panel::Tables), layout.dock), (seen, Some(tab)));
        });
    }
}

#[gpui::test]
fn the_checks_that_open_are_those_of_the_drawing_that_is_worked_on(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    for (drawing, tab) in [("vsch", TableTab::Erc), ("vboard", TableTab::Drc)] {
        view.update_in(cx, |this, window, cx| {
            this.run(drawing, window, cx);
            this.run("panel-tables", window, cx);
            assert_eq!(this.settings.layout.dock, Some(tab));
            this.run("panel-tables", window, cx);
            assert_eq!(this.settings.layout.dock, None);
        });
    }
}

/// Runs these one after the other, and says whether the nets and parts and a table are then on show, and the grid at the foot.
fn after(
    view: &Entity<Workspace>,
    commands: [&'static str; 2],
    cx: &mut gpui::VisualTestContext,
) -> (bool, bool, bool) {
    view.update_in(cx, |this, window, cx| {
        for command in commands.into_iter().filter(|command| !command.is_empty()) {
            this.run(command, window, cx);
        }
        let layout = &this.settings.layout;
        (
            layout.is_seen(Panel::Browse),
            layout.is_seen(Panel::Tables),
            layout.has(Part::Foot, "grid"),
        )
    })
}

#[gpui::test]
fn each_view_keeps_a_layout_of_its_own_when_asked_to(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    // One for all until asked.
    assert_eq!(after(&view, ["vsch", "tracks"], cx), (true, true, true));
    assert_eq!(after(&view, ["vboard", ""], cx), (true, true, true));
    view.update(cx, |this, cx| this.arrange_views_apart(true, cx));
    // The first time a view is opened it begins with the layout that was there.
    assert_eq!(after(&view, ["vsch", "panel-tables"], cx), (true, false, true));
    assert_eq!(after(&view, ["vboard", "panel-browse"], cx), (false, true, true));
    assert_eq!(after(&view, ["vsch", ""], cx), (true, false, true));
    // What is left out is left out everywhere.
    view.update(cx, |this, cx| {
        this.settings.layout.leave_out(Part::Foot, "grid", true);
        this.save_settings_soon(cx);
        let kept = serde_json::to_value(&this.settings).expect("plain data");
        assert_eq!(Settings::read(&kept), this.settings);
    });
    assert_eq!(after(&view, ["vboard", ""], cx), (false, true, false));
    view.update(cx, |this, cx| this.arrange_views_apart(false, cx));
    assert_eq!(after(&view, ["vsch", ""], cx), (false, true, false));
}

#[gpui::test]
fn what_is_left_out_is_not_drawn(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    cx.run_until_parked();
    assert!(cx.debug_bounds("Routing").is_some());
    view.update(cx, |this, cx| {
        this.settings.layout.leave_out(Part::Properties, "Routing", true);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("Routing").is_none() && cx.debug_bounds("Copper by layer").is_some());
}

/// A right click on a section's title folds it or hides it.
#[gpui::test]
fn a_section_is_hidden_from_its_title(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    cx.run_until_parked();
    let title = cx.debug_bounds("Routing").unwrap().center();
    cx.simulate_mouse_down(title, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(title, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        let Some(crate::overlays::OverlayContent::Menu(list, _)) = this.overlay.as_ref().map(|o| &o.what) else {
            panic!("no menu");
        };
        // Fold, Hide, a gap and Customise.
        assert_eq!(list.len(), 4);
        this.close_overlay(window, cx);
        this.fold_section("Routing", cx);
        assert!(this.settings.layout.is_section_shut("Routing"));
    });
}
