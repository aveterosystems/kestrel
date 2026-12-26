//! The whole panel as the text of a KiCad board file: the board's settings once, its items once for each copy, and
//! then the rails, the joins and the outline.

use std::collections::HashSet;

use ecad_kicad::{Node, Tree};
use ecad_model::{Board, LayerKind, Point, Polygon, Rect, Side as BoardSide};

use crate::copies::copy;
use crate::footprints::holes;
use crate::joins::{Gap, Side, Tabs, scores};
use crate::layout::{Grid, Joins, Layout};
use crate::outline::{drawn_line, edge};
use crate::rails;
use crate::rename::{Names, prefix};

/// What a board file says once, whatever is on the board.
const SETTINGS: [&[u8]; 11] = [
    b"version",
    b"generator",
    b"generator_version",
    b"general",
    b"paper",
    b"title_block",
    b"layers",
    b"setup",
    b"property",
    b"embedded_fonts",
    b"embedded_files",
];
/// Files from before this write lines and fills in words that the panel's own items do not use.
const OLDEST: u32 = 20221018;
/// Shapes on the board itself, of which those on the edge are drawn again as the panel's outline.
const SHAPES: [&[u8]; 6] = [b"gr_line", b"gr_arc", b"gr_circle", b"gr_rect", b"gr_poly", b"gr_curve"];

/// A panel, and what to know about it in plain words.
#[derive(Clone, Debug)]
pub struct Panel {
    pub text: String,
    pub notes: Vec<String>,
    /// How many copies of the board it holds.
    pub copies: usize,
}

/// Makes a panel of a board from the text of its file, which must be the same board as `board`.
pub fn panel(file: &[u8], board: &Board, layout: &Layout) -> Result<Panel, String> {
    let tree = Tree::parse(file.to_vec()).map_err(|e| e.to_string())?;
    if tree.version() < OLDEST {
        return Err("Panels need a board saved by KiCad 7 or later. Save it in KiCad first.".into());
    }
    let outline = outline(board);
    if outline.is_empty() {
        return Err("The board has no closed outline, so it cannot go in a panel.".into());
    }
    let grid = Grid::new(layout, Rect::around(outline.iter().flatten().flatten().copied()));
    let mut notes = vec![];
    let root = tree.root();
    let stride = root.all("net").filter_map(|n| n.arg(0)?.integer()).max().unwrap_or(0) + 1;
    let mut out: Vec<String> = vec![];
    let mut items = vec![];
    for child in root.children().skip(1).filter(|c| c.is_list()) {
        match child.head() {
            head if SETTINGS.contains(&head) => out.push(String::from_utf8_lossy(child.source()).into_owned()),
            b"net" => {}
            head if SHAPES.contains(&head) && is_on_edge(child) => {}
            _ => items.push(child),
        }
    }
    let offsets = grid.offsets();
    out.extend(declared_nets(root, offsets.len(), stride));
    for (i, by) in offsets.iter().enumerate() {
        let names = Names { copy: i, stride };
        out.extend(items.iter().map(|item| copy(*item, *by, &names)));
    }
    let copies: Vec<Vec<Polygon>> = offsets.iter().map(|by| moved(&outline, *by)).collect();
    let mut areas: Vec<Polygon> = copies.iter().flatten().cloned().collect();
    let rails = grid.rails();
    if let Some(rails) = &rails {
        // Rails that touch the copies reach a tenth of a millimetre into them.
        let overlap = if grid.gap == 0 { 100_000 } else { 0 };
        areas.extend(rails::areas(rails, overlap));
        let bottom = board.footprints.iter().any(|f| f.side == BoardSide::Bottom);
        out.extend(rails::footprints(rails, layout.fiducials, layout.tooling_holes, bottom));
    }
    let frame = rails.map_or(grid.copies(), |[a, b]| a.union(b).union(grid.copies()));
    match layout.joins {
        Joins::MouseBites => {
            let keep_out = offsets.iter().flat_map(|by| courtyards(board, *by)).collect();
            let mut tabs = Tabs::new(board.limits.hole, board.limits.hole_to_hole, keep_out);
            add_tabs(&mut tabs, &grid, &copies);
            areas.extend(tabs.areas);
            out.extend(tabs.bites.iter().map(|row| holes("Mouse_bites", row, tabs.bite, false)));
            if tabs.missed > 0 {
                notes.push(format!(
                    "{} tabs found no edge of the board near them and were left out.",
                    tabs.missed
                ));
            }
            if tabs.dropped > 0 {
                notes.push(format!(
                    "{} tabs were left out to keep mouse bites out of parts' courtyards.",
                    tabs.dropped
                ));
            }
            if tabs.crowded > 0 {
                notes.push(format!(
                    "{} tabs have mouse bites inside a part's courtyard.",
                    tabs.crowded
                ));
            }
        }
        Joins::VScore => {
            let layer = drawing_layer(board);
            out.extend(
                scores(&grid, frame)
                    .into_iter()
                    .flat_map(|(a, b)| drawn_line(a, b, layer, "V-CUT")),
            );
            if !is_rectangle(&outline, grid.board) {
                notes.push("V-score lines are straight, and this board's outline is not a rectangle.".into());
            }
        }
    }
    out.extend(edge(&areas));
    let text = format!("(kicad_pcb\n\t{}\n)\n", out.join("\n\t"));
    Ok(Panel {
        text,
        notes,
        copies: offsets.len(),
    })
}

