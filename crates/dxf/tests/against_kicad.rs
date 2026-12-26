//! KiCad as the referee: its own drawings of real board outlines, read back here, land where KiCad has them, and
//! the DXF files in KiCad's own tests give what KiCad's tests ask for.
//!
//! KiCad's importer has no command line, so its writer stands in: `kicad-cli pcb export dxf` draws the outline of
//! each board without its holes, and every line, arc and circle read back has to be within a micrometre of the board's own, with arcs
//! still arcs. Needs `kicad-cli` and the corpus from `scripts/corpus.sh`.

use std::path::{Path, PathBuf};
use std::process::Command;

use ecad_dxf::{Dxf, Placing};
use std::f64::consts::TAU;

use ecad_model::{Arc3, Board, LayerKind, MM, Point, ShapeKind};

/// Boards whose outlines have lines, arcs and circles, from KiCad's demos.
const BOARDS: [&str; 6] = [
    "demos/stickhub/StickHub.kicad_pcb",
    "demos/royalblue54L_feather/RoyalBlue54L-Feather.kicad_pcb",
    "demos/cm5_minima/CM5_MINIMA_3.kicad_pcb",
    "demos/pic_programmer/pic_programmer.kicad_pcb",
    "demos/openair-max/One-Air-Max.kicad_pcb",
    "demos/jetson-agx-thor-baseboard/jetson-agx-thor-baseboard.kicad_pcb",
];

/// One micrometre.
const NEAR: f64 = 1000.;

#[test]
#[ignore = "needs kicad-cli and the corpus"]
fn kicad_outlines_read_back_within_a_micrometre() {
    for board in BOARDS {
        let path = corpus().join(board);
        let loaded = ecad_kicad::load_board(&path).unwrap().board;
        let wanted = outline(&loaded);
        for unit in ["mm", "in"] {
            let drawn = export(&path, unit);
            let read = Dxf::read(&drawn).unwrap();
            let imported = read.place(&Placing::default()).unwrap();
            let got: Vec<ShapeKind> = imported.shapes.into_iter().map(|s| s.kind).collect();
            let arcs = got.iter().filter(|k| matches!(k, ShapeKind::Arc(_))).count();
            let unmatched = unmatched(&wanted, &got);
            println!(
                "{board} in {unit}: {} pieces, {arcs} arcs, {} unmatched",
                got.len(),
                unmatched.len()
            );
            assert!(unmatched.is_empty(), "{board} in {unit}: {unmatched:?}");
            assert_eq!(got.len(), wanted.len(), "{board} in {unit}");
        }
    }
}

#[test]
#[ignore = "needs the corpus"]
fn kicad_test_drawings_give_what_kicad_tests_ask() {
    let data = corpus().join("qa/data/common/import_gfx");
    let read = |name: &str| Dxf::read(&data.join(name)).unwrap().place(&Placing::default()).unwrap();
    let lines = |imported: &ecad_dxf::Imported| {
        let kinds = imported.shapes.iter().map(|s| &s.kind);
        kinds.filter(|k| matches!(k, ShapeKind::Line { .. })).count()
    };
    // `qa/tests/common/test_graphics_importer_buffer.cpp`: both declare a billion points and give at most two.
    assert_eq!(lines(&read("issue26011_lwpolyline.dxf")), 1);
    assert_eq!(lines(&read("issue26011_spline.dxf")), 0);
    // `qa/tests/pcbnew/test_convert_tool.cpp`: lines and splines that chain into one closed outline, with gaps of
    // up to 52 nm where they meet, under KiCad's 100 nm.
    let outline = read("issue22127_fusion360_splines.dxf");
    assert!(outline.shapes.len() >= 6);
    assert!(outline.shapes.iter().any(|s| matches!(s.kind, ShapeKind::Bezier(_))));
    let ends: Vec<Point> = outline.shapes.iter().flat_map(|s| ends(&s.kind)).collect();
    for end in &ends {
        let partners = ends.iter().filter(|other| other.distance(*end) <= 100.).count();
        assert_eq!(partners, 2, "an end at {end:?} has no partner");
    }
    // KiCad's example: 94 lines, 28 arcs and 121 circles in millimetres.
    let examples = corpus().join("common/import_gfx/examples");
    let outlines = Dxf::read(&examples.join("test_outlines.dxf")).unwrap();
    let shapes = outlines.place(&Placing::default()).unwrap().shapes;
    let count = |f: fn(&ShapeKind) -> bool| shapes.iter().filter(|s| f(&s.kind)).count();
    assert_eq!(count(|k| matches!(k, ShapeKind::Line { .. })), 94);
    assert_eq!(count(|k| matches!(k, ShapeKind::Arc(_))), 28);
    assert_eq!(count(|k| matches!(k, ShapeKind::Circle { .. })), 121);
}

#[test]
#[ignore = "needs the corpus"]
fn a_drawing_too_far_out_is_moved_to_the_origin_as_kicad_moves_it() {
    let path = corpus().join("qa/data/pcbnew/large_coords_test.dxf");
    let imported = Dxf::read(&path).unwrap().place(&Placing::default()).unwrap();
    let moved = imported.moved.expect("it is moved");
    assert!(moved.x < -2000 * MM, "{moved:?}");
    let far = imported
        .shapes
        .iter()
        .flat_map(|s| ends(&s.kind))
        .map(|p| p.x.abs().max(p.y.abs()))
        .max();
    assert!(far.unwrap() < i64::from(i32::MAX));
}

