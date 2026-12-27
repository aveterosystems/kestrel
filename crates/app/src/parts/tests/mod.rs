//! The part browser in the window, with real clicks and keys, on libraries small enough to know by heart.
//!
//! - `browsing`: searching, shelves, stars, footprints and pins
//! - `importing`: parts out of zips
//! - `installed`: parts of the installed libraries, as KiCad reads them
//! - `placing`: putting parts on the board and in the schematic

mod browsing;
mod importing;
mod installed;
mod placing;

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

use ecad_kicad::KicadFolders;
use ecad_parts::OwnLibrary;
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};

use crate::{
    design::open::open_design,
    drawings::DrawingId,
    parts::places::Places,
    workspace::{Workspace, tests::open},
};

/// A resistor, and an amplifier with a hidden pin on top of its last one and one more pin than its footprint has pads.
const SYMBOLS: &str = r#"(kicad_symbol_lib (version 20251024) (generator "t")
    (symbol "R" (in_bom yes) (on_board yes)
        (property "Reference" "R" (at 0 0 0)) (property "Value" "R" (at 0 0 0))
        (property "Footprint" "" (at 0 0 0)) (property "Datasheet" "" (at 0 0 0))
        (property "Description" "Resistor" (at 0 0 0)) (property "ki_fp_filters" "R_*" (at 0 0 0))
        (symbol "R_1_1" (rectangle (start -1 2) (end 1 -2) (stroke (width 0.2)) (fill (type none)))
            (pin passive line (at 0 5 270) (length 3) (name "~") (number "1"))
            (pin passive line (at 0 -5 90) (length 3) (name "~") (number "2"))))
    (symbol "AMP4" (in_bom yes) (on_board yes)
        (property "Reference" "U" (at 0 0 0)) (property "Value" "AMP4" (at 0 0 0))
        (property "Footprint" "Small:SO4" (at 0 0 0)) (property "Datasheet" "https://example.org/a" (at 0 0 0))
        (property "Description" "Amplifier, low noise" (at 0 0 0))
        (symbol "AMP4_1_1" (rectangle (start -5 5) (end 5 -5) (stroke (width 0.2)) (fill (type none)))
            (pin input line (at -8 0 0) (length 3) (name "IN") (number "1"))
            (pin output line (at 8 0 180) (length 3) (name "OUT") (number "2"))
            (pin power_in line (at 0 -8 90) (length 3) (name "GND") (number "3"))
            (pin passive line (at 0 -8 90) (length 3) (hide yes) (name "GND") (number "4"))
            (pin input line (at 0 8 270) (length 3) (name "EN") (number "5")))))"#;

fn footprint(name: &str, pads: &[(&str, f64, f64)]) -> String {
    let pads = pads.iter().map(|(number, x, y)| {
        format!(r#"(pad "{number}" smd rect (at {x} {y}) (size 1 0.6) (layers "F.Cu" "F.Mask" "F.Paste"))"#)
    });
    format!(
        r#"(footprint "{name}" (version 20241229) (generator "t") (layer "F.Cu") (descr "") (attr smd)
        (property "Reference" "REF**" (at 0 -3 0) (layer "F.SilkS") (effects (font (size 1 1))))
        (property "Value" "{name}" (at 0 3 0) (layer "F.Fab") (effects (font (size 1 1))))
        (fp_rect (start -2.5 -1.5) (end 2.5 1.5) (stroke (width 0.05) (type solid)) (fill no) (layer "F.CrtYd"))
        {})"#,
        pads.collect::<String>()
    )
}

/// A board with one part, R1.
const BOARD: &str = r#"(kicad_pcb (version 20260206) (generator "pcbnew")
    (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (13 "F.Paste" user) (5 "F.SilkS" user)
        (35 "F.Fab" user) (31 "F.CrtYd" user) (25 "Edge.Cuts" user))
    (gr_rect (start 0 0) (end 40 30) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts") (uuid "e"))
    (footprint "Small:R_0603" (layer "F.Cu") (uuid "f1") (at 10 10) (attr smd)
        (property "Reference" "R1" (at 0 -1 0) (layer "F.SilkS") (uuid "a"))
        (property "Value" "1k" (at 0 1 0) (layer "F.Fab") (uuid "b"))
        (pad "1" smd rect (at -1 0) (size 1 1) (layers "F.Cu" "F.Mask") (uuid "c"))))"#;

