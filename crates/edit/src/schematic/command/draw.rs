//! Drawing new things.

use std::collections::HashSet;
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::escape;

use super::Error;
use super::number::number_new;
use super::place::{NewSymbol, place};
use crate::schematic::contacts;
use crate::schematic::draft::{Draft, check_place};
use crate::schematic::drawn::{box_of, check_shapes, set_box};
use crate::schematic::motion::put_on_edge;
use crate::schematic::pictures::check_scale;
use crate::schematic::tables::check_table;
use crate::schematic::wiring::{break_at, plain_wire, tidy, trim};
use crate::schematic::work::{Cross, Entry, Work};

/// Something new on a sheet. The `src` numbers in it do not count.
#[derive(Clone, Debug)]
pub enum New {
    /// A wire or a bus through these places. [`elbow`](crate::schematic::elbow) finds the corner between two.
    Wire {
        kind: WireKind,
        path: Vec<Point>,
    },
    /// A dot, which stays only where three things or more meet or wires cross.
    Junction(Point),
    NoConnect(Point),
    BusEntry(Point, Point),
    /// A label of any kind, with its text as people read it.
    Label(Label),
    Symbol(Box<NewSymbol>),
    /// A pin on the child sheet at this place in the list of the sheet, on the edge that is nearest.
    SheetPin {
        child: u32,
        pin: Label,
    },
    /// A drawn shape, or lines one after another that are one drawing.
    Drawing(Vec<SchShape>),
    Text(SchText),
    /// A text in a box, which is as large as the text says, with the line and fill of the box.
    TextBox {
        text: SchText,
        outline: SchShape,
    },
    Picture(Picture),
    Table(Table),
}

pub(super) fn add(draft: &mut Draft, sheet: u32, new: &[New]) -> Result<(), Error> {
    let paths = draft.paths_of(sheet)?;
    let work = draft.sheet(sheet)?;
    let mut made = HashSet::new();
    let mut symbols = HashSet::new();
    let mut shorts = Vec::new();
    for one in new {
        match one {
            New::Wire { kind, path } => made.extend(add_wires(work, *kind, path)?),
            New::Symbol(new) => {
                let src = place(work, new, &paths)?;
                made.insert(src);
                if new.numbered {
                    symbols.insert(src);
                }
                shorts.extend(two_pins(work, src));
            }
            other => made.extend(add_one(work, other)?),
        }
    }
    // A new wire that runs through a part with two pins does not short it.
    if new.iter().any(|n| matches!(n, New::Wire { .. })) {
        shorts = work.symbols.iter().filter_map(|s| two_pins(work, s.src?)).collect();
    }
    shorts.into_iter().for_each(|(a, b)| trim(work, a, b, &mut made));
    let all = contacts::all(work).into_iter();
    let places: Vec<Point> = all.filter(|c| made.contains(&c.src)).map(|c| c.at).collect();
    tidy(work, places, &made);
    number_new(draft, sheet, symbols, &[], true)
}

/// The places of the pins of a symbol that has two.
fn two_pins(work: &Work, src: u32) -> Option<(Point, Point)> {
    let symbol = work.symbols.iter().find(|s| s.src == Some(src))?;
    match contacts::pin_places(&work.library, symbol)[..] {
        [a, b] if a != b => Some((a, b)),
        _ => None,
    }
}

fn add_wires(work: &mut Work, kind: WireKind, path: &[Point]) -> Result<Vec<u32>, Error> {
    if path.len() < 2 {
        return Err(Error::Unfit("A wire needs two ends."));
    }
    path.iter().try_for_each(|&p| check_place(p))?;
    let mut made = Vec::new();
    for leg in path.windows(2).filter(|leg| leg[0] != leg[1]) {
        let src = work.new_source();
        work.wires.push(Wire {
            start: leg[0],
            end: leg[1],
            src,
            ..plain_wire(kind)
        });
        made.extend(src);
    }
    Ok(made)
}

fn add_one(work: &mut Work, new: &New) -> Result<Option<u32>, Error> {
    let src = work.new_source();
    match new {
        New::Junction(at) => {
            work.junctions.push(Junction {
                at: *at,
                diameter: 0,
                src,
            });
            break_at(work, *at);
        }
        New::NoConnect(at) => work.crosses.push(Cross { at: *at, src }),
        New::BusEntry(from, to) => work.entries.push(Entry {
            from: *from,
            to: *to,
            src,
        }),
        New::Label(label) => {
            let mut label = Label {
                text: label_text(label)?,
                src,
                ..label.clone()
            };
            label.properties.iter_mut().for_each(|p| p.text.src = None);
            work.labels.push(label);
        }
        New::SheetPin { child, pin } => {
            let child = work.children.get_mut(*child as usize);
            let child = child.ok_or(Error::Unfit("That child sheet no longer exists."))?;
            let mut pin = Label {
                text: label_text(pin)?,
                src: None,
                ..pin.clone()
            };
            let shape = match pin.kind {
                LabelKind::Hierarchical(shape) | LabelKind::Global(shape) => shape,
                _ => PortShape::default(),
            };
            pin.kind = LabelKind::Hierarchical(shape);
            let at = pin.at;
            put_on_edge(&mut pin, at, child.at, child.size);
            child.pins.push(pin);
            return Ok(child.src);
        }
        New::Drawing(shapes) => {
            if shapes.is_empty() {
                return Err(Error::Unfit("A line needs two points."));
            }
            check_shapes(shapes.iter().map(|shape| &shape.kind))?;
            let of_one = shapes.iter().map(|shape| SchShape { src, ..shape.clone() });
            work.shapes.extend(of_one);
        }
        New::Text(text) => work.texts.push(SchText { src, ..text.clone() }),
        New::TextBox { text, outline } => {
            let area = box_of(text).ok_or(Error::Unfit("A box needs a size."))?;
            work.texts.push(SchText { src, ..text.clone() });
            work.shapes.push(SchShape { src, ..outline.clone() });
            set_box(work, src, area)?;
        }
        New::Picture(picture) => {
            check_scale(picture, picture.scale)?;
            work.pictures.push(Picture { src, ..picture.clone() });
        }
        New::Table(table) => {
            check_table(table)?;
            let mut table = Table { src, ..table.clone() };
            table.cells.iter_mut().for_each(|cell| cell.src = None);
            work.number_cells(&mut table);
            work.tables.push(table);
        }
        // These are added by the caller.
        New::Wire { .. } | New::Symbol(_) => {}
    }
    Ok(src)
}

/// The text of a label as files have it.
pub(super) fn label_text(label: &Label) -> Result<Arc<str>, Error> {
    if label.kind == LabelKind::Directive {
        return Ok(label.text.clone());
    }
    if label.text.trim().is_empty() {
        return Err(Error::Unfit("A label needs a name."));
    }
    // Names of buses go through whole, as KiCad reads what is in their brackets.
    Ok(escape(&label.text).into())
}
