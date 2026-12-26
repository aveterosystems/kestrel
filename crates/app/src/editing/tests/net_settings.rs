//! Settings of single nets, changed as a panel does it: one step, seen at once, and kept in KiCad's rule file and the
//! project's own.

use std::time::Duration;

use ecad_edit::Command;
use ecad_model::{NetId, NetRouting, PadJoin};
use ecad_rules::{Constraint, NetRange, NetRules, Origin, Rules};

use super::{
    refilling::{copper, with_area},
    *,
};
use crate::design::project_file::beside;

const RULES: &str = "(version 1)\n\n# The house rules.\n(rule all (constraint track_width (min 0.2mm)))\n";

fn rules_of(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Rules {
    view.read_with(cx, |this, _| {
        let settings = this.design.demands.board.clone().unwrap();
        Rules::new(&this.design.board, &settings, crate::checks::strokes_of)
    })
}

/// The net of the area.
fn net(view: &Entity<Workspace>, cx: &VisualTestContext) -> NetId {
    view.read_with(cx, |this, _| this.design.board.zones[0].net)
}

fn set(view: &Entity<Workspace>, cx: &mut VisualTestContext, change: impl FnOnce(&mut NetRules)) {
    let (net, rules) = (net(view, cx), rules_of(view, cx));
    let mut settings = rules.net_rules(net);
    change(&mut settings);
    let done = rules.change_nets(&[(net, settings)]).unwrap();
    view.update(cx, |this, cx| this.edit(&Command::NetRules(done), cx));
    cx.run_until_parked();
}

fn wide() -> NetRange {
    NetRange {
        min: Some(mm(0.3)),
        ..NetRange::default()
    }
}

#[gpui::test]
fn a_setting_is_one_step_that_fills_areas_again_and_is_saved(cx: &mut TestAppContext) {
    let file = with_area();
    let rules = file.0.join("small.kicad_dru");
    fs::write(&rules, RULES).unwrap();
    let (view, cx) = window(&file, cx);
    let before = copper(&view, cx);
    set(&view, cx, |net| {
        (net.join, net.track_width) = (Some(PadJoin::None), wide());
        net.routing.priority = 7;
    });
    let after = copper(&view, cx);
    assert!(after != before, "pads no longer join the area");
    assert_eq!(view.read_with(cx, |this, _| this.editing.history.depth()), 1);
    run(&view, cx, "undo");
    assert_eq!(copper(&view, cx), before);
    run(&view, cx, "redo");
    assert_eq!(copper(&view, cx), after);
    assert_eq!(
        fs::read_to_string(&rules).unwrap(),
        RULES,
        "nothing is written before it is saved"
    );
    run(&view, cx, "save");
    let text = fs::read_to_string(&rules).unwrap();
    assert!(
        text.starts_with(RULES.trim_end()) && text.contains("(constraint zone_connection none)"),
        "{text}"
    );
    assert_eq!(fs::read_to_string(file.0.join("small.kicad_dru-bak")).unwrap(), RULES);
    assert!(
        fs::read_to_string(beside(&file.path()))
            .unwrap()
            .contains("\"priority\": 7")
    );

    let again = open_design(&file.path()).unwrap();
    let net = net(&view, cx);
    let rules = Rules::new(
        &again.board,
        &again.demands.board.clone().unwrap(),
        crate::checks::strokes_of,
    );
    assert_eq!(rules.net_rules(net).track_width, wide());
    assert_eq!(rules.net_rules(net).routing.priority, 7);
    assert_eq!(
        rules.in_force(net, Constraint::TrackWidth, None).min,
        Some((mm(0.3), Origin::Net))
    );
    // Back to how it was, and saved once more.
    run(&view, cx, "undo");
    run(&view, cx, "save");
    assert_eq!(fs::read_to_string(file.0.join("small.kicad_dru")).unwrap(), RULES);
}

#[gpui::test]
fn a_project_without_rules_gets_a_file_only_for_a_rule(cx: &mut TestAppContext) {
    let file = with_area();
    let rules = file.0.join("small.kicad_dru");
    let (view, cx) = window(&file, cx);
    set(&view, cx, |net| net.routing.keeps_loops = true);
    run(&view, cx, "save");
    assert!(!rules.exists() && beside(&file.path()).exists());
    set(&view, cx, |net| net.track_width = wide());
    run(&view, cx, "save");
    assert!(rules.exists());
    run(&view, cx, "undo");
    run(&view, cx, "save");
    assert_eq!(fs::read_to_string(&rules).unwrap(), "(version 1)\n");
    // Rules that are made elsewhere after that are not ours to ask about.
    fs::write(&rules, RULES).unwrap();
    set(&view, cx, |net| net.routing.priority = 1);
    run(&view, cx, "save");
    assert!(!cx.has_pending_prompt());
    assert_eq!(fs::read_to_string(&rules).unwrap(), RULES);
    run(&view, cx, "undo");
    run(&view, cx, "undo");
    view.read_with(cx, |this, _| {
        assert_eq!(*this.design.board.net_routing, Default::default())
    });
}

#[gpui::test]
fn rules_that_another_program_wrote_are_asked_about(cx: &mut TestAppContext) {
    let file = with_area();
    let rules = file.0.join("small.kicad_dru");
    fs::write(&rules, RULES).unwrap();
    let (view, cx) = window(&file, cx);
    let theirs = RULES.replace("0.2mm", "0.4mm");
    // As long as no rule was changed here there is nothing to ask.
    fs::write(&rules, &theirs).unwrap();
    set(&view, cx, |net| net.routing.priority = 1);
    run(&view, cx, "save");
    assert!(!cx.has_pending_prompt());
    set(&view, cx, |net| net.track_width = wide());
    let board = file.text();
    run(&view, cx, "save");
    assert_eq!(
        cx.pending_prompt().unwrap().0,
        "small.kicad_dru was changed by another program."
    );
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(
        (fs::read_to_string(&rules).unwrap(), file.text()),
        (theirs.clone(), board)
    );
    run(&view, cx, "save");
    cx.simulate_prompt_answer("Save anyway");
    cx.run_until_parked();
    assert!(fs::read_to_string(&rules).unwrap().contains("0.3mm"));
    assert_eq!(fs::read_to_string(file.0.join("small.kicad_dru-bak")).unwrap(), theirs);
}

#[gpui::test]
fn settings_that_were_not_saved_come_back_after_the_program_stopped(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, wcx) = window(&file, cx);
    set(&view, wcx, |net| {
        net.track_width = wide();
        net.routing = NetRouting {
            priority: 3,
            ..NetRouting::default()
        };
    });
    for _ in 0..2 {
        wcx.executor().advance_clock(Duration::from_secs(3));
        wcx.run_until_parked();
    }
    view.update_in(wcx, |_, window, _| window.remove_window());
    drop(view);
    wcx.run_until_parked();
    assert!(!file.0.join("small.kicad_dru").exists());

    let (view, cx) = open(crate::example::design(), wcx);
    view.update_in(cx, |this, window, cx| {
        this.editing.recovery = Recovery::new(Some(file.recovery()));
        this.open_file(file.path(), window, cx);
    });
    cx.run_until_parked();
    cx.simulate_prompt_answer("Restore");
    cx.run_until_parked();
    let (net, rules) = (net(&view, cx), rules_of(&view, cx));
    let settings = rules.net_rules(net);
    assert_eq!((settings.track_width, settings.routing.priority), (wide(), 3));
    run(&view, cx, "save");
    assert!(
        fs::read_to_string(file.0.join("small.kicad_dru"))
            .unwrap()
            .contains("0.3mm")
    );
}

#[gpui::test]
fn settings_stay_when_the_board_gets_other_layers(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    set(&view, cx, |net| {
        net.track_width = wide();
        net.routing.priority = 5;
    });
    let before = view.update(cx, |this, cx| {
        let checks = ecad_model::SignalChecks {
            crosstalk: true,
            ..Default::default()
        };
        this.edit(&Command::SignalChecks(checks), cx);
        this.edit(&Command::Stack(ecad_edit::StackEdit::Start), cx);
        let plan = ecad_edit::add_layers(&this.design.board, ecad_model::LayerId(0), true).unwrap();
        this.relayer(plan, "Add layers", cx);
        this.design.board.copper().count()
    });
    cx.run_until_parked();
    let (net, rules) = (net(&view, cx), rules_of(&view, cx));
    assert_eq!(rules.board().copper().count(), before + 2);
    let settings = rules.net_rules(net);
    assert_eq!((settings.track_width, settings.routing.priority), (wide(), 5));
    assert!(rules.board().signal_checks.crosstalk);
}
