//! `look_at`: a picture of the board or of a sheet, so that the agent sees what it has made.
//!
//! It is drawn as the PDFs are and not as the window is, so it needs no graphics card, and is the same everywhere.

use std::sync::Arc;

use ecad_assist::{StepWords, Tool};
use ecad_documents::{Document, Part};
use ecad_edit::{Item, body};
use ecad_fab::{Options, Program, Progress};
use ecad_model::{Board, Footprint, LayerId, LayerKind, Nm, Point, Rect, Side, to_mm};
use ecad_pdf::{About, BoardLook, SheetLook, page_order};
use ecad_render::Colour;
use serde_json::{Value, json};

use super::{Answer, Known, copper_picture::FINE, given, steps::named};

/// Room round what is asked for.
pub(super) const ROOM: Nm = 3_000_000;
/// Half of what is shown round the middle of a symbol.
const ROUND_SYMBOL: Nm = 25_000_000;

pub(super) fn tool() -> Tool {
    Tool {
        name: "look_at",
        about: "A picture of a sheet or of the board, always from above. copper shows each layer with its nets in \
                colours and named, a grid in mm and what isn't joined.",
        takes: json!({
            "of": { "type": "string", "enum": ["copper", "top", "bottom", "schematic"] },
            "parts": {
                "type": "array", "items": { "type": "string" },
                "description": "Only round these, larger.",
            },
            "area_mm": {
                "type": "array", "items": { "type": "number" },
                "description": "Only this piece: [left, top, right, bottom].",
            },
            "nets": {
                "type": "array", "items": { "type": "string" },
                "description": "Of copper: only these in colour, with what is open of them.",
            },
            "layer": { "type": "string", "description": "Of copper: only this one." },
            "page": { "type": "integer", "description": "Of the schematic." },
        }),
        needs: &["of"],
        changes: false,
        words: StepWords {
            running: "Looking at",
            done: "Looked at",
            failed: "Couldn't look at",
            what: |given| {
                let all = match given["of"].as_str() {
                    Some("schematic") => "the schematic",
                    Some("bottom") => "the bottom of the board",
                    Some("copper") => "the copper",
                    _ => "the board",
                };
                named(given, "parts", all)
            },
        },
    }
}

pub(super) fn answer(known: &Known, given: &Value) -> Result<Answer, String> {
    let parts = given::names(given, "parts");
    match given["of"].as_str() {
        Some("top") => board(known, Side::Top, board_piece(known, given, &parts)?),
        Some("bottom") => board(known, Side::Bottom, board_piece(known, given, &parts)?),
        Some("copper") => super::copper_picture::answer(known, given),
        Some("schematic") => sheet(known, given["page"].as_u64(), &parts),
        _ => Err("Say what to look at in of: copper, top, bottom or schematic.".to_owned()),
    }
}

/// The piece of the board that was asked for.
fn board_piece(known: &Known, given: &Value, parts: &[String]) -> Result<Rect, String> {
    match area(given)? {
        Some(area) => Ok(area),
        None => Ok(piece(known, parts)?.grown(ROOM)),
    }
}

/// The piece given by its left, top, right and bottom.
pub(super) fn area(given: &Value) -> Result<Option<Rect>, String> {
    if given["area_mm"].is_null() {
        return Ok(None);
    }
    let sides: Option<Vec<f64>> = given["area_mm"]
        .as_array()
        .and_then(|all| all.iter().map(Value::as_f64).collect());
    match sides.as_deref() {
        Some(&[left, top, right, bottom]) if right - left >= 1. && bottom - top >= 1. && right.max(bottom) < 2000. => {
            Ok(Some(Rect::around([Point::mm(left, top), Point::mm(right, bottom)])))
        }
        _ => Err("area_mm takes [left, top, right, bottom] in mm, at least 1 mm each way.".to_owned()),
    }
}

fn board(known: &Known, side: Side, piece: Rect) -> Result<Answer, String> {
    let board = &known.design.board;
    if !known.design.has_board {
        return Err("There's no board yet. Call update_board first.".to_owned());
    }
    let kinds = |layer: LayerId| kind_colour(board, layer, side).is_some();
    let look = BoardLook {
        layers: (0..board.layers.len().min(128))
            .map(|i| LayerId(i as u8))
            .filter(|layer| kinds(*layer))
            .collect(),
        together: true,
        fit: false,
        frame: false,
        piece: Some(piece),
        colours: Some(
            (0..board.layers.len().min(128))
                .map(|i| kind_colour(board, LayerId(i as u8), side).unwrap_or([0., 0., 0., 1.]))
                .collect(),
        ),
        options: Options::new("", program()),
        file: String::new(),
    };
    let pdf =
        ecad_pdf::board(&without_values(board), &look, &About::default(), &Progress::default()).ok_or("Stopped.")??;
    let picture = Document::from_bytes(pdf, &known.stop)?.picture_within(FINE, 1, None, &known.stop)?;
    let wide = to_mm(piece.max.x - piece.min.x);
    let text = format!(
        "x {:.1} to {:.1} mm from left to right, y {:.1} to {:.1} mm from top to bottom, {:.1} dots for each mm. \
         Copper is orange, silkscreen black, the bodies of parts blue, the edge red.",
        to_mm(piece.min.x),
        to_mm(piece.max.x),
        to_mm(piece.min.y),
        to_mm(piece.max.y),
        f64::from(picture.width) / wide,
    );
    Ok(Answer {
        text,
        pictures: vec![picture.png],
        ..Answer::default()
    })
}

