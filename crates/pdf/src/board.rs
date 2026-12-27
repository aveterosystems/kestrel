//! A board as a PDF, for assembly and fabrication drawings: chosen layers each on a page or all on one, with the outline
//! of the board on every page, the bottom seen from below, full size or as large as the paper allows.

use std::sync::Arc;

use ecad_fab::{Drawn, Options, Progress, drawing, holes};
use ecad_model::{Board, LayerId, LayerKind, Point, Rect, Schematic, Sheet, SheetInstance, Side};
use ecad_nets::Nets;
use ecad_render::{Colour, SheetPrint, SheetStyle};
use krilla::{Document, page::Page};

use crate::{
    About,
    ink::draw,
    letters::Fonts,
    schematic::{draw_marks, paper},
    shapes::{Place, drawn},
};

/// The paper around a board that is made to fit, on each side.
const MARGIN: f64 = 20_000_000.0;
/// Room left at the bottom for the title block.
const TITLE_BLOCK: f64 = 30_000_000.0;
const BLACK: Colour = [0.0, 0.0, 0.0, 1.0];
const PAPER: Colour = [1.0, 1.0, 1.0, 1.0];

/// How a board is drawn on paper.
#[derive(Clone, Debug)]
pub struct BoardLook {
    /// The layers to draw. The outline of the board is on every page as well.
    pub layers: Vec<LayerId>,
    /// All layers on one page, rather than each on a page of its own.
    pub together: bool,
    /// As large as the paper allows, rather than full size.
    pub fit: bool,
    /// The frame and the title block of the sheet the board is drawn on.
    pub frame: bool,
    /// Only this piece of the board, on a page of just its size and always seen from above, so that every place on it is
    /// known. It takes the place of `fit`, and leaves no room for a frame.
    pub piece: Option<Rect>,
    /// The colour of each layer by its place on the board, or `None` for black on white.
    pub colours: Option<Vec<Colour>>,
    /// What the Gerber files are made with, such as whether the mask covers vias.
    pub options: Options,
    /// The name of the board's file, for the title block.
    pub file: String,
}

impl BoardLook {
    /// The layers of each page, from the bottom up.
    pub fn pages(&self, board: &Board) -> Vec<Vec<LayerId>> {
        let edge = board.layers.iter().position(|l| l.kind == LayerKind::Edge);
        let edge = edge.map(|i| LayerId(i as u8));
        let mut chosen: Vec<LayerId> = self.layers.iter().copied().filter(|&l| Some(l) != edge).collect();
        let with_edge = |mut layers: Vec<LayerId>| {
            layers.extend(edge);
            layers
        };
        match (self.together, chosen.is_empty()) {
            (_, true) => vec![with_edge(vec![])],
            (true, false) => {
                chosen.sort_by_key(|&l| depth(board, l));
                vec![with_edge(chosen)]
            }
            // Pages come in the order the layers were given.
            (false, false) => chosen.into_iter().map(|l| with_edge(vec![l])).collect(),
        }
    }
}

/// The PDF of a board, taking a step of `progress` for each page. `None` when it was stopped.
pub fn board(board: &Board, look: &BoardLook, about: &About, progress: &Progress) -> Option<Result<Vec<u8>, String>> {
    let sheet = title_sheet(board, &look.file);
    let mut document = Document::new();
    let fonts = Fonts::new();
    let holes = holes(board);
    for layers in look.pages(board) {
        if progress.is_stopped() {
            return None;
        }
        let size = look.piece.map_or(sheet.paper, |piece| {
            (piece.max.x - piece.min.x, piece.max.y - piece.min.y)
        });
        let Some(settings) = paper(size) else { continue };
        let mut page = document.start_page_with(settings);
        draw_page(&mut page, board, &layers, look, &sheet, &holes, &fonts);
        page.finish();
        progress.step();
    }
    document.set_metadata(about.metadata());
    Some(
        document
            .finish()
            .map_err(|error| format!("Couldn't create the PDF: {error:?}.")),
    )
}