/// The board's outline as KiCad draws it in a DXF file: a rectangle or polygon as its sides.
fn outline(board: &Board) -> Vec<ShapeKind> {
    let edge = board.layers.iter().position(|l| l.kind == LayerKind::Edge).unwrap() as u8;
    let own = board
        .shapes
        .iter()
        .filter(|s| s.layer.0 == edge)
        .map(|s| s.kind.clone());
    let of_parts = board.footprints.iter().flat_map(|f| {
        let shapes = f.shapes.iter().filter(|s| s.layer.0 == edge);
        shapes.map(|s| {
            let mut kind = s.kind.clone();
            kind.each_point(|p| *p = f.place.apply(*p));
            kind
        })
    });
    own.chain(of_parts).flat_map(sides).collect()
}

fn sides(kind: ShapeKind) -> Vec<ShapeKind> {
    let ring = |corners: Vec<Point>| -> Vec<ShapeKind> {
        let next = corners.iter().cycle().skip(1);
        corners
            .iter()
            .zip(next)
            .map(|(&start, &end)| ShapeKind::Line { start, end })
            .collect()
    };
    match kind {
        ShapeKind::Rect { a, b, radius: 0 } => ring(vec![a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)]),
        ShapeKind::Polygon(rings) => rings.into_iter().flat_map(ring).collect(),
        other => vec![other],
    }
}

/// What is in one list with nothing within a micrometre in the other, both ways.
fn unmatched(wanted: &[ShapeKind], got: &[ShapeKind]) -> Vec<String> {
    let mut used = vec![false; got.len()];
    let mut missing = Vec::new();
    for want in wanted {
        let found = (0..got.len()).find(|&i| !used[i] && same(want, &got[i]));
        match found {
            Some(i) => used[i] = true,
            None => missing.push(format!("missing {want:?}")),
        }
    }
    let extra = got.iter().zip(&used).filter(|(_, u)| !**u);
    missing.extend(extra.map(|(k, _)| format!("extra {k:?}")));
    missing
}

/// The same within a micrometre, whichever way round its ends are.
fn same(a: &ShapeKind, b: &ShapeKind) -> bool {
    let near = |p: Point, q: Point| p.distance(q) <= NEAR;
    let ends_match = |(s1, e1): (Point, Point), (s2, e2): (Point, Point)| {
        (near(s1, s2) && near(e1, e2)) || (near(s1, e2) && near(e1, s2))
    };
    match (a, b) {
        (ShapeKind::Line { start: s1, end: e1 }, ShapeKind::Line { start: s2, end: e2 }) => {
            ends_match((*s1, *e1), (*s2, *e2))
        }
        (ShapeKind::Arc(x), ShapeKind::Arc(y)) => {
            ends_match((x.start, x.end), (y.start, y.end)) && on_arc(x.mid, y) && on_arc(y.mid, x)
        }
        (ShapeKind::Circle { centre: c1, radius: r1 }, ShapeKind::Circle { centre: c2, radius: r2 }) => {
            near(*c1, *c2) && (r1 - r2).abs() as f64 <= NEAR
        }
        _ => false,
    }
}

/// Whether a point lies within a micrometre of an arc. KiCad's files keep any point along the arc as its middle, so
/// the middles of the same arc need not be the same point.
fn on_arc(p: Point, arc: &Arc3) -> bool {
    let sweep = arc.sweep().unwrap();
    let (dx, dy) = (p.x as f64 - sweep.cx, p.y as f64 - sweep.cy);
    let along = (dy.atan2(dx) - sweep.from).rem_euclid(TAU);
    let along = if sweep.by < 0. { TAU - along } else { along };
    (dx.hypot(dy) - sweep.radius).abs() <= NEAR && along <= sweep.by.abs()
}

fn ends(kind: &ShapeKind) -> Vec<Point> {
    match kind {
        ShapeKind::Line { start, end } => vec![*start, *end],
        ShapeKind::Arc(a) => vec![a.start, a.end],
        ShapeKind::Bezier(p) => vec![p[0], p[3]],
        _ => vec![],
    }
}

/// KiCad's drawing of the board's outline, in millimetres or inches.
fn export(board: &Path, unit: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("dxf");
    std::fs::create_dir_all(&folder).unwrap();
    let name = board.file_stem().unwrap().to_string_lossy();
    let to = folder.join(format!("{name}-{unit}.dxf"));
    let out = Command::new(kicad_cli())
        .args([
            "pcb",
            "export",
            "dxf",
            "--layers",
            "Edge.Cuts",
            "--ou",
            unit,
            "--mode-single",
            "--drill-shape-opt",
            "0",
            "-o",
        ])
        .arg(&to)
        .arg(board)
        .output()
        .expect("kicad-cli runs");
    assert!(to.exists(), "kicad-cli: {}", String::from_utf8_lossy(&out.stderr));
    to
}

fn kicad_cli() -> PathBuf {
    let usual = "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli";
    let found = if Path::new(usual).exists() { usual } else { "kicad-cli" };
    std::env::var_os("KICAD_CLI").map_or(found.into(), PathBuf::from)
}

fn corpus() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let corpus = std::env::var_os("ECAD_CORPUS").map_or(home.join(".cache/ecad-corpus"), PathBuf::from);
    corpus.join("kicad")
}
