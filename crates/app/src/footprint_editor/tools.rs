//! Drawing on the footprint: pads, lines, arcs, circles, rectangles, polygons and texts. Each tool takes clicks on the
//! grid, shows what it will make as marks, and makes it as one step once it has all its places.

use std::sync::Arc;

use ecad_edit::footprint::{Command, Item, New, next_number, pad_layers};
use ecad_model::*;
use ecad_render::{Mark, Tone};
use gpui::Context;

use crate::{footprint_editor::FootprintEditor, workspace::Workspace};

/// The tools of the footprint editor, in the toolbar's order.
pub(crate) const FOOTPRINT_TOOLS: [&str; 9] = [
    "select",
    "fp-pad",
    "fp-line",
    "fp-arc",
    "fp-circle",
    "fp-rect",
    "fp-poly",
    "fp-text",
    "measure",
];

/// What to do next with a tool of the footprint editor.
pub(crate) fn footprint_tool_note(id: &str, clicked: usize) -> &'static str {
    match (id, clicked) {
        ("fp-pad", _) => "Click where each pad goes. It takes the size of the pad selected last.",
        ("fp-line", 0) => "Click where the line starts.",
        ("fp-line", _) => "Click where it ends. Esc to stop.",
        ("fp-arc", 0) => "Click where the arc starts.",
        ("fp-arc", 1) => "Click a point the arc goes through.",
        ("fp-arc", _) => "Click where the arc ends.",
        ("fp-circle", 0) => "Click the centre.",
        ("fp-circle", _) => "Click a point on the circle.",
        ("fp-rect", 0) => "Click a corner.",
        ("fp-rect", _) => "Click the opposite corner.",
        ("fp-poly", 0) => "Click the corners of the polygon.",
        ("fp-poly", _) => "Click the first corner again, or double-click, to close it.",
        ("fp-text", _) => "Click where the text goes.",
        ("measure", _) => "Click two points.",
        _ => "",
    }
}

impl Workspace {
    /// A click with a drawing tool at a place on the grid. `twice` is a double-click.
    pub(super) fn footprint_tool_clicked(&mut self, at: Point, twice: bool, cx: &mut Context<Self>) {
        let tool = self.tool;
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return;
        };
        let closes = tool == "fp-poly" && editor.points.len() > 2 && (twice || editor.points.first() == Some(&at));
        if !closes && editor.points.last() != Some(&at) {
            editor.points.push(at);
        }
        let points = editor.points.clone();
        let made = match (tool, points.as_slice()) {
            ("fp-pad", [at]) => Some(New::Pad(editor.new_pad(*at))),
            ("fp-text", [at]) => Some(New::Text(editor.new_text(*at))),
            ("fp-line", [a, b]) => Some(New::Shape(editor.new_shape(ShapeKind::Line { start: *a, end: *b }))),
            ("fp-arc", [start, mid, end]) => {
                let arc = Arc3 {
                    start: *start,
                    mid: *mid,
                    end: *end,
                };
                if arc.sweep().is_none() {
                    editor.points.clear();
                    return self.flash("An arc needs three points that are not in a line.", cx);
                }
                Some(New::Shape(editor.new_shape(ShapeKind::Arc(arc))))
            }
            ("fp-circle", [centre, edge]) => {
                let radius = edge.distance(*centre) as Nm;
                Some(New::Shape(editor.new_shape(ShapeKind::Circle {
                    centre: *centre,
                    radius,
                })))
            }
            ("fp-rect", [a, b]) => Some(New::Shape(editor.new_shape(ShapeKind::Rect {
                a: *a,
                b: *b,
                radius: 0,
            }))),
            ("fp-poly", corners) if closes => {
                Some(New::Shape(editor.new_shape(ShapeKind::Polygon(vec![corners.to_vec()]))))
            }
            _ => None,
        };
        let Some(made) = made else { return cx.notify() };
        // A line goes on from where the last one ended.
        editor.points = if tool == "fp-line" { vec![points[1]] } else { vec![] };
        self.edit_footprint_with(&Command::Add(vec![made]), cx);
    }

    /// Takes back the last place clicked. False when there was none.
    pub(super) fn take_back_point(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return false;
        };
        let had = editor.points.pop().is_some();
        cx.notify();
        had
    }

    /// The marks of what a tool will make, from the places clicked to the pointer.
    pub(super) fn drawing_marks(&self, editor: &FootprintEditor) -> Vec<Mark> {
        let Some(pointer) = editor.pointer else { return vec![] };
        let mut points = editor.points.clone();
        points.push(pointer);
        let line = |a: Point, b: Point| Mark::Line(a, b, Tone::Gold);
        let path = |points: &[Point]| points.windows(2).map(|w| line(w[0], w[1])).collect::<Vec<_>>();
        match (self.tool, points.as_slice()) {
            ("fp-pad" | "fp-text", [at]) => vec![Mark::Dot(*at, Tone::Gold)],
            ("fp-line" | "fp-poly", _) => path(&points),
            ("fp-arc", [start, mid, end]) => {
                let arc = Arc3 {
                    start: *start,
                    mid: *mid,
                    end: *end,
                };
                path(&arc.flatten(mm(0.01)))
            }
            ("fp-arc", [a, b]) => vec![line(*a, *b)],
            ("fp-circle", [centre, edge]) => vec![Mark::Ring(*centre, edge.distance(*centre) as Nm, Tone::Gold)],
            ("fp-rect", [a, b]) => {
                let corners = [*a, Point::new(b.x, a.y), *b, Point::new(a.x, b.y), *a];
                path(&corners)
            }
            _ => vec![],
        }
    }
}

