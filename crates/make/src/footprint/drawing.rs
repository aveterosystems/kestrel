//! What is drawn round the pads, by KiCad's library convention:
//!
//! - F5.1: silkscreen of 0.12 mm that shows the body, keeps off the pads and marks pin 1
//! - F5.2: the body on the fabrication layer in lines of 0.1 mm, with pin 1 at a cut corner, the reference inside it
//!   and the value below
//! - F5.3: a closed courtyard in lines of 0.05 mm on a grid of 0.01 mm
//!
//! How far apart things are is as in KiCad's footprint generator, `src/kilibs/config/global_configs/config_KLCv3.0.yaml`.

use ecad_model::{Fill, Footprint, HAlign, Layer, LayerId, Point, Shape, ShapeKind, Text, TextStyle, VAlign, mm};

use super::{
    Package, exact, layer,
    marks::{bracket, triangle},
    pads::{Pad, courtyard_of},
};

pub(super) const SILK: f64 = 0.12;
/// Between silkscreen and pads.
const SILK_TO_PAD: f64 = 0.2;
/// From the edge of the body to the middle of the silkscreen round it.
pub(super) const SILK_TO_BODY: f64 = 0.11;
const SHORTEST_SILK: f64 = 0.2;
const FAB: f64 = 0.1;
/// Between silkscreen and the edge of the board.
const SILK_TO_EDGE: f64 = 0.1;
/// The letters at the line of the board's edge, as in KiCad's footprints of USB sockets.
const EDGE_LETTERS: f64 = 0.5;
const COURTYARD: f64 = 0.05;
/// Letters, and how thick they are for their height.
const LETTERS: f64 = 1.;
const THICKNESS: f64 = 0.15;

/// Left, top, right and bottom.
pub(super) type Edges = [f64; 4];
/// From one point to another.
pub(super) type Line = [[f64; 2]; 2];

/// The drawings of a footprint, in millimetres from the middle of its body.
pub(super) struct Drawing {
    body: Edges,
    courtyard: Edges,
    silk: Vec<Line>,
    /// The mark of pin 1, unless both ends are the same.
    mark: Option<[[f64; 2]; 3]>,
    /// The middle of pad 1.
    first: Option<[f64; 2]>,
    /// The line that the board ends at.
    edge: Option<Line>,
}

impl Drawing {
    /// `origin` is where the footprint is held, which the grid of the courtyard goes by. `edge` is where that of the
    /// board is, along x or y.
    pub fn new(
        package: &Package,
        [width, height]: [f64; 2],
        pads: &[Pad],
        origin: [f64; 2],
        edge: Option<(usize, f64)>,
    ) -> Self {
        let body = [-width / 2., -height / 2., width / 2., height / 2.];
        let courtyard = courtyard(package, body, pads, origin);
        let two_ends = package.style.has_two_ends();
        let is_marked = !two_ends || package.polarised;
        let first = pads.iter().find(|pad| is_marked && !pad.number.is_empty());
        Self {
            body,
            courtyard,
            silk: match first {
                Some(first) if two_ends => bracket(body, first),
                _ => body_lines(body, pads, edge),
            },
            mark: first
                .filter(|_| !two_ends)
                .and_then(|first| triangle(body, courtyard, first, pads)),
            first: first.map(|pad| pad.at),
            edge: edge.map(|(axis, at)| match axis {
                0 => [[at, body[1]], [at, body[3]]],
                _ => [[body[0], at], [body[2], at]],
            }),
        }
    }

    pub fn put_into(&self, footprint: &mut Footprint, layers: &[Layer]) {
        let [silk, fab, courtyard] = ["F.SilkS", "F.Fab", "F.CrtYd"].map(|name| layer(layers, name));
        let lines = self.silk.iter().map(|[from, to]| ShapeKind::Line {
            start: point(*from),
            end: point(*to),
        });
        footprint.shapes.extend(lines.map(|kind| shape(kind, silk, SILK)));
        if let Some(mark) = self.mark {
            let kind = ShapeKind::Polygon(vec![mark.map(point).to_vec()]);
            footprint.shapes.push(Shape {
                fill: Fill::Solid,
                ..shape(kind, silk, SILK)
            });
        }
        let [left, top, right, bottom] = self.courtyard;
        let kind = ShapeKind::Rect {
            a: point([left, top]),
            b: point([right, bottom]),
            radius: 0,
        };
        footprint.shapes.push(shape(kind, courtyard, COURTYARD));
        let kind = ShapeKind::Polygon(vec![self.body_outline().into_iter().map(point).collect()]);
        footprint.shapes.push(shape(kind, fab, FAB));

        for property in &mut footprint.properties {
            let Some(text) = &mut property.text else { continue };
            match &*property.name {
                "Reference" => text.at = point([0., top - LETTERS]),
                "Value" => text.at = point([0., bottom + LETTERS]),
                _ => {}
            }
        }
        footprint.texts.push(self.reference(fab));
        if let Some([start, end]) = self.edge {
            let on = layer(layers, "Dwgs.User");
            let kind = ShapeKind::Line {
                start: point(start),
                end: point(end),
            };
            footprint.shapes.push(shape(kind, on, FAB));
            // On the side of the board, along the line.
            let middle = [0, 1].map(|axis| {
                let at = (start[axis] + end[axis]) / 2.;
                at - at.signum() * if at == 0. { 0. } else { EDGE_LETTERS }
            });
            let angle = if start[0] == end[0] { 90. } else { 0. };
            let words = letters("PCB Edge", point(middle), EDGE_LETTERS, on);
            footprint.texts.push(Text { angle, ..words });
        }
    }

