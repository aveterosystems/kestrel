//! Small boards for the checks of return paths and crosstalk, written as KiCad files.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ecad_check::drc::{Checked, Finding, Kind, Progress};
use ecad_model::{Board, DesignSettings, NetClass, SignalChecks};
use ecad_rules::Rules;

/// Four layers: a plane of GND under the top, a plane of PWR over the bottom. In1 says it is for power, In2 does not
/// and is a plane by how much of it is filled.
pub const START: &str = r#"(kicad_pcb (version 20241229) (generator "test") (general (thickness 1.6))
    (layers (0 "F.Cu" signal) (4 "In1.Cu" power) (6 "In2.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user)
        (3 "B.Mask" user) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
    (setup (stackup
        (layer "F.Mask" (type "Top Solder Mask") (thickness 0.01))
        (layer "F.Cu" (type "copper") (thickness 0.035))
        (layer "dielectric 1" (type "prepreg") (thickness 0.2) (material "FR4") (epsilon_r 4.5) (loss_tangent 0.02))
        (layer "In1.Cu" (type "copper") (thickness 0.035))
        (layer "dielectric 2" (type "core") (thickness 1.0) (material "FR4") (epsilon_r 4.5) (loss_tangent 0.02))
        (layer "In2.Cu" (type "copper") (thickness 0.035))
        (layer "dielectric 3" (type "prepreg") (thickness 0.2) (material "FR4") (epsilon_r 4.5) (loss_tangent 0.02))
        (layer "B.Cu" (type "copper") (thickness 0.035))
        (layer "B.Mask" (type "Bottom Solder Mask") (thickness 0.01))))
    (net 0 "") (net 1 "SIG") (net 2 "GND") (net 3 "PWR") (net 4 "LOUD")
    (gr_rect (start 0 0) (end 100 60) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
"#;

pub const PROJECT: &str = r#"{"board": {"design_settings": {"rules": {}, "rule_severities": {"track_dangling": "ignore",
    "via_dangling": "ignore", "unconnected_items": "ignore", "isolated_copper": "ignore"}, "drc_exclusions": []}},
    "net_settings": {"classes": [{"name": "Default", "clearance": 0.2, "track_width": 0.2}]}}"#;

pub const NAMES: [&str; 5] = ["", "SIG", "GND", "PWR", "LOUD"];

/// A board with its project, as files that go away again.
pub struct Files(PathBuf);

impl Files {
    pub fn new(name: &str, start: &str, body: &str) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("ecad-signals-{}-{count}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("board.kicad_pcb"), format!("{start}{body})")).unwrap();
        std::fs::write(folder.join("board.kicad_pro"), PROJECT).unwrap();
        Self(folder)
    }

    /// The board, with SIG in a class of its own that is checked as `checks` says.
    pub fn load(&self, checks: SignalChecks) -> (Board, DesignSettings) {
        let path = self.0.join("board.kicad_pcb");
        let loaded = ecad_kicad::load_board(&path).unwrap();
        let settings = ecad_kicad::load_settings(&path, &loaded).unwrap();
        let mut board = loaded.board;
        let classes = Arc::make_mut(&mut board.classes);
        classes.push(NetClass {
            name: "Fast".into(),
            ..classes.first().cloned().unwrap_or_default()
        });
        let fast = classes.len() as u32 - 1;
        Arc::make_mut(&mut board.nets)[1].class = fast;
        board.signal_checks = Arc::new(SignalChecks {
            classes: vec!["Fast".into()],
            ..checks
        });
        (board, settings)
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn no_text(_: &Board, _: &ecad_model::Text, _: Option<&ecad_model::Footprint>) -> ecad_rules::shape::Strokes {
    Default::default()
}

pub fn checked(board: &Board, settings: &DesignSettings) -> Checked {
    Checked::new(Rules::new(board, settings, no_text), &Progress::default()).unwrap()
}

pub fn of_kind(checked: &Checked, kind: Kind) -> Vec<Finding> {
    checked.findings().into_iter().filter(|f| f.kind == kind).collect()
}

pub fn track(net: u32, layer: &str, from: (f64, f64), to: (f64, f64), width: f64) -> String {
    let ((a, b), (c, d)) = (from, to);
    format!(
        "(segment (start {a} {b}) (end {c} {d}) (width {width}) (layer \"{layer}\") (net {net}) (uuid \"t-{net}-{a}-{b}-{layer}\"))\n"
    )
}

pub fn via(net: u32, (x, y): (f64, f64)) -> String {
    format!("(via (at {x} {y}) (size 0.6) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (net {net}))\n")
}

/// A copper area over the whole board, filled with the given pieces.
pub fn zone(net: u32, layer: &str, pieces: &[[(f64, f64); 2]]) -> String {
    let rect = |[(a, b), (c, d)]: [(f64, f64); 2]| format!("(pts (xy {a} {b}) (xy {c} {b}) (xy {c} {d}) (xy {a} {d}))");
    let fills: String = pieces
        .iter()
        .map(|&p| format!("(filled_polygon (layer \"{layer}\") {})", rect(p)))
        .collect();
    format!(
        "(zone (net {net}) (net_name \"{}\") (layer \"{layer}\") (hatch edge 0.5) (connect_pads (clearance 0.2))
        (min_thickness 0.1) (fill yes) (polygon {}) {fills})\n",
        NAMES[net as usize],
        rect([(0.0, 0.0), (100.0, 60.0)])
    )
}

pub fn capacitor(at: (f64, f64), nets: [u32; 2]) -> String {
    let pad = |n: usize, x: f64| {
        let net = nets[n];
        format!(
            "(pad \"{}\" smd rect (at {x} 0) (size 0.5 0.5) (layers \"F.Cu\") (net {net} \"{}\"))",
            n + 1,
            NAMES[net as usize]
        )
    };
    format!(
        "(footprint \"C_0402\" (layer \"F.Cu\") (at {} {}) (property \"Reference\" \"C1\" (at 0 0) (layer \"F.SilkS\")) {} {})\n",
        at.0,
        at.1,
        pad(0, -0.5),
        pad(1, 0.5)
    )
}

pub const MM: f64 = 1e6;

/// GND on In1 with a gap of 1 mm across the board from x = 40 to 41, and up to y = 50 only. PWR fills In2.
pub fn planes() -> String {
    zone(2, "In1.Cu", &[[(0.0, 0.0), (40.0, 50.0)], [(41.0, 0.0), (100.0, 50.0)]])
        + &zone(3, "In2.Cu", &[[(0.0, 0.0), (100.0, 60.0)]])
}
