use ecad_model::{Board, NetId, Schematic};
use gpui::{Entity, Modifiers, MouseButton, TestAppContext, point, px, size};

use crate::{
    commands::COMMANDS,
    design::Design,
    layout::{Panel, Side},
    settings::Settings,
    workspace::{Workspace, selection::Selection},
};

/// A window for tests.
#[cfg(test)]
pub(crate) fn open(design: Design, cx: &mut gpui::TestAppContext) -> (Entity<Workspace>, &mut gpui::VisualTestContext) {
    cx.update(gpui_base::init);
    cx.add_window_view(|window, cx| {
        let mut w = Workspace::new(design, (Settings::default(), None), true, window, cx);
        // So that no test writes to the settings of whoever runs it.
        w.settings_file.path = None;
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
                for c in COMMANDS.iter().filter(|c| !["quit", "open", "csv"].contains(&c.id)) {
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
        assert_eq!(this.settings.layout.side_of(Panel::Layers), Side::Right)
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
        this.inputs.browse.update(cx, |i, cx| i.focus(window, cx))
    });
    cx.simulate_input("pt");
    view.update(cx, |this, cx| {
        assert_eq!(this.tool, "select");
        assert_eq!(this.inputs.browse.read(cx).value().as_ref(), "pt");
    });
}
