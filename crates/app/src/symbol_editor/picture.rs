//! The symbol on a sheet of its own, drawn by the schematic's own canvas. Its drawings and texts are the sheet's, so
//! each can be picked by itself, and the pins of the unit on show are those of one placed symbol at the origin. A
//! hidden pin would not be drawn there, so it is a dashed line of the sheet's instead, as KiCad draws it apart.

use std::sync::Arc;

use ecad_edit::symbol::{Command, Item, shows};
use ecad_model::{
    LineStyle, Mirror, PinDef, Placement, Point, Rect, SchFill, SchShape, Schematic, ShapeKind, Sheet, SheetInstance,
    Symbol, SymbolDef, UnitDef,
};
use ecad_nets::{Item as Drawn, Nets};
use ecad_render::{Mark, SheetScene, Tone};
use gpui::{App, AppContext, Context};

use crate::{drawings::schematic::EditedSheetLook, symbol_editor::SymbolEditor, workspace::Workspace};

/// Sheet texts are drawn this much higher than texts of a symbol, so they are put this much lower to stand alike.
const SHEET_TEXT_RISE: i64 = 250_000;

/// What of the symbol is on show, in the order the sheet holds it: pins, drawings and texts by unit and place.
/// Hidden pins are drawn after the drawings.
#[derive(Default)]
pub(super) struct Shown {
    pins: Vec<(u32, u32)>,
    shapes: Vec<(u32, u32)>,
    texts: Vec<(u32, u32)>,
    hidden: Vec<(u32, u32)>,
}

impl Shown {
    pub(super) fn of(symbol: &SymbolDef, unit: u32, body: u32, show_hidden: bool) -> Self {
        let mut shown = Self::default();
        for (u, drawn) in (0..).zip(&symbol.units) {
            if !shows(drawn, unit, body) {
                continue;
            }
            for (k, pin) in (0..).zip(&drawn.pins) {
                match pin.visible {
                    true => shown.pins.push((u, k)),
                    false if show_hidden => shown.hidden.push((u, k)),
                    false => {}
                }
            }
            shown.shapes.extend((0..drawn.shapes.len() as u32).map(|k| (u, k)));
            // A hidden text is not drawn, so it cannot be picked either.
            let texts = (0..).zip(&drawn.texts).filter(|(_, t)| t.visible);
            shown.texts.extend(texts.map(|(k, _)| (u, k)));
        }
        shown
    }

    /// What a thing picked on the canvas is in the symbol.
    pub(super) fn item_of(&self, drawn: Drawn) -> Option<Item> {
        let at = |list: &[(u32, u32)], k: u32| list.get(k as usize).copied();
        Some(match drawn {
            Drawn::Pin(0, k) => at(&self.pins, k).map(|(u, k)| Item::Pin(u, k))?,
            Drawn::Shape(n) => match n.checked_sub(self.shapes.len() as u32) {
                None => at(&self.shapes, n).map(|(u, k)| Item::Shape(u, k))?,
                Some(n) => at(&self.hidden, n).map(|(u, k)| Item::Pin(u, k))?,
            },
            Drawn::Text(n) => at(&self.texts, n).map(|(u, k)| Item::Text(u, k))?,
            Drawn::Field(0, k) => Item::Field(k),
            _ => return None,
        })
    }

    /// How a thing of the symbol is drawn, if it is on show.
    pub(super) fn drawn_as(&self, item: Item) -> Option<Drawn> {
        let at = |list: &[(u32, u32)], u, k| list.iter().position(|p| *p == (u, k)).map(|n| n as u32);
        Some(match item {
            Item::Pin(u, k) => match at(&self.pins, u, k) {
                Some(n) => Drawn::Pin(0, n),
                None => Drawn::Shape(self.shapes.len() as u32 + at(&self.hidden, u, k)?),
            },
            Item::Shape(u, k) => Drawn::Shape(at(&self.shapes, u, k)?),
            Item::Text(u, k) => Drawn::Text(at(&self.texts, u, k)?),
            Item::Field(k) => Drawn::Field(0, k),
        })
    }