    /// The reference in the middle of the body, for the assembly drawing.
    fn reference(&self, layer: LayerId) -> Text {
        // Four letters fit on the body, unless that would make them smaller than KLC lets them be.
        let size = ((self.body[2] - self.body[0]) / 4.).clamp(0.5, LETTERS);
        letters("${REFERENCE}", Point::ZERO, size, layer)
    }

    /// The body, with the corner next to pin 1 cut off.
    fn body_outline(&self) -> Vec<[f64; 2]> {
        let [left, top, right, bottom] = self.body;
        let cut = ((right - left).min(bottom - top) / 4.).min(1.);
        let corners = [[left, top], [right, top], [right, bottom], [left, bottom]];
        let Some(first) = self.first else {
            return corners.to_vec();
        };
        let far = |corner: &[f64; 2]| (corner[0] - first[0]).hypot(corner[1] - first[1]);
        let nearest = (0..4).min_by(|a, b| far(&corners[*a]).total_cmp(&far(&corners[*b])));
        let mut outline = vec![];
        for (n, corner) in corners.into_iter().enumerate() {
            if Some(n) != nearest {
                outline.push(corner);
                continue;
            }
            let along = |to: [f64; 2]| [0, 1].map(|axis| corner[axis] + (to[axis] - corner[axis]).clamp(-cut, cut));
            outline.push(along(corners[(n + 3) % 4]));
            outline.push(along(corners[(n + 1) % 4]));
        }
        outline
    }
}

fn letters(text: &str, at: Point, size: f64, layer: LayerId) -> Text {
    Text {
        text: text.into(),
        at,
        angle: 0.,
        layer,
        style: TextStyle {
            size: (exact(size), exact(size)),
            thickness: Some(exact(size * THICKNESS)),
            bold: false,
            italic: false,
            mirrored: false,
            h: HAlign::Centre,
            v: VAlign::Middle,
            face: None,
        },
        room: None,
        knockout: false,
        outlines: None,
        visible: true,
        src: None,
    }
}

/// Body and pads with the room round them that others keep out of.
// shortcut: a rectangle, where KiCad follows body and pads, so the corners of a QFP are lost to other parts, follow the
// outline once boards need that room.
fn courtyard(package: &Package, body: Edges, pads: &[Pad], origin: [f64; 2]) -> Edges {
    let excess = courtyard_of(package);
    let all = pads.iter().map(Pad::edges).fold(body, |all, edges| {
        [
            all[0].min(edges[0]),
            all[1].min(edges[1]),
            all[2].max(edges[2]),
            all[3].max(edges[3]),
        ]
    });
    let out = |length: f64| (length * 100. - 1e-6).ceil() / 100.;
    let low = |axis: usize| origin[axis] - out(origin[axis] - all[axis] + excess);
    let high = |axis: usize| origin[axis] + out(all[axis + 2] - origin[axis] + excess);
    [low(0), low(1), high(0), high(1)]
}

fn shape(kind: ShapeKind, on: LayerId, width: f64) -> Shape {
    Shape {
        kind,
        width: mm(width),
        style: Default::default(),
        fill: Default::default(),
        layer: on,
        net: Default::default(),
        src: None,
    }
}

fn point([x, y]: [f64; 2]) -> Point {
    Point::new(exact(x), exact(y))
}

/// The edges of a pad with room for silkscreen beside it.
pub(super) fn kept_clear(pad: &Pad) -> Edges {
    let room = SILK_TO_PAD + SILK / 2.;
    let [left, top, right, bottom] = pad.edges();
    [left - room, top - room, right + room, bottom + room]
}

/// The outline of the body, without what is too near to a pad or past the edge of the board.
fn body_lines([left, top, right, bottom]: Edges, pads: &[Pad], edge: Option<(usize, f64)>) -> Vec<Line> {
    let out = SILK_TO_BODY;
    let [left, top, right, bottom] = [left - out, top - out, right + out, bottom + out];
    let past = edge.map(|(axis, at)| {
        let from = at - at.signum() * (SILK_TO_EDGE + SILK / 2.);
        let mut past = [f64::MIN, f64::MIN, f64::MAX, f64::MAX];
        past[if at > 0. { axis } else { axis + 2 }] = from;
        past
    });
    let clear: Vec<Edges> = pads.iter().map(kept_clear).chain(past).collect();
    let mut lines = vec![];
    // Lines along x at a y, then along y at an x.
    for (axis, level, from, to) in [
        (0, top, left, right),
        (0, bottom, left, right),
        (1, left, top, bottom),
        (1, right, top, bottom),
    ] {
        let mut taken: Vec<[f64; 2]> = clear
            .iter()
            .filter(|edges| edges[1 - axis] < level && level < edges[3 - axis])
            .map(|edges| [edges[axis], edges[axis + 2]])
            .collect();
        taken.sort_by(|a, b| a[0].total_cmp(&b[0]));
        taken.push([to, to]);
        let mut at = from;
        for [start, end] in taken {
            let end_of_line = start.min(to);
            if end_of_line - at >= SHORTEST_SILK {
                let place = |along: f64| if axis == 0 { [along, level] } else { [level, along] };
                lines.push([place(at), place(end_of_line)]);
            }
            at = at.max(end);
        }
    }
    lines
}