/// A project with a folder for KiCad's settings beside it, which all go away with the test.
pub(crate) struct Project(PathBuf);

impl Project {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let project = Self(std::env::temp_dir().join(format!("ecad-parts-{}-{number}", std::process::id())));
        for folder in ["settings", "own", "Small.pretty"] {
            fs::create_dir_all(project.0.join(folder)).unwrap();
        }
        let row = |table: &str, file: &str| {
            format!(r#"({table} (version 7) (lib (name "Small")(type "KiCad")(uri "${{KIPRJMOD}}/{file}")))"#)
        };
        project.write("sym-lib-table", &row("sym_lib_table", "Small.kicad_sym"));
        project.write("fp-lib-table", &row("fp_lib_table", "Small.pretty"));
        project.write("Small.kicad_sym", SYMBOLS);
        let two = [("1", -1., 0.), ("2", 1., 0.)];
        project.write("Small.pretty/R_0402.kicad_mod", &footprint("R_0402", &two));
        project.write("Small.pretty/R_0603.kicad_mod", &footprint("R_0603", &two));
        let four = [("1", -2., -1.), ("2", -2., 1.), ("3", 2., 1.), ("4", 2., -1.)];
        project.write("Small.pretty/SO4.kicad_mod", &footprint("SO4", &four));
        project.write("t.kicad_pro", "{}");
        project.write("t.kicad_pcb", BOARD);
        project
    }

    pub(crate) fn path(&self) -> &std::path::Path {
        &self.0
    }

    pub(crate) fn write(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).unwrap();
    }

    pub(crate) fn window<'a>(&self, cx: &'a mut TestAppContext) -> (Entity<Workspace>, &'a mut VisualTestContext) {
        let file = self.0.join("t.kicad_pcb");
        let design = open_design(&file).unwrap();
        let (view, cx) = open(design, cx);
        cx.update(|_, cx| cx.set_reduce_motion(true));
        cx.simulate_resize(size(px(1480.), px(872.)));
        view.update(cx, |this, _| {
            this.file = Some(file);
            this.parts.places = self.places();
        });
        cx.run_until_parked();
        (view, cx)
    }

    /// No other libraries than those of the project.
    pub(crate) fn places(&self) -> Places {
        Places {
            folders: KicadFolders {
                settings: self.0.join("settings"),
                shared: self.0.join("shared"),
            },
            own: Some(OwnLibrary::in_folder(&self.0.join("own"))),
            index: self.0.join("index.json"),
        }
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn place_of(name: &'static str, cx: &mut VisualTestContext) -> gpui::Point<gpui::Pixels> {
    let place = cx.debug_bounds(name).unwrap_or_else(|| panic!("“{name}” is not shown"));
    place.center()
}

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let place = place_of(name, cx);
    cx.simulate_click(place, Modifiers::default());
    cx.run_until_parked();
}

fn is_shown(name: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds(name).is_some()
}

/// The name of the part on show.
fn on_show(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<String> {
    view.read_with(cx, |this, _| {
        this.parts.part.as_ref().map(|part| part.name().to_owned())
    })
}

/// Clicks on the sheet, so far to the right of its middle.
fn in_the_middle(view: &Entity<Workspace>, right: f32, cx: &mut VisualTestContext) {
    // Without a graphics card the canvas has no size until it is given one.
    let pane = view.update(cx, |this, cx| {
        let pane = this.frame.panes[0];
        this.sliding.drawn.panes[0] = pane;
        this.move_view(DrawingId::Sheet, cx, |eye| {
            eye.still = true;
            eye.next([pane.w as u32, pane.h as u32], 1.);
            eye.fit();
        });
        pane
    });
    let at = gpui::point(px(pane.x + pane.w / 2. + right), px(pane.y + pane.h / 2.));
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}
