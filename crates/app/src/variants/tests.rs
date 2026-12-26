//! Variants in the window, on a project of one resistor with a variant in its project file.

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

use ecad_model::{PartVariant, variant_of};
use gpui::{Entity, TestAppContext, VisualTestContext, px, size};

use crate::{
    design::open::open_design,
    workspace::{Selection, Workspace, tests::open},
};

const BOARD: &str = r#"(kicad_pcb (version 20260206) (generator "pcbnew")
    (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
    (gr_rect (start 0 0) (end 40 30) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts") (uuid "e"))
    (footprint "L:R_1" (layer "F.Cu") (uuid "f1") (at 10 10) (path "/R1") (attr smd)
        (property "Reference" "R1" (at 0 -1 0) (layer "F.SilkS") (uuid "a"))
        (property "Value" "10k" (at 0 1 0) (layer "F.SilkS") (uuid "b"))
        (pad "1" smd rect (at -1 0) (size 1 1) (layers "F.Cu" "F.Mask") (uuid "c"))
        (pad "2" smd rect (at 1 0) (size 1 1) (layers "F.Cu" "F.Mask") (uuid "d"))))"#;

const SHEET: &str = r#"(kicad_sch (version 20250114) (generator "eeschema") (uuid "top") (paper "A4") (lib_symbols
    (symbol "R" (property "Reference" "R") (symbol "R_1_1"
        (pin passive line (at -2.54 0 0) (length 1.27) (name "~") (number "1"))
        (pin passive line (at 2.54 0 180) (length 1.27) (name "~") (number "2")))))
    (symbol (lib_id "R") (at 50.8 50.8 0) (unit 1) (on_board yes) (in_bom yes) (uuid "R1")
        (property "Reference" "R1" (at 50.8 50.8 0)) (property "Value" "10k" (at 50.8 50.8 0))
        (property "Footprint" "L:R_1" (at 0 0 0))
        (instances (project "t" (path "/top" (reference "R1") (unit 1))))))"#;

const PROJECT: &str = r#"{"schematic": {"variants": [{"name": "Cheap"}]}}"#;

/// A project in a folder of its own, which goes away with the test.
struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("ecad-variants-{}-{number}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for (name, text) in [("t.kicad_pro", PROJECT), ("t.kicad_sch", SHEET), ("t.kicad_pcb", BOARD)] {
            fs::write(folder.join(name), text).unwrap();
        }
        Self(folder)
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap()
    }

    fn window<'a>(&self, cx: &'a mut TestAppContext) -> (Entity<Workspace>, &'a mut VisualTestContext) {
        let file = self.0.join("t.kicad_pcb");
        let (view, cx) = open(open_design(&file).unwrap(), cx);
        cx.update(|_, cx| cx.set_reduce_motion(true));
        cx.simulate_resize(size(px(1480.), px(872.)));
        view.update(cx, |this, _| this.file = Some(file));
        cx.run_until_parked();
        (view, cx)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// How R1 differs in `variant` on the board and on its symbol.
fn r1_in(
    view: &Entity<Workspace>,
    cx: &VisualTestContext,
    variant: &str,
) -> (Option<PartVariant>, Option<PartVariant>) {
    view.read_with(cx, |this, _| {
        let board = this
            .design
            .board
            .variants
            .parts
            .get("f1")
            .and_then(|all| variant_of(all, variant))
            .cloned();
        let symbol = &this.design.schematic.sheets[0].symbols[0];
        let sheet = variant_of(&symbol.instances[0].variants, variant).cloned();
        (board, sheet)
    })
}

fn choose(view: &Entity<Workspace>, cx: &mut VisualTestContext, variant: &str) {
    view.update(cx, |this, cx| this.choose_variant(Some(variant.into()), cx));
    cx.run_until_parked();
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

#[gpui::test]
fn the_list_comes_from_the_project_and_choosing_draws_it(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    view.read_with(cx, |this, _| {
        let names: Vec<_> = this
            .design
            .board
            .variants
            .list
            .iter()
            .map(|v| v.name.to_string())
            .collect();
        assert_eq!(names, ["Cheap"]);
        // As drawn, the variant, a line between, and a new one.
        assert_eq!(this.variant_lines().len(), 4);
        assert_eq!(this.design.variant(), None);
    });
    choose(&view, cx, "Cheap");
    view.read_with(cx, |this, _| {
        assert_eq!(this.design.variant(), Some("Cheap"));
        assert_eq!(this.sheet_style().variant.as_deref(), Some("Cheap"));
    });
}

#[gpui::test]
fn a_part_left_out_is_one_step_on_both_halves(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    choose(&view, cx, "Cheap");
    view.update(cx, |this, cx| this.fit_in_variant(0, false, cx));
    cx.run_until_parked();
    let (board, sheet) = r1_in(&view, cx, "Cheap");
    assert_eq!(board.and_then(|b| b.do_not_fit), Some(true));
    assert_eq!(sheet.and_then(|s| s.do_not_fit), Some(true));
    view.read_with(cx, |this, _| {
        assert!(!this.in_variant(0).unwrap().fitted);
        assert!(this.design.fitted(&this.design.board).footprints[0].flags.do_not_fit);
    });
    press(cx, "ctrl-z");
    assert_eq!(r1_in(&view, cx, "Cheap"), (None, None));
    press(cx, "ctrl-shift-z");
    let (board, sheet) = r1_in(&view, cx, "Cheap");
    assert!(board.is_some() && sheet.is_some(), "redo took only one half back");
}

#[gpui::test]
fn a_value_as_drawn_takes_the_other_away(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    choose(&view, cx, "Cheap");
    view.update(cx, |this, cx| this.value_in_variant(0, "22k", cx));
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert_eq!(&*this.in_variant(0).unwrap().value, "22k"));
    view.update(cx, |this, cx| this.value_in_variant(0, "10k", cx));
    cx.run_until_parked();
    assert_eq!(r1_in(&view, cx, "Cheap"), (None, None));
}

#[gpui::test]
fn a_variant_renamed_and_deleted_goes_from_both_halves(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    choose(&view, cx, "Cheap");
    view.update(cx, |this, cx| this.fit_in_variant(0, false, cx));
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        assert_eq!(this.why_not_named("Cheap", ""), Some("A variant needs a name."));
        this.rename_variant("Cheap".into(), Some("Low cost".into()), cx);
    });
    cx.run_until_parked();
    let (board, sheet) = r1_in(&view, cx, "Low cost");
    assert!(board.is_some() && sheet.is_some());
    view.read_with(cx, |this, _| assert_eq!(this.design.variant(), Some("Low cost")));
    view.update(cx, |this, cx| this.rename_variant("Low cost".into(), None, cx));
    cx.run_until_parked();
    assert_eq!(r1_in(&view, cx, "Low cost"), (None, None));
    view.read_with(cx, |this, _| {
        assert!(this.design.board.variants.list.is_empty());
        assert_eq!(this.design.variant(), None);
    });
    press(cx, "ctrl-z");
    let (board, sheet) = r1_in(&view, cx, "Low cost");
    assert!(board.is_some() && sheet.is_some(), "undo took only one half back");
}

