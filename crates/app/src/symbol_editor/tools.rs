//! Drawing on the symbol: pins, lines, arcs, circles, rectangles, polygons and texts. Each tool takes clicks on the
//! grid, shows what it will make as marks, and makes it as one step in the unit and body style on show.

use ecad_edit::symbol::{Command, New, next_free_number};
use ecad_model::*;
use ecad_render::{Mark, Tone};
use gpui::Context;

use crate::{symbol_editor::SymbolEditor, workspace::Workspace};

/// The tools of the symbol editor, in the toolbar's order.
pub(crate) const SYMBOL_TOOLS: [&str; 9] = [
    "select",
    "sym-pin",
    "sym-line",
    "sym-arc",
    "sym-circle",
    "sym-rect",
    "sym-poly",
    "sym-text",
    "measure",
];

/// The usual letter height of symbols: 50 mil.
const LETTERS: Nm = 1_270_000;

/// What to do next with a tool of the symbol editor.
fn symbol_tool_note(id: &str, clicked: usize) -> &'static str {
    match (id, clicked) {
        ("sym-pin", _) => "Click where each pin's end goes. Its type and way are in the panel.",
        ("sym-line", 0) => "Click where the line starts.",
        ("sym-line", _) => "Click where it ends. Esc to stop.",
        ("sym-arc", 0) => "Click where the arc starts.",
        ("sym-arc", 1) => "Click a point the arc goes through.",
        ("sym-arc", _) => "Click where the arc ends.",
        ("sym-circle", 0) => "Click the centre.",
        ("sym-circle", _) => "Click a point on the circle.",
        ("sym-rect", 0) => "Click a corner.",
        ("sym-rect", _) => "Click the opposite corner.",
        ("sym-poly", 0) => "Click the corners of the polygon.",
        ("sym-poly", _) => "Click the first corner again, or double-click, to close it.",
        ("sym-text", _) => "Click where the text goes.",
        ("measure", _) => "Click two points.",
        _ => "",
    }
}

impl Workspace {
    /// A click with a drawing tool at a place on the grid. `twice` is a double-click.
    pub(super) fn symbol_tool_clicked(&mut self, at: Point, twice: bool, cx: &mut Context<Self>) {
        let tool = self.tool;
        let Some(editor) = self.symbol.open.as_deref_mut() else {
            return;
        };
        let closes = tool == "sym-poly" && editor.points.len() > 2 && (twice || editor.points.first() == Some(&at));
        if !closes && editor.points.last() != Some(&at) {
            editor.points.push(at);
        }
        let points = editor.points.clone();
        let shape = |kind| New::Shape(new_shape(kind));
        let made = match (tool, points.as_slice()) {
            ("sym-pin", [at]) => New::Pin(editor.new_pin(*at)),
            ("sym-text", [at]) => New::Text(new_text(*at)),
            ("sym-line", [a, b]) => shape(ShapeKind::Line { start: *a, end: *b }),
            ("sym-arc", [start, mid, end]) => {
                let arc = Arc3 {
                    start: *start,
                    mid: *mid,
                    end: *end,
                };
                if arc.sweep().is_none() {
                    editor.points.clear();
                    return self.flash("An arc needs three points that are not in a line.", cx);
                }
                shape(ShapeKind::Arc(arc))
            }
            ("sym-circle", [centre, edge]) => shape(ShapeKind::Circle {
                centre: *centre,
                radius: edge.distance(*centre) as Nm,
            }),
            ("sym-rect", [a, b]) => shape(ShapeKind::Rect {
                a: *a,
                b: *b,
                radius: 0,
            }),
            ("sym-poly", corners) if closes => {
                let mut corners = corners.to_vec();
                corners.push(corners[0]);
                shape(ShapeKind::Polygon(vec![corners]))
            }
            _ => return cx.notify(),
        };
        // A line goes on from where the last one ended.
        editor.points = if tool == "sym-line" { vec![points[1]] } else { vec![] };
        let (unit, body) = (editor.unit, editor.body);
        self.edit_symbol_with(
            &Command::Add {
                unit,
                body,
                new: vec![made],
            },
            cx,
        );
    }