    /// Everything on show that can be selected.
    pub(super) fn every_item(&self, symbol: &SymbolDef) -> Vec<Item> {
        let pins = self.pins.iter().chain(&self.hidden).map(|&(u, k)| Item::Pin(u, k));
        let shapes = self.shapes.iter().map(|&(u, k)| Item::Shape(u, k));
        let texts = self.texts.iter().map(|&(u, k)| Item::Text(u, k));
        // KiCad keeps flags of its own in fields called `ki_…`, which it never draws.
        let fields = (0..)
            .zip(&symbol.properties)
            .filter(|(_, f)| f.text.visible && !f.name.starts_with("ki_"));
        pins.chain(shapes)
            .chain(texts)
            .chain(fields.map(|(k, _)| Item::Field(k)))
            .collect()
    }
}

/// The unit `unit` of a symbol in the body style `body` on a sheet of its own, at the origin.
pub(super) fn schematic_of(symbol: &SymbolDef, unit: u32, body: u32, show_hidden: bool) -> Schematic {
    let shown = Shown::of(symbol, unit, body, show_hidden);
    let drawn = |u: u32| &symbol.units[u as usize];
    let mut sheet = Sheet::default();
    let shapes = shown.shapes.iter().map(|&(u, k)| drawn(u).shapes[k as usize].clone());
    let shapes = shapes.chain(
        shown
            .hidden
            .iter()
            .map(|&(u, k)| hidden_pin(&drawn(u).pins[k as usize])),
    );
    let texts = shown.texts.iter().map(|&(u, k)| {
        let mut text = drawn(u).texts[k as usize].clone();
        text.at.y += SHEET_TEXT_RISE;
        text
    });
    let pins = shown.pins.iter().map(|&(u, k)| drawn(u).pins[k as usize].clone());
    let def = SymbolDef {
        units: vec![UnitDef {
            unit: 0,
            body: 0,
            shapes: vec![],
            texts: vec![],
            pins: pins.collect(),
        }],
        ..symbol.clone()
    };
    sheet.shapes = Arc::new(shapes.collect());
    sheet.texts = Arc::new(texts.collect());
    sheet.library = Arc::new(vec![Arc::new(def)]);
    sheet.symbols = Arc::new(vec![placed(symbol, unit, body)]);
    Schematic {
        sheets: Arc::new(vec![Arc::new(sheet)]),
        instances: Arc::new(vec![SheetInstance {
            sheet: 0,
            parent: None,
            name: "".into(),
            path: "/".into(),
            page: "1".into(),
        }]),
        ..Schematic::default()
    }
}

/// A hidden pin as a thin dashed line from its end to the body.
fn hidden_pin(pin: &PinDef) -> SchShape {
    SchShape {
        kind: ShapeKind::Line {
            start: pin.at,
            end: pin.at + Point::new(pin.length, 0).rotated(pin.angle),
        },
        width: 152_400,
        style: LineStyle::Dash,
        fill: SchFill::None,
        colour: None,
        src: None,
    }
}

fn placed(symbol: &SymbolDef, unit: u32, body: u32) -> Symbol {
    Symbol {
        uuid: "symbol".into(),
        def: Some(0),
        id: symbol.id.clone(),
        place: Placement::default(),
        mirror: Mirror::None,
        unit,
        body,
        in_bom: true,
        on_board: true,
        in_positions: true,
        in_simulation: true,
        do_not_fit: false,
        properties: symbol.properties.clone(),
        instances: vec![],
        src: None,
    }
}

impl SymbolEditor {
    /// The symbol as it is on show: with what is dragged where it is now.
    pub(super) fn on_show(&self) -> Arc<SymbolDef> {
        let now = self.history.symbol();
        let Some((items, by)) = &self.pointing.carried else {
            return now.clone();
        };
        let command = Command::Move {
            items: items.clone(),
            by: *by,
        };
        command
            .on(now)
            .map_or_else(|_| now.clone(), |done| Arc::new(done.symbol))
    }

    /// What of the symbol is on show now.
    pub(super) fn shown(&self) -> Shown {
        Shown::of(self.history.symbol(), self.unit, self.body, self.show_hidden)
    }