impl FootprintEditor {
    /// A pad like the one selected last, or the last in the footprint, of the kind chosen, with the next number.
    fn new_pad(&self, at: Point) -> Pad {
        let pads = &self.history.footprint().pads;
        let selected = self.selection.iter().rev().find_map(|item| match item {
            Item::Pad(n) => pads.get(*n as usize),
            _ => None,
        });
        let like = selected.or(pads.last()).filter(|pad| pad.kind == self.pad_kind);
        let layers = self.history.layers();
        let mut pad = like.cloned().unwrap_or_else(|| first_pad(self.pad_kind, layers));
        pad.at = at;
        pad.number = if self.pad_kind == PadKind::Unplated {
            "".into()
        } else {
            self.next_number.clone()
        };
        pad.src = None;
        pad
    }

    fn new_shape(&self, kind: ShapeKind) -> Shape {
        Shape {
            kind,
            width: line_width(self.layer_kind()),
            style: LineStyle::Solid,
            fill: Fill::None,
            layer: self.layer,
            net: NetId::NONE,
            src: None,
        }
    }

    fn new_text(&self, at: Point) -> Text {
        let size = mm(1.0);
        Text {
            text: "Text".into(),
            at,
            angle: 0.0,
            style: TextStyle {
                size: (size, size),
                thickness: Some(size * 15 / 100),
                bold: false,
                italic: false,
                mirrored: false,
                h: HAlign::Centre,
                v: VAlign::Middle,
                face: None,
            },
            layer: self.layer,
            knockout: false,
            outlines: None,
            visible: true,
            src: None,
        }
    }

    fn layer_kind(&self) -> LayerKind {
        let layers = self.history.layers();
        layers.get(self.layer.0 as usize).map_or(LayerKind::User, |l| l.kind)
    }
}

/// The number after the highest number of the footprint's pads, or 1.
pub(super) fn next_free_number(footprint: &Footprint) -> Arc<str> {
    let numbered = footprint.pads.iter().filter(|p| p.number.parse::<u32>().is_ok());
    let last = numbered.max_by_key(|p| p.number.parse::<u32>().unwrap_or(0));
    last.map_or_else(|| "1".into(), |pad| next_number(&pad.number, 1))
}

/// The width KiCad gives new lines on each kind of layer.
fn line_width(kind: LayerKind) -> Nm {
    match kind {
        LayerKind::Silk => mm(0.12),
        LayerKind::Courtyard => mm(0.05),
        LayerKind::Copper(_) => mm(0.2),
        _ => mm(0.1),
    }
}

/// The pad KiCad makes first of each kind.
fn first_pad(kind: PadKind, layers: &[Layer]) -> Pad {
    let (shape, size, drill) = match kind {
        PadKind::Through => (PadShape::Circle, (mm(1.7), mm(1.7)), Some((mm(1.0), mm(1.0)))),
        PadKind::Unplated => (PadShape::Circle, (mm(1.0), mm(1.0)), Some((mm(1.0), mm(1.0)))),
        _ => (PadShape::RoundRect { ratio: 0.25 }, (mm(1.5), mm(0.6)), None),
    };
    Pad {
        number: "1".into(),
        kind,
        shape,
        at: Point::ZERO,
        angle: 0.0,
        size,
        offset: Point::ZERO,
        drill,
        layers: pad_layers(kind, layers),
        net: NetId::NONE,
        function: None,
        mask_margin: None,
        paste_margin: None,
        paste_ratio: None,
        clearance: None,
        joining: PadJoining::default(),
        src: None,
    }
}

impl Workspace {
    /// What to do next with the tool in hand.
    pub(crate) fn footprint_note(&self) -> &'static str {
        let clicked = self.footprint.open.as_deref().map_or(0, |e| e.points.len());
        footprint_tool_note(self.tool, clicked)
    }
}
