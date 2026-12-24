//! The settings of areas and pads that the board model leaves out, from the file's own tree.

use std::path::Path;

use ecad_fill::{AreaId, Corners, Hatch, Islands, PadId, PadJoining, Pour, Settings, Smoothing, Style};
use ecad_kicad::{LoadedBoard, Node};
use ecad_model::{Board, LayerId, Pad, PadJoin, PadShape, Point, Source, Zone};

pub fn read(loaded: &LoadedBoard, path: &Path) -> Settings {
    let (board, tree) = (&loaded.board, &loaded.tree);
    let node = |src: Source| src.and_then(|id| tree.node(id));
    let mut settings = Settings {
        outside_fillets: outside_fillets(path),
        ..Default::default()
    };
    let shifts = tree.root().get("setup").and_then(|s| s.get("zone_defaults"));
    let shifts = shifts.map(|z| offsets(z, board)).unwrap_or_default();
    let mut add_area = |id, zone: &Zone| {
        if let Some(node) = node(zone.src) {
            settings.pours.insert(id, pour(node, board, &shifts));
        }
    };
    for (n, zone) in board.zones.iter().enumerate() {
        add_area(AreaId::on_board(n), zone);
    }
    for (f, footprint) in board.footprints.iter().enumerate() {
        for (n, zone) in footprint.zones.iter().enumerate() {
            let id = AreaId {
                footprint: Some(f as u32),
                index: n as u32,
            };
            add_area(id, zone);
        }
    }
    for (f, footprint) in board.footprints.iter().enumerate() {
        let whole = node(footprint.src).and_then(|n| join(n));
        for (n, pad) in footprint.pads.iter().enumerate() {
            let id = PadId {
                footprint: f as u32,
                index: n as u32,
            };
            if let Some(node) = node(pad.src) {
                settings.pads.insert(id, joining(node, pad, whole, tree.version()));
            }
        }
    }
    settings
}

/// It is only in the project, and only three of KiCad's boards have it on.
fn outside_fillets(path: &Path) -> bool {
    let project = std::fs::read_to_string(path.with_extension("kicad_pro")).unwrap_or_default();
    let packed: String = project.split_whitespace().collect();
    packed.contains("\"zones_allow_external_fillets\":true")
}

fn length(node: Node, name: &str) -> Option<i64> {
    node.get(name)?.arg(0)?.length()
}

fn number(node: Node, name: &str) -> Option<f64> {
    node.get(name)?.arg(0)?.number()
}

fn join(node: Node) -> Option<PadJoin> {
    match number(node, "zone_connect")? as i64 {
        0 => Some(PadJoin::None),
        1 => Some(PadJoin::Spokes),
        2 => Some(PadJoin::Solid),
        3 => Some(PadJoin::SpokesOnHoles),
        _ => None,
    }
}

fn joining(node: Node, pad: &Pad, footprint: Option<PadJoin>, version: u32) -> PadJoining {
    let old_circle = version <= 20211014 && matches!(pad.shape, PadShape::Custom { rect: false, .. });
    let options = node.get("options").and_then(|o| o.get("clearance"));
    let width = length(node, "thermal_bridge_width").or_else(|| length(node, "thermal_width"));
    PadJoining {
        join: join(node).or(footprint),
        gap: length(node, "thermal_gap").filter(|&gap| gap > 0),
        spoke_width: width.filter(|&width| width > 0),
        spoke_angle: number(node, "thermal_bridge_angle").or(old_circle.then_some(90.0)),
        hull: options.is_some_and(|c| c.has("convexhull")),
    }
}

/// How the grid is moved on each layer.
fn offsets(node: Node, board: &Board) -> Vec<(LayerId, Point)> {
    let moved = node.all("property").filter_map(|p| {
        let layer = board.layer(&p.get("layer")?.arg(0)?.text())?;
        let at = p.get("hatch_position")?.get("xy")?;
        Some((layer, Point::new(at.arg(0)?.length()?, at.arg(1)?.length()?)))
    });
    moved.collect()
}

fn pour(node: Node, board: &Board, shifts: &[(LayerId, Point)]) -> Pour {
    let Some(fill) = node.get("fill") else {
        return Pour::default();
    };
    let radius = length(fill, "radius").unwrap_or(0);
    let word = |name: &str| fill.get(name).and_then(|n| n.arg(0)).map(|n| n.text().into_owned());
    let corners = match word("smoothing").as_deref() {
        Some("chamfer") => Corners::Chamfer(radius),
        Some("fillet") => Corners::Fillet(radius),
        _ => Corners::Sharp,
    };
    let islands = match number(fill, "island_removal_mode").unwrap_or(0.0) as i64 {
        1 => Islands::Keep,
        2 => Islands::RemoveBelow(number(fill, "island_area_min").unwrap_or(0.0) * 1e12),
        _ => Islands::Remove,
    };
    let hatched = word("mode").as_deref() == Some("hatch");
    let usual = Hatch::default();
    let style = if hatched {
        Style::Hatched(Hatch {
            width: length(fill, "hatch_thickness").unwrap_or(usual.width),
            gap: length(fill, "hatch_gap").unwrap_or(usual.gap),
            angle: number(fill, "hatch_orientation").unwrap_or(0.0),
            smoothing: match number(fill, "hatch_smoothing_level").unwrap_or(0.0) as i64 {
                0 => Smoothing::None,
                1 => Smoothing::Chamfer,
                2 => Smoothing::Fillet,
                _ => Smoothing::FineFillet,
            },
            smoothed: number(fill, "hatch_smoothing_value").unwrap_or(usual.smoothed),
            smallest_hole: number(fill, "hatch_min_hole_area").unwrap_or(usual.smallest_hole),
            offsets: shifts.iter().copied().chain(offsets(node, board)).collect(),
        })
    } else {
        Style::Solid
    };
    Pour {
        style,
        corners,
        islands,
    }
}