    /// A number for what is on show, which changes whenever it does.
    fn version_on_show(&self) -> u64 {
        let moved = self.pointing.carried.as_ref().map_or(Point::ZERO, |c| c.1);
        let moved = (moved.x as u64).wrapping_mul(31).wrapping_add(moved.y as u64);
        let unit = (u64::from(self.unit) * 4 + u64::from(self.body)) * 2 + u64::from(self.show_hidden);
        (self.history.version().wrapping_mul(1_000_003).wrapping_add(moved)).wrapping_mul(97) + unit
    }

    /// The camera of its drawing.
    pub(crate) fn canvas_eye<'a>(&self, cx: &'a App) -> &'a crate::drawings::eye::Eye {
        &self.canvas.read(cx).drawer().eye
    }
}

impl Workspace {
    /// Makes the picture of the symbol anew in the background when it has changed.
    pub(super) fn draw_symbol(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.symbol.open.as_deref_mut() else {
            return;
        };
        let version = editor.version_on_show();
        if editor.drawn == version {
            return;
        }
        editor.drawn = version;
        let schematic = schematic_of(&editor.on_show(), editor.unit, editor.body, editor.show_hidden);
        let made = cx.background_spawn(async move {
            let nets = Arc::new(Nets::build(&schematic));
            SheetScene::without_frame(&schematic, 0, &nets).map(Arc::new)
        });
        editor.drawing = Some(cx.spawn(async move |this, cx| {
            let scene = made.await;
            let _ = this.update(cx, |this, cx| {
                let Some(editor) = this.symbol.open.as_deref_mut() else {
                    return;
                };
                // A later picture is on its way.
                if editor.drawn != version {
                    return;
                }
                if let Some(scene) = scene {
                    editor
                        .canvas
                        .update(cx, |canvas, cx| canvas.change(cx).show_edited(scene));
                }
                editor.drawing = None;
                cx.notify();
            });
        }));
    }

    /// What the canvas of the symbol shows over it.
    pub(super) fn symbol_look(&self, editor: &SymbolEditor, cx: &App) -> EditedSheetLook {
        let mut theme = self.sheet_theme();
        // The drawings are the sheet's, but they are the body of the symbol.
        theme.graphic = theme.line;
        let shown = editor.shown();
        EditedSheetLook {
            theme: Arc::new(theme),
            selected: Arc::new(editor.selection.iter().filter_map(|i| shown.drawn_as(*i)).collect()),
            hovered: editor.pointing.hovered.and_then(|i| shown.drawn_as(i)),
            marks: self.symbol_marks(editor),
            still: cx.reduce_motion(),
            grid: editor.grid,
        }
    }

    /// The marks over the symbol: what is being drawn, a measurement, the box, the origin and the places of findings.
    fn symbol_marks(&self, editor: &SymbolEditor) -> Vec<Mark> {
        let mut marks = self.symbol_drawing_marks(editor);
        if let Some((a, b)) = editor
            .pointing
            .measured
            .and_then(|(a, b)| Some((a, b.or(editor.pointing.pointer)?)))
        {
            marks.push(Mark::Measure(a, b));
        }
        if let Some((area, touching)) = editor.pointing.boxed {
            marks.push(Mark::Box { area, touching });
        }
        // The origin, which a symbol is placed by.
        marks.push(Mark::Ring(Point::ZERO, 250_000, Tone::Ink));
        if editor.checked == Some(editor.history.version()) {
            marks.extend(editor.findings.iter().map(|finding| Mark::Spot(finding.at)));
        }
        marks
    }
}

/// The box round the units of a symbol, to bring into view.
pub(super) fn extent(symbol: &SymbolDef) -> Rect {
    let mut area = Rect::EMPTY;
    for unit in &symbol.units {
        area = area.union(Rect::around(unit.pins.iter().map(|p| p.at)));
        for shape in &unit.shapes {
            let mut kind = shape.kind.clone();
            kind.each_point(|p| area = area.union(Rect::around([*p])));
        }
    }
    if area.is_empty() {
        Rect::around([Point::mm(-10., -10.), Point::mm(10., 10.)])
    } else {
        area.grown(5_080_000)
    }
}