fn draw_page(
    page: &mut Page,
    board: &Board,
    layers: &[LayerId],
    look: &BoardLook,
    sheet: &SheetPrint,
    holes: &[Drawn],
    fonts: &Fonts,
) {
    let mut surface = page.surface();
    if look.frame {
        // The frame of a light theme is too faint on paper, so it is black either way.
        draw_marks(&mut surface, &sheet.marks, None, fonts);
    }
    let drawings: Vec<(LayerId, Vec<(Drawn, bool)>)> =
        layers.iter().map(|&l| (l, drawing(board, l, &look.options))).collect();
    let mirror = layers.iter().all(|&l| {
        let layer = &board.layers[l.0 as usize];
        layer.side == Side::Bottom || layer.kind == LayerKind::Edge
    }) && layers.iter().any(|&l| board.layers[l.0 as usize].side == Side::Bottom);
    let place = match look.piece {
        Some(piece) => Place {
            shift: [-piece.min.x as f64, -piece.min.y as f64],
            ..Place::SAME
        },
        None => placing(board, &drawings, sheet.paper, look, mirror),
    };
    for (layer, marks) in &drawings {
        let colour = look.colours.as_ref().and_then(|c| c.get(layer.0 as usize));
        let colour = colour.map_or(BLACK, |&[r, g, b, _]| [r, g, b, 1.0]);
        for (mark, clear) in marks {
            // shortcut: what takes away is painted in the colour of the paper, which also hides layers below it on a
            // page of several; cut it out of the layer's own areas once a drawing needs that
            let colour = if *clear { PAPER } else { colour };
            if let Some(shape) = drawn(mark, &place) {
                draw(&mut surface, &shape, colour);
            }
        }
    }
    let has_copper = layers
        .iter()
        .any(|&l| matches!(board.layers[l.0 as usize].kind, LayerKind::Copper(_)));
    for hole in holes.iter().filter(|_| has_copper) {
        if let Some(shape) = drawn(hole, &place) {
            draw(&mut surface, &shape, PAPER);
        }
    }
    surface.finish();
}

/// Where the board goes on the paper: where it is on its sheet when it is full size and seen from above, and in the
/// middle otherwise.
fn placing(
    board: &Board,
    drawings: &[(LayerId, Vec<(Drawn, bool)>)],
    (w, h): (ecad_model::Nm, ecad_model::Nm),
    look: &BoardLook,
    mirror: bool,
) -> Place {
    if !look.fit && !mirror {
        return Place::SAME;
    }
    let bounds = bounds(board, drawings);
    if bounds.is_empty() {
        return Place::SAME;
    }
    let (bw, bh) = (
        (bounds.max.x - bounds.min.x) as f64,
        (bounds.max.y - bounds.min.y) as f64,
    );
    let below = if look.frame { TITLE_BLOCK } else { 0.0 };
    let (room_w, room_h) = (w as f64 - 2.0 * MARGIN, h as f64 - 2.0 * MARGIN - below);
    let scale = if look.fit {
        (room_w / bw.max(1.0)).min(room_h / bh.max(1.0)).max(1e-3)
    } else {
        1.0
    };
    let middle = [
        (bounds.min.x + bounds.max.x) as f64 / 2.0,
        (bounds.min.y + bounds.max.y) as f64 / 2.0,
    ];
    let sign = if mirror { -1.0 } else { 1.0 };
    Place {
        scale,
        mirror,
        shift: [
            w as f64 / 2.0 - sign * middle[0] * scale,
            (h as f64 - below) / 2.0 - middle[1] * scale,
        ],
    }
}

/// The box around the outline of the board, or around all that is drawn when it has none.
fn bounds(board: &Board, drawings: &[(LayerId, Vec<(Drawn, bool)>)]) -> Rect {
    let is_edge = |l: &LayerId| board.layers[l.0 as usize].kind == LayerKind::Edge;
    let edge: Vec<_> = drawings.iter().filter(|(l, _)| is_edge(l)).collect();
    let chosen = if edge.iter().any(|(_, marks)| !marks.is_empty()) {
        edge
    } else {
        drawings.iter().collect()
    };
    let points = chosen
        .into_iter()
        .flat_map(|(_, marks)| marks)
        .flat_map(|(mark, _)| match mark {
            Drawn::Line { start, end, .. } => vec![*start, *end],
            Drawn::Arc { arc, .. } => arc.flatten(10_000),
            Drawn::Area(rings) => rings.concat(),
        });
    Rect::around(points.collect::<Vec<Point>>())
}

/// Layers further down come first, so that those above lie over them.
fn depth(board: &Board, id: LayerId) -> (u8, i32) {
    let layer = &board.layers[id.0 as usize];
    let side = match (layer.side, layer.kind) {
        (_, LayerKind::Edge) => 4,
        (Side::Bottom, _) => 0,
        (Side::Inner, _) => 1,
        (Side::Top, _) => 2,
    };
    // Copper inside goes from the bottom up.
    let order = if matches!(layer.kind, LayerKind::Copper(_)) {
        -i32::from(id.0)
    } else {
        i32::from(id.0)
    };
    (side, order)
}

/// The sheet a board is drawn on, with the title block of the board.
fn title_sheet(board: &Board, file: &str) -> SheetPrint {
    let sheet = Sheet {
        file: file.into(),
        title: board.title.clone(),
        ..Default::default()
    };
    let schematic = Schematic {
        sheets: Arc::new(vec![Arc::new(sheet)]),
        instances: Arc::new(vec![SheetInstance {
            sheet: 0,
            parent: None,
            name: "".into(),
            path: "/".into(),
            page: "1".into(),
        }]),
        variables: board.variables.clone(),
        ..Default::default()
    };
    let nets = Arc::new(Nets::build(&schematic));
    let empty = SheetPrint {
        paper: (0, 0),
        marks: vec![],
        links: vec![],
    };
    SheetPrint::new(&schematic, 0, &nets, SheetStyle::default()).unwrap_or(empty)
}