/// The values that footprints write beside their parts for a drawing lie over each other and over the names.
fn without_values(board: &Board) -> Board {
    let is_fab = |layer: LayerId| {
        let layer = board.layers.get(layer.0 as usize);
        layer.is_some_and(|layer| layer.kind == LayerKind::Fab)
    };
    let part = |part: &Arc<Footprint>| {
        let mut part = Footprint::clone(part);
        for property in &mut part.properties {
            property.text.take_if(|text| is_fab(text.layer));
        }
        Arc::new(part)
    };
    Board {
        footprints: Arc::new(board.footprints.iter().map(part).collect()),
        ..board.clone()
    }
}

/// A picture doesn't say who made it, but the drawing asks.
pub(super) fn program() -> Program {
    Program {
        vendor: String::new(),
        name: String::new(),
        version: String::new(),
    }
}

/// What a layer is drawn in when one side is looked at, on white. `None` leaves it out.
fn kind_colour(board: &Board, layer: LayerId, side: Side) -> Option<Colour> {
    let layer = &board.layers[layer.0 as usize];
    match layer.kind {
        LayerKind::Edge => Some([0.85, 0.1, 0.1, 1.0]),
        _ if layer.side != side => None,
        LayerKind::Copper(_) => Some([1.0, 0.78, 0.5, 1.0]),
        LayerKind::Silk => Some([0.0, 0.0, 0.0, 1.0]),
        LayerKind::Fab => Some([0.35, 0.5, 0.95, 1.0]),
        _ => None,
    }
}

/// The box round some parts, or without any round the board, or round all parts while that has no edge.
pub(super) fn piece(known: &Known, parts: &[String]) -> Result<Rect, String> {
    let board = &known.design.board;
    let around = |boxes: &mut dyn Iterator<Item = Rect>| boxes.reduce(Rect::union).filter(|all| !all.is_empty());
    if !parts.is_empty() {
        let all: Result<Vec<usize>, String> = parts.iter().map(|name| known.part(name)).collect();
        let mut boxes = all?.into_iter().map(|part| body(board, Item::Footprint(part as u32)));
        return around(&mut boxes).ok_or_else(|| "There's nothing to see of these parts.".to_owned());
    }
    let is_edge = |shape: LayerId| {
        board
            .layers
            .get(shape.0 as usize)
            .is_some_and(|l| l.kind == LayerKind::Edge)
    };
    let edges = board
        .shapes
        .iter()
        .enumerate()
        .filter(|(_, shape)| is_edge(shape.layer));
    let mut edges = edges.map(|(at, _)| body(board, Item::Shape(at as u32)));
    let mut all = (0..board.footprints.len()).map(|part| body(board, Item::Footprint(part as u32)));
    around(&mut edges)
        .or_else(|| around(&mut all))
        .ok_or_else(|| "The board is empty.".to_owned())
}

fn sheet(known: &Known, page: Option<u64>, parts: &[String]) -> Result<Answer, String> {
    let design = &known.design;
    if design.schematic.sheets.iter().all(|sheet| sheet.symbols.is_empty()) {
        return Err("There's no schematic. The nets on the board say what each part is for.".to_owned());
    }
    let order = page_order(&design.schematic);
    let (at, part) = match parts {
        [] => (page.unwrap_or(1).saturating_sub(1) as usize, None),
        parts => {
            let (instance, part) = round_symbols(known, parts)?;
            let at = order.iter().position(|of| *of == instance);
            (at.ok_or("There's no such sheet.")?, Some(part))
        }
    };
    let look = SheetLook {
        style: design.sheet_style.clone(),
        theme: None,
    };
    let made = ecad_pdf::schematic(
        &design.schematic,
        &design.nets,
        &look,
        &About::default(),
        &Progress::default(),
    );
    let pdf = Document::from_bytes(made.ok_or("Stopped.")??, &known.stop)?;
    let picture = pdf.picture(at + 1, part, &known.stop)?;
    let name = order
        .get(at)
        .map_or_else(String::new, |instance| design.sheet_name(*instance).to_string());
    Ok(Answer {
        text: format!("Page {} of {}: {name}.", at + 1, pdf.page_count()),
        pictures: vec![picture.png],
        ..Answer::default()
    })
}

/// The sheet that has the first of some parts, and the part of its page round all of them that are on it.
fn round_symbols(known: &Known, parts: &[String]) -> Result<(usize, Part), String> {
    let design = &known.design;
    let mut found = None;
    let mut area: Option<Rect> = None;
    for name in parts {
        let uses = design.facts.symbols.get(&**name);
        let uses = uses.ok_or_else(|| format!("There's no part {name} in the schematic."))?;
        for (instance, _) in uses {
            let on = *found.get_or_insert(*instance);
            let symbol = known.symbol(name).filter(|_| on == *instance);
            let round = symbol.map(|symbol| Rect::around([symbol.place.at]).grown(ROUND_SYMBOL));
            area = area.into_iter().chain(round).reduce(Rect::union);
        }
    }
    let (instance, area) = found.zip(area).ok_or("There's nothing to see of these parts.")?;
    let sheet = &design.schematic.sheets[design.schematic.instances[instance].sheet];
    let (wide, high) = ecad_nets::paper(&sheet.title.paper);
    let share = |at: Nm, of: Nm| (at as f32 / of.max(1) as f32).clamp(0.0, 1.0);
    let part = Part {
        left: share(area.min.x, wide),
        top: share(area.min.y, high),
        right: share(area.max.x, wide),
        bottom: share(area.max.y, high),
    };
    Ok((instance, part))
}