/// The board's outline with its cut-outs, from the shapes on the board alone: a footprint's own edge stays in it.
fn outline(board: &Board) -> Vec<Polygon> {
    let mut bare = board.clone();
    bare.footprints = Default::default();
    let program = ecad_fab::Program {
        vendor: String::new(),
        name: String::new(),
        version: String::new(),
    };
    ecad_fab::body(&bare, &ecad_fab::Options::new("", program))
}

fn moved(areas: &[Polygon], by: Point) -> Vec<Polygon> {
    let ring = |r: &Vec<Point>| r.iter().map(|p| *p + by).collect();
    areas.iter().map(|area| area.iter().map(ring).collect()).collect()
}

/// The boxes around the courtyards of the board's parts, moved by `by`.
fn courtyards(board: &Board, by: Point) -> Vec<Rect> {
    let is_courtyard = |s: &&ecad_model::Shape| {
        board
            .layers
            .get(s.layer.0 as usize)
            .is_some_and(|l| l.kind == LayerKind::Courtyard)
    };
    let mut out = vec![];
    for part in board.footprints.iter() {
        let mut points = vec![];
        for shape in part.shapes.iter().filter(is_courtyard) {
            let mut kind = shape.kind.clone();
            let reach = match kind {
                ecad_model::ShapeKind::Circle { radius, .. } => radius,
                _ => 0,
            };
            kind.each_point(|p| {
                let at = part.place.apply(*p) + by;
                points.extend([at - Point::new(reach, reach), at + Point::new(reach, reach)]);
            });
        }
        if !points.is_empty() {
            out.push(Rect::around(points));
        }
    }
    out
}

/// Tabs across every gap: between copies side by side, between rows, and between the outer rows and the rails.
fn add_tabs(tabs: &mut Tabs, grid: &Grid, copies: &[Vec<Polygon>]) {
    let (board, pitch, half) = (grid.board, grid.pitch, grid.gap / 2);
    let copy = |r: u32, c: u32| Side::Copy(&copies[(r * grid.columns + c) as usize]);
    for r in 0..grid.rows {
        let (top, bottom) = (board.min.y + pitch.y * r as i64, board.max.y + pitch.y * r as i64);
        for c in 0..grid.columns {
            let (left, right) = (board.min.x + pitch.x * c as i64, board.max.x + pitch.x * c as i64);
            if c + 1 < grid.columns {
                let gap = Gap {
                    across_x: true,
                    middle: right + half,
                    along: (top, bottom),
                };
                tabs.across(gap, [copy(r, c), copy(r, c + 1)]);
            }
            let below = Gap {
                across_x: false,
                middle: bottom + half,
                along: (left, right),
            };
            if r + 1 < grid.rows {
                tabs.across(below, [copy(r, c), copy(r + 1, c)]);
            } else if grid.rail > 0 {
                tabs.across(below, [copy(r, c), Side::Rail(bottom + grid.gap)]);
            }
            if r == 0 && grid.rail > 0 {
                let above = Gap {
                    across_x: false,
                    middle: top - half,
                    along: (left, right),
                };
                tabs.across(above, [Side::Rail(top - grid.gap), copy(r, c)]);
            }
        }
    }
}

/// The board's own net list, for every copy, in files that have one.
fn declared_nets(root: Node, copies: usize, stride: i64) -> Vec<String> {
    let nets: Vec<(i64, String)> = root
        .all("net")
        .filter_map(|n| {
            Some((
                n.arg(0)?.integer()?,
                n.arg(1).map(|a| a.text().into_owned()).unwrap_or_default(),
            ))
        })
        .collect();
    let mut out = vec![];
    let mut seen = HashSet::new();
    for copy in 0..copies {
        let names = Names { copy, stride };
        for (number, name) in &nets {
            let number = names.number(*number);
            if seen.insert(number) {
                let name = if number == 0 {
                    String::new()
                } else {
                    format!("{}{name}", prefix(copy))
                };
                out.push(format!("(net {number} {})", ecad_kicad::quote(&name)));
            }
        }
    }
    out
}

fn is_on_edge(shape: Node) -> bool {
    shape
        .get("layer")
        .and_then(|l| l.arg(0))
        .is_some_and(|l| l.text() == "Edge.Cuts")
}

/// The layer that V-score lines are drawn on: KiCad's for comments, as KiKit does.
fn drawing_layer(board: &Board) -> &'static str {
    let has = |name: &str| {
        board
            .layers
            .iter()
            .any(|l| &*l.name == name && l.kind != LayerKind::Edge)
    };
    if has("Cmts.User") || !has("Dwgs.User") {
        "Cmts.User"
    } else {
        "Dwgs.User"
    }
}

/// Whether the outline fills its box, so that straight lines can score it.
fn is_rectangle(outline: &[Polygon], board: Rect) -> bool {
    let area = |ring: &Vec<Point>| {
        let pairs = ring.iter().zip(ring.iter().cycle().skip(1));
        pairs
            .map(|(a, b)| a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64)
            .sum::<f64>()
            .abs()
            / 2.0
    };
    let filled: f64 = outline
        .iter()
        .filter_map(|area_rings| area_rings.first())
        .map(area)
        .sum();
    let size = board.max - board.min;
    filled >= 0.999 * size.x as f64 * size.y as f64
}
