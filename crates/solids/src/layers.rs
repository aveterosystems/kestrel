//! The board's body, its outer copper and its silkscreen, as areas raised between the heights of their layers.

use ecad_fab::{Options, body, covered};
use ecad_model::{Board, LayerId, LayerKind, Polygon, Side};
use ecad_render::three::Stack;
use ecad_step::{Colour, Part, Writer};

use crate::frame::Frame;

/// Bare copper, as the 3D view shows it without a finish.
const COPPER: Colour = [0.72, 0.45, 0.2, 1.0];
/// How thick printing is, in millimetres. Files give no figure for it.
const SILK: f64 = 0.01;

/// Adds the body to the part. A note when the board has no closed outline.
pub(crate) fn add_body(writer: &mut Writer, part: Part, board: &Board, stack: &Stack, frame: &Frame) -> Option<String> {
    let [top, bottom] = stack.laminate().map(|z| frame.z(z));
    let areas = body(board, &options());
    let mut any = false;
    for area in &areas {
        any |= writer.prism(part, stack.mask[0], &rings(area, frame), [bottom, top]);
    }
    (!any).then(|| "The board has no closed outline, so it has no body.".to_owned())
}

/// Adds the copper of the outer layers to the part.
pub(crate) fn add_copper(writer: &mut Writer, part: Part, board: &Board, stack: &Stack, frame: &Frame) {
    let last = stack.copper.len().saturating_sub(1);
    let outer = [
        (stack.copper.first(), 0),
        (stack.copper.last().filter(|_| last > 0), last),
    ];
    for (layer, i) in outer {
        let Some(&layer) = layer else { continue };
        let [top, bottom] = stack.copper_at(i).map(|z| frame.z(z));
        raise(writer, part, board, layer, COPPER, [bottom, top], frame);
    }
}

/// Adds the silkscreen of both sides to the part, on the faces of the board.
pub(crate) fn add_silk(writer: &mut Writer, part: Part, board: &Board, stack: &Stack, frame: &Frame) {
    let [top, bottom] = stack.faces().map(|z| frame.z(z));
    for (i, layer) in board.layers.iter().enumerate().take(128) {
        if layer.kind != LayerKind::Silk {
            continue;
        }
        let (z, colour) = match layer.side {
            Side::Bottom => ([bottom - SILK, bottom], stack.silk[1]),
            Side::Top | Side::Inner => ([top, top + SILK], stack.silk[0]),
        };
        raise(writer, part, board, LayerId(i as u8), colour, z, frame);
    }
}

fn raise(writer: &mut Writer, part: Part, board: &Board, layer: LayerId, colour: Colour, z: [f64; 2], frame: &Frame) {
    for area in covered(board, layer, &options()) {
        writer.prism(part, colour, &rings(&area, frame), z);
    }
}

fn rings(area: &Polygon, frame: &Frame) -> Vec<Vec<[f64; 2]>> {
    area.iter()
        .map(|ring| ring.iter().map(|p| frame.point(*p)).collect())
        .collect()
}

/// What the files of a board maker would show, which is what goes on the layers.
fn options() -> Options {
    let program = ecad_fab::Program {
        vendor: String::new(),
        name: String::new(),
        version: String::new(),
    };
    Options::new("", program)
}