    /// Takes back the last place clicked. False when there was none.
    pub(super) fn take_back_symbol_point(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(editor) = self.symbol.open.as_deref_mut() else {
            return false;
        };
        let had = editor.points.pop().is_some();
        cx.notify();
        had
    }

    /// The marks of what a tool will make, from the places clicked to the pointer.
    pub(super) fn symbol_drawing_marks(&self, editor: &SymbolEditor) -> Vec<Mark> {
        let Some(pointer) = editor.pointing.pointer else {
            return vec![];
        };
        let mut points = editor.points.clone();
        points.push(pointer);
        let line = |a: Point, b: Point| Mark::Line(a, b, Tone::Gold);
        let path = |points: &[Point]| points.windows(2).map(|w| line(w[0], w[1])).collect::<Vec<_>>();
        match (self.tool, points.as_slice()) {
            ("sym-pin", [at]) => {
                let pin = editor.new_pin(*at);
                vec![Mark::Dot(*at, Tone::Gold), line(*at, pin_inner_end(&pin))]
            }
            ("sym-text", [at]) => vec![Mark::Dot(*at, Tone::Gold)],
            ("sym-line" | "sym-poly", _) => path(&points),
            ("sym-arc", [start, mid, end]) => {
                let arc = Arc3 {
                    start: *start,
                    mid: *mid,
                    end: *end,
                };
                path(&arc.flatten(10_000))
            }
            ("sym-arc", [a, b]) => vec![line(*a, *b)],
            ("sym-circle", [centre, edge]) => vec![Mark::Ring(*centre, edge.distance(*centre) as Nm, Tone::Gold)],
            ("sym-rect", [a, b]) => path(&[*a, Point::new(b.x, a.y), *b, Point::new(a.x, b.y), *a]),
            _ => vec![],
        }
    }

    /// What to do next with the tool in hand.
    pub(crate) fn symbol_note(&self) -> &'static str {
        let clicked = self.symbol.open.as_deref().map_or(0, |e| e.points.len());
        symbol_tool_note(self.tool, clicked)
    }
}

impl SymbolEditor {
    /// A pin of the chosen type, shape, length and way, with the next free number.
    pub(super) fn new_pin(&self, at: Point) -> PinDef {
        let choices = self.pin;
        PinDef {
            kind: choices.kind,
            shape: choices.shape,
            at,
            angle: choices.angle,
            length: choices.length,
            name: "".into(),
            number: next_free_number(self.history.symbol()),
            name_size: LETTERS,
            number_size: LETTERS,
            visible: true,
        }
    }
}

/// The end of a pin at the body.
fn pin_inner_end(pin: &PinDef) -> Point {
    let (sin, cos) = pin.angle.to_radians().sin_cos();
    // Up is less y in the model.
    let way = Point::new(
        (cos * pin.length as f64).round() as Nm,
        -(sin * pin.length as f64).round() as Nm,
    );
    pin.at + way
}

/// A body line of the usual width, without fill.
fn new_shape(kind: ShapeKind) -> SchShape {
    SchShape {
        kind,
        width: 254_000,
        style: LineStyle::Solid,
        fill: SchFill::None,
        colour: None,
        src: None,
    }
}

fn new_text(at: Point) -> SchText {
    SchText {
        text: "Text".into(),
        at,
        angle: 0.0,
        style: TextStyle {
            size: (LETTERS, LETTERS),
            thickness: None,
            bold: false,
            italic: false,
            mirrored: false,
            h: HAlign::Centre,
            v: VAlign::Middle,
            face: None,
        },
        visible: true,
        boxed: None,
        src: None,
    }
}
