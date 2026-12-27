//! Updating the board in the window, with real clicks and keys, on a project small enough to know by heart.
//!
//! - `making`: choosing among the changes, making them, and taking them back
//! - `watching`: the schematic is changed by another program

mod making;
mod watching;

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

use ecad_model::Board;
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};

use crate::{
    design::open::open_design,
    workspace::{Workspace, tests::open},
};

const FOOTPRINT: &str = r#"(footprint "R_1" (version 20260206) (generator "pcbnew") (layer "F.Cu")
    (property "Reference" "REF**" (at 0 -1 0) (layer "F.SilkS") (uuid "1") (effects (font (size 1 1))))
    (property "Value" "R_1" (at 0 1 0) (layer "F.Fab") (uuid "2") (effects (font (size 1 1)))) (attr smd)
    (pad "1" smd rect (at -1 0) (size 1 1) (layers "F.Cu" "F.Mask") (uuid "3"))
    (pad "2" smd rect (at 1 0) (size 1 1) (layers "F.Cu" "F.Mask") (uuid "4")))"#;

/// R1 as in the schematic but for its value, and R9 that no symbol stands for.
const BOARD: &str = r#"(kicad_pcb (version 20260206) (generator "pcbnew")
    (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (5 "F.SilkS" user) (35 "F.Fab" user)
        (25 "Edge.Cuts" user))
    (gr_rect (start 0 0) (end 40 30) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts") (uuid "e"))
    (footprint "L:R_1" (layer "F.Cu") (uuid "f1") (at 10 10) (path "/R1") (attr smd)
        (property "Reference" "R1" (at 0 -1 0) (layer "F.SilkS") (uuid "a"))
        (property "Value" "1k" (at 0 1 0) (layer "F.Fab") (uuid "b"))
        (pad "1" smd rect (at -1 0) (size 1 1) (layers "F.Cu" "F.Mask") (net "/A") (uuid "c"))
        (pad "2" smd rect (at 1 0) (size 1 1) (layers "F.Cu" "F.Mask") (net "/B") (uuid "d")))
    (footprint "L:R_1" (layer "F.Cu") (uuid "f9") (at 20 10) (attr smd)
        (property "Reference" "R9" (at 0 -1 0) (layer "F.SilkS") (uuid "g"))
        (property "Value" "9k" (at 0 1 0) (layer "F.Fab") (uuid "h"))))"#;

/// Resistors from A to B with their values, below each other.
pub(crate) fn sheet(parts: &[(&str, &str)]) -> String {
    let part = |(n, (reference, value)): (usize, &(&str, &str))| {
        let y = 50.8 + 10.16 * n as f64;
        format!(
            r#"(symbol (lib_id "R") (at 50.8 {y} 0) (unit 1) (on_board yes) (in_bom yes) (uuid "{reference}")
                (property "Reference" "{reference}" (at 50.8 {y} 0)) (property "Value" "{value}" (at 50.8 {y} 0))
                (property "Footprint" "L:R_1" (at 0 0 0))
                (instances (project "t" (path "/top" (reference "{reference}") (unit 1)))))
            (label "A" (at 48.26 {y} 0) (uuid "la{n}")) (label "B" (at 53.34 {y} 0) (uuid "lb{n}"))"#
        )
    };
    let parts: String = parts.iter().enumerate().map(part).collect();
    format!(
        r#"(kicad_sch (version 20250114) (generator "eeschema") (uuid "top") (paper "A4") (lib_symbols
            (symbol "R" (property "Reference" "R") (symbol "R_1_1"
                (pin passive line (at -2.54 0 0) (length 1.27) (name "~") (number "1"))
                (pin passive line (at 2.54 0 180) (length 1.27) (name "~") (number "2")))))
            {parts})"#
    )
}

const PARTS: &[(&str, &str)] = &[("R1", "10k"), ("R2", "22k")];

/// A project in a folder of its own, which goes away with the test.
struct Project(PathBuf);

impl Project {
    /// `None` is an empty file, as of a new project.
    fn new(board: Option<&str>) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("ecad-update-{}-{number}", std::process::id()));
        fs::create_dir_all(folder.join("own.pretty")).unwrap();
        let project = Self(folder);
        let table = r#"(fp_lib_table (lib (name "L")(type "KiCad")(uri "${KIPRJMOD}/own.pretty")))"#;
        project.write("fp-lib-table", table);
        project.write("own.pretty/R_1.kicad_mod", FOOTPRINT);
        project.write("t.kicad_pro", "{}");
        project.write("t.kicad_sch", &sheet(PARTS));
        let empty = r#"(kicad_pcb (version 20260206) (generator "pcbnew"))"#;
        project.write("t.kicad_pcb", board.unwrap_or(empty));
        project
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).unwrap();
    }

    /// What the file of the board holds now.
    fn saved(&self) -> Board {
        ecad_kicad::load_board(&self.0.join("t.kicad_pcb")).unwrap().board
    }

    fn window<'a>(&self, cx: &'a mut TestAppContext) -> (Entity<Workspace>, &'a mut VisualTestContext) {
        let file = self.0.join("t.kicad_pcb");
        let design = open_design(&file).unwrap();
        let (view, cx) = open(design, cx);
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

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let place = cx.debug_bounds(name).unwrap_or_else(|| panic!("“{name}” is not shown"));
    cx.simulate_click(place.center(), Modifiers::default());
    cx.run_until_parked();
}

fn is_shown(name: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds(name).is_some()
}

/// The references and values of the parts on the board, in its order.
fn parts(board: &Board) -> Vec<(&str, &str)> {
    board.footprints.iter().map(|f| (f.reference(), f.value())).collect()
}
