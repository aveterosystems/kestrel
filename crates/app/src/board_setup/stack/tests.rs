//! The page of the layer stack, used as a designer would.

use std::sync::Arc;

use ecad_model::{LayerKind, StackKind};
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};

use crate::{
    board_setup::SetupPage,
    example,
    workspace::Workspace,
    workspace::tests::{ALL, open},
};

type Window<'a> = (Entity<Workspace>, &'a mut VisualTestContext);

fn page(cx: &mut TestAppContext) -> Window<'_> {
    let (view, cx) = open(example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    view.update_in(cx, |this, window, cx| {
        this.open_setup(Some(SetupPage::Stack), window, cx)
    });
    cx.run_until_parked();
    (view, cx)
}

fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is on show"));
    cx.simulate_click(at.center(), Modifiers::default());
    cx.run_until_parked();
}

fn type_in(cx: &mut VisualTestContext, name: &'static str, words: &str) {
    click(cx, name);
    cx.simulate_keystrokes(ALL);
    cx.simulate_input(words);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

fn thickness(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<i64> {
    let of = |this: &mut Workspace, _: &mut gpui::Context<Workspace>| {
        this.design.board.stackup.iter().map(|sheet| sheet.thickness).collect()
    };
    view.update(cx, of)
}

fn copper(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<usize> {
    view.update(cx, |this, _| {
        let stack = this.design.board.stackup.iter().enumerate();
        let copper = stack.filter(|(_, sheet)| matches!(sheet.kind, StackKind::Copper(_)));
        copper.map(|(i, _)| i).collect()
    })
}

#[gpui::test]
fn a_typed_thickness_goes_into_both_halves_and_comes_back(cx: &mut TestAppContext) {
    let (view, cx) = page(cx);
    let copper = copper(&view, cx);
    let (top, bottom) = (copper[0], *copper.last().expect("it has copper"));
    let before = thickness(&view, cx);
    let name = Box::leak(format!("Thickness({top})").into_boxed_str());
    type_in(cx, name, "70");
    let after = thickness(&view, cx);
    assert_eq!((after[top], after[bottom]), (70_000, 70_000));
    view.update_in(cx, |this, window, cx| {
        this.run("undo", window, cx);
        assert!(this.shows_setup(), "it stays open");
    });
    cx.run_until_parked();
    assert_eq!(thickness(&view, cx), before);
    view.update_in(cx, |this, window, cx| {
        this.run("undo", window, cx);
        assert!(
            this.shows_setup() && this.toast.is_some(),
            "there is no more to undo here"
        );
        this.run("redo", window, cx);
    });
    assert_eq!(thickness(&view, cx), after);
}

#[gpui::test]
fn what_cannot_be_is_refused_and_changes_nothing(cx: &mut TestAppContext) {
    let (view, cx) = page(cx);
    let top = copper(&view, cx)[0];
    let before = thickness(&view, cx);
    let name = Box::leak(format!("Thickness({top})").into_boxed_str());
    for wrong in ["0.9", "10001", "-5", "thin"] {
        type_in(cx, name, wrong);
        assert_eq!(thickness(&view, cx), before, "{wrong}");
        view.update(cx, |this, _| {
            assert!(this.stack_page.boxes.first_wrong().is_some(), "{wrong}")
        });
    }
    // Something better typed after that counts, however the box is left. Only a window in front is told that it was.
    cx.update(|window, _| window.activate_window());
    cx.simulate_keystrokes(ALL);
    cx.simulate_input("70");
    click(cx, "Ordered");
    assert_eq!(thickness(&view, cx)[top], 70_000);
    view.update(cx, |this, _| assert!(this.stack_page.boxes.first_wrong().is_none()));
}

#[gpui::test]
fn a_menu_leaves_the_window_open_and_changes_the_layer(cx: &mut TestAppContext) {
    let (view, cx) = page(cx);
    view.update_in(cx, |this, window, cx| {
        let list = vec![Some(crate::overlays::MenuLine::new("Plane", |this, _, cx| {
            let sheet = this
                .design
                .board
                .stackup
                .iter()
                .position(|s| matches!(s.kind, StackKind::Copper(_)));
            let to = ecad_edit::SheetSetting::Use(ecad_model::CopperUse::Power);
            this.set_sheet_to(sheet.expect("it has copper"), to, cx);
        }))];
        this.open_menu_at(list, 600., 300., window, cx);
        assert!(this.shows_setup(), "the menu is over it");
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("setup").is_some(), "and it is still drawn");
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    view.update(cx, |this, _| {
        let layer = this.design.facts.copper[0];
        let kind = this.design.board.layers[layer.0 as usize].kind;
        assert_eq!(kind, LayerKind::Copper(ecad_model::CopperUse::Power));
        assert!(this.shows_setup());
    });
    // Escape shuts a menu first, and then the window.
    view.update_in(cx, |this, window, cx| this.open_menu_at(vec![], 600., 300., window, cx));
    cx.simulate_keystrokes("escape");
    view.update(cx, |this, _| assert!(this.shows_setup()));
    cx.simulate_keystrokes("escape");
    view.update(cx, |this, _| assert!(!this.shows_setup()));
}

#[gpui::test]
fn a_board_without_a_stack_can_start_one(cx: &mut TestAppContext) {
    let mut design = example::design();
    design.board.stackup = Arc::default();
    let (view, cx) = open(design, cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    view.update_in(cx, |this, window, cx| {
        this.open_setup(Some(SetupPage::Stack), window, cx)
    });
    cx.run_until_parked();
    click(cx, "start stack");
    assert!(!thickness(&view, cx).is_empty());
}

#[gpui::test]
fn the_thickness_ordered_is_kept_with_the_setup(cx: &mut TestAppContext) {
    let (view, cx) = page(cx);
    type_in(cx, "Ordered", "0.8");
    view.update(cx, |this, _| {
        assert_eq!(this.simulation.setup.ordered_thickness, Some(800_000))
    });
    type_in(cx, "Ordered", "11");
    view.update(cx, |this, _| {
        assert_eq!(this.simulation.setup.ordered_thickness, Some(800_000))
    });
    type_in(cx, "Ordered", "");
    view.update(cx, |this, _| assert_eq!(this.simulation.setup.ordered_thickness, None));
}

#[gpui::test]
fn widths_follow_the_ohms_and_the_stack(cx: &mut TestAppContext) {
    let (view, cx) = page(cx);
    // The solver works on threads of its own.
    cx.executor().allow_parking();
    click(cx, "Impedance");
    let width = |cx: &mut VisualTestContext| {
        for _ in 0..200 {
            cx.executor().advance_clock(std::time::Duration::from_millis(150));
            cx.run_until_parked();
            let widths = view.update(cx, |this, _| {
                let widths = &this.stack_page.widths;
                let known = widths.known.as_ref().filter(|_| !widths.are_old());
                known.map(|known| known.as_ref().expect("the example has a whole stack")[0].1[0].clone())
            });
            if let Some(Ok((width, None))) = widths {
                return width;
            }
        }
        panic!("the widths are never known");
    };
    let at_50 = width(cx);
    type_in(cx, "Ohms(0)", "60");
    let at_60 = width(cx);
    assert!(at_60 < at_50, "a thinner track has more ohms: {at_60} and {at_50}");
    type_in(cx, "Ohms(0)", "9");
    view.update(cx, |this, _| {
        assert_eq!(this.simulation.setup.signals.profiles[0].ohms, 60.)
    });
    // Thicker insulation under it asks for a wider track.
    let under = copper(&view, cx)[0] + 1;
    view.update(cx, |this, cx| {
        this.set_sheet_to(under, ecad_edit::SheetSetting::Thickness(300_000), cx)
    });
    cx.run_until_parked();
    assert!(width(cx) > at_60);
}

#[test]
fn a_board_is_held_to_a_tenth_of_what_was_ordered() {
    let show = |v: i64| format!("{:.2} mm", v as f64 / 1e6);
    let say = |is| super::against_order(is, 1_600_000, show);
    assert_eq!(say(1_760_000), ("1.76 mm is within ±10 %".into(), true));
    assert_eq!(say(1_440_000), ("1.44 mm is within ±10 %".into(), true));
    assert_eq!(say(1_800_000), ("1.80 mm is 0.20 mm too thick".into(), false));
    assert_eq!(say(1_400_000), ("1.40 mm is 0.20 mm too thin".into(), false));
}

/// Names and the last column stay in sight in the smallest window, where the drawing gives way.
#[gpui::test]
fn a_small_window_shows_the_whole_table(cx: &mut TestAppContext) {
    let (view, cx) = page(cx);
    let core = view.update(cx, |this, _| {
        let stack = &this.design.board.stackup;
        stack
            .iter()
            .position(|sheet| sheet.kind == StackKind::Core)
            .expect("it has a core")
    });
    let last = Box::leak(format!("SpecFrequency({core})").into_boxed_str());
    let row = Box::leak(format!("sheet {core}").into_boxed_str());
    for (wide, first_column) in [(1480., 100.), (1212., 100.), (1211., 100.), (900., 60.)] {
        cx.simulate_resize(size(px(wide), px(560.)));
        cx.run_until_parked();
        let (row, last) = (cx.debug_bounds(row).unwrap(), cx.debug_bounds(last).unwrap());
        assert!(last.right() <= row.right(), "{wide}");
        // The system's own buttons are in the title bar. The window drops the last 8 pixels into place.
        let whole = cx.debug_bounds("setup").unwrap();
        assert!(
            whole.top() >= px(crate::layout::arrange::TITLE - 8.) && whole.bottom() <= px(560.),
            "{whole:?}"
        );
        // What the other columns take is the same for every row, so names and materials share what is left.
        assert!(row.size.width >= px(18. + 498. + 2. * first_column), "{wide}: {row:?}");
    }
}

#[gpui::test]
fn via_rules_are_chosen_typed_and_undone_on_their_tab(cx: &mut TestAppContext) {
    let (view, cx) = page(cx);
    let rules = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        view.update(cx, |this, _| (*this.design.board.via_rules).clone())
    };
    click(cx, "Via rules");
    click(cx, "in pad 2");
    type_in(cx, "AspectRatio(3)", "0.8:1");
    type_in(cx, "StackedMicrovias", "0");
    view.update(cx, |this, _| {
        assert!(this.stack_page.boxes.first_wrong().is_some(), "none at all is refused")
    });
    type_in(cx, "StackedMicrovias", "2");
    let after = rules(&view, cx);
    assert_eq!(after.in_pad, ecad_model::ViaInPad::Refused);
    assert_eq!(
        (after.kinds[3].aspect_ratio, after.stacked_microvias),
        (Some(0.8), Some(2))
    );
    for _ in 0..3 {
        view.update_in(cx, |this, window, cx| this.run("undo", window, cx));
    }
    cx.run_until_parked();
    assert_eq!(rules(&view, cx), ecad_model::ViaRules::default());
}

#[gpui::test]
fn the_frequency_and_model_of_a_laminate_are_set_on_its_row(cx: &mut TestAppContext) {
    let (view, cx) = page(cx);
    let laminates = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        view.update(cx, |this, _| {
            let stack = this.design.board.stackup.iter();
            let insulation = stack.filter(|s| matches!(s.kind, StackKind::Core | StackKind::Prepreg));
            insulation
                .map(|s| (s.spec_frequency, s.dielectric_model))
                .collect::<Vec<_>>()
        })
    };
    let first = view.update(cx, |this, _| {
        let mut stack = this.design.board.stackup.iter();
        stack
            .position(|s| matches!(s.kind, StackKind::Core | StackKind::Prepreg))
            .unwrap()
    });
    let before = laminates(&view, cx);
    let name = Box::leak(format!("SpecFrequency({first})").into_boxed_str());
    type_in(cx, name, "2000");
    assert_eq!(laminates(&view, cx), before, "2 THz is beyond the model");
    type_in(cx, name, "10");
    let wideband = ecad_edit::SheetSetting::DielectricModel(ecad_model::DielectricModel::DjordjevicSarkar);
    view.update(cx, |this, cx| this.set_sheet_to(first, wideband, cx));
    let after = laminates(&view, cx);
    let changed = (Some(1e10), ecad_model::DielectricModel::DjordjevicSarkar);
    assert_eq!((after[0], *after.last().unwrap()), (changed, changed), "both halves");
    view.update_in(cx, |this, window, cx| {
        this.run("undo", window, cx);
        this.run("undo", window, cx);
    });
    assert_eq!(laminates(&view, cx), before);
}
