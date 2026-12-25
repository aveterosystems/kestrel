//! Boards of a few items, written as KiCad would, and what the checks find on them.

// Each test has its own need of this.
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use ecad_check::drc::{Checked, Finding, Kind, Progress};
use ecad_model::{Board, DesignSettings, Footprint, Text};
use ecad_rules::Rules;
use ecad_rules::shape::Strokes;

const START: &str = r#"(kicad_pcb (version 20241229) (generator "test") (general (thickness 1.6))
    (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user) (5 "F.SilkS" user)
        (25 "Edge.Cuts" user) (31 "F.CrtYd" user "F.Courtyard"))
    (net 0 "") (net 1 "A") (net 2 "B") (net 3 "D_P") (net 4 "D_N")"#;

const PROJECT: &str = r#"{"board": {"design_settings": {
    "rules": {"min_clearance": 0.0, "min_track_width": 0.15, "min_via_annular_width": 0.1, "min_via_diameter": 0.4,
        "min_through_hole_diameter": 0.2, "min_hole_to_hole": 0.25, "min_copper_edge_clearance": 0.5,
        "min_hole_clearance": 0.2, "min_connection": 0.2},
    "rule_severities": {"track_dangling": "ignore", "via_dangling": "ignore" SEVERITIES}, "drc_exclusions": EXCLUSIONS}},
    "net_settings": {"classes": [{"name": "Default", "clearance": 0.2, "track_width": 0.2}]}}"#;

/// A board with its project, as files that go away again. Loose ends are ignored unless `severities` says
/// otherwise, as most tests have a few tracks that lead nowhere.
pub struct Files(pub PathBuf);

impl Files {
    pub fn new(name: &str, body: &str, rules: &str, severities: &str, exclusions: &str) -> Self {
        // Tests run side by side, and some use the same board.
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let (process, count) = (std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
        let folder = std::env::temp_dir().join(format!("ecad-check-{process}-{count}-{name}"));
        std::fs::create_dir_all(&folder).unwrap();
        let severities = if severities.is_empty() {
            String::new()
        } else {
            format!(", {severities}")
        };
        let project = PROJECT
            .replace("SEVERITIES", &severities)
            .replace("EXCLUSIONS", exclusions);
        let edge = match body.contains("Edge.Cuts") {
            true => String::new(),
            false => drawn("Edge.Cuts", "gr_rect (start -20 -20) (end 120 120)"),
        };
        std::fs::write(folder.join("board.kicad_pcb"), format!("{START}\n{edge}{body})")).unwrap();
        std::fs::write(folder.join("board.kicad_pro"), project).unwrap();
        std::fs::write(folder.join("board.kicad_dru"), format!("(version 1)\n{rules}")).unwrap();
        Self(folder)
    }

    pub fn load(&self) -> (Board, DesignSettings) {
        let path = self.0.join("board.kicad_pcb");
        let loaded = ecad_kicad::load_board(&path).unwrap();
        let settings = ecad_kicad::load_settings(&path, &loaded).unwrap();
        (loaded.board, settings)
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn no_text(_: &Board, _: &Text, _: Option<&Footprint>) -> Strokes {
    Strokes::default()
}

pub fn full(board: &Board, settings: &DesignSettings) -> Checked {
    Checked::new(Rules::new(board, settings, no_text), &Progress::default()).unwrap()
}

pub fn check(name: &str, body: &str, rules: &str) -> Vec<Finding> {
    let (board, settings) = Files::new(name, body, rules, "", "[]").load();
    let checked = full(&board, &settings);
    assert!(checked.rules().problems().is_empty());
    checked.findings()
}

pub fn kinds(findings: &[Finding]) -> Vec<Kind> {
    findings.iter().map(|f| f.kind).collect()
}

pub fn track(net: u32, from: (f64, f64), to: (f64, f64)) -> String {
    wide_track(net, from, to, 0.2)
}

pub fn wide_track(net: u32, from: (f64, f64), to: (f64, f64), width: f64) -> String {
    let ((a, b), (c, d)) = (from, to);
    let uuid = format!("0a-{net}-{a}-{b}");
    format!("(segment (start {a} {b}) (end {c} {d}) (width {width}) (layer \"F.Cu\") (net {net}) (uuid \"{uuid}\"))\n")
}

pub fn via(net: u32, (x, y): (f64, f64), size: f64, drill: f64) -> String {
    format!("(via (at {x} {y}) (size {size}) (drill {drill}) (layers \"F.Cu\" \"B.Cu\") (net {net}))\n")
}

/// A zone that is filled with one piece.
pub fn zone(net: u32, fill: &[(f64, f64)]) -> String {
    let name = ["", "A", "B", "D_P", "D_N"][net as usize];
    let points: String = fill.iter().map(|(x, y)| format!("(xy {x} {y})")).collect();
    format!(
        "(zone (net {net}) (net_name \"{name}\") (layer \"F.Cu\") (hatch edge 0.5) (connect_pads yes (clearance 0.2))
        (min_thickness 0.1) (fill yes) (polygon (pts {points})) (filled_polygon (layer \"F.Cu\") (pts {points})))\n"
    )
}

pub fn drawn(layer: &str, shape: &str) -> String {
    format!("({shape} (stroke (width 0.1) (type solid)) (fill no) (layer \"{layer}\"))\n")
}

/// A round pad 1 mm wide, on the net `A` or none.
pub fn pad(net: u32) -> String {
    let name = if net == 1 { "A" } else { "" };
    format!("(pad \"1\" smd circle (at 0 0) (size 1 1) (layers \"F.Cu\" \"F.Mask\") (net {net} \"{name}\"))\n")
}