#[gpui::test]
fn a_new_variant_undone_on_the_board_leaves_the_schematic(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    choose(&view, cx, "Cheap");
    view.update(cx, |this, cx| this.fit_in_variant(0, false, cx));
    cx.run_until_parked();
    view.update(cx, |this, cx| this.new_variant(cx));
    cx.run_until_parked();
    press(cx, "ctrl-z");
    view.read_with(cx, |this, _| assert_eq!(this.design.board.variants.list.len(), 1));
    // The part left out before is a step of its own, on both halves.
    let (board, sheet) = r1_in(&view, cx, "Cheap");
    assert!(board.is_some() && sheet.is_some());
}

#[gpui::test]
fn saving_writes_what_kicad_reads(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    view.update(cx, |this, cx| this.new_variant(cx));
    cx.run_until_parked();
    view.update(cx, |this, cx| this.fit_in_variant(0, false, cx));
    cx.run_until_parked();
    press(cx, "ctrl-s");
    let listed = project.read("t.kicad_pro");
    assert!(listed.contains("\"Variant 1\""), "{listed}");
    assert!(
        !listed.contains("\"description\": \"\""),
        "an empty description was written: {listed}"
    );
    let board = project.read("t.kicad_pcb");
    assert!(
        board.contains("(name \"Variant 1\")") && board.contains("(dnp yes)"),
        "{board}"
    );
    assert!(project.read("t.kicad_sch").contains("(dnp yes)"));
}

#[gpui::test]
fn of_two_parts_with_one_reference_only_the_chosen_one_changes(cx: &mut TestAppContext) {
    let project = Project::new();
    let second = r#"(footprint "L:R_1" (layer "F.Cu") (uuid "f2") (at 20 10) (path "/R1") (attr smd)
        (property "Reference" "R1" (at 0 -1 0) (layer "F.SilkS") (uuid "g"))
        (property "Value" "10k" (at 0 1 0) (layer "F.SilkS") (uuid "h")))"#;
    let board = BOARD.replacen("(footprint", &format!("{second}\n    (footprint"), 1);
    fs::write(project.0.join("t.kicad_pcb"), board).unwrap();
    let (view, cx) = project.window(cx);
    choose(&view, cx, "Cheap");
    let f1 = view.read_with(cx, |this, _| {
        this.design
            .board
            .footprints
            .iter()
            .position(|f| &*f.uuid == "f1")
            .unwrap()
    });
    view.update(cx, |this, cx| {
        this.selection = Selection::Parts(vec![f1]);
        this.fit_in_variant(f1, false, cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        let parts = &this.design.board.variants.parts;
        assert!(parts.contains_key("f1") && !parts.contains_key("f2"), "{parts:?}");
        // The schematic caught up without taking the selection to the other part.
        assert_eq!(this.selection, Selection::Parts(vec![f1]));
    });
}
