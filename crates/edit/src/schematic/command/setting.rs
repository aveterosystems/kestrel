//! Changing one property of things.

use std::sync::Arc;

use ecad_model::*;

use super::arrange::each;
use super::draw::label_text;
use super::fields::{FieldSetting, Mates, change};
use super::{Error, number};
use crate::command::{LETTER_HEIGHTS, NO_SUCH_HEIGHT};
use crate::schematic::draft::Draft;
use crate::schematic::drawn::{reshape, set_box};
use crate::schematic::item::{Picked, SheetItem};
use crate::schematic::pictures::check_scale;
use crate::schematic::tables::set_table;
use crate::schematic::uses::follow_first_use;
use crate::schematic::work::Work;

/// A property and what it becomes.
#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    /// Of symbols, on one use of their sheet, a place in [`Schematic::instances`], or on all.
    Reference {
        to: Arc<str>,
        on: Option<usize>,
    },
    Unit {
        to: u32,
        on: Option<usize>,
    },
    /// 1 is the usual body, and 2 the other one.
    Body(u32),
    /// A field by its name. The other units of a part get the same value.
    Field {
        name: Arc<str>,
        to: FieldSetting,
    },
    /// Of symbols and child sheets.
    DoNotFit(bool),
    InPartsList(bool),
    OnBoard(bool),
    /// Of symbols.
    InPositions(bool),
    /// What a pin does, by its number. `None` is what the library first gives it.
    Function {
        pin: Arc<str>,
        name: Option<Arc<str>>,
    },
    /// Of labels, the pins of child sheets, texts, and cells of tables.
    Text(Arc<str>),
    Style(TextStyle),
    Label(LabelKind),
    /// Of wires and drawn shapes. A width of zero is the usual one. Child sheets take the colour.
    Line {
        width: Nm,
        style: LineStyle,
        colour: Option<[u8; 4]>,
    },
    /// Of drawn shapes, cells of tables and child sheets, which take a colour or their usual one.
    Fill(SchFill),
    /// Of one drawing: what it is made of now. Lines and outlines can become each other, and nothing else can.
    Shape(Vec<ShapeKind>),
    /// Of dots. Zero is the usual size.
    Diameter(Nm),
    /// Of pictures, whose middle stays where it is.
    Scale(f64),
    /// Of child sheets, whose pins stay on their edges, and text boxes.
    Size(Nm, Nm),
    /// Of one table: what it is now. Cells without a `src` are new in it.
    Table(Box<Table>),
    /// How symbols differ in one design variant, on one use of their sheet or on all. Settings that change nothing
    /// take the variant away from them.
    Variant {
        to: PartVariant,
        on: Option<usize>,
    },
    /// Another name for a variant in every use of the symbols, or `None` to take it away from them.
    RenameVariant {
        from: Arc<str>,
        to: Option<Arc<str>>,
    },
}

pub(super) fn set(draft: &mut Draft, items: &[SheetItem], to: &Setting) -> Result<(), Error> {
    let before = draft.before();
    let path = |on: &Option<usize>| on.and_then(|n| before.instances.get(n)).map(|i| i.path.clone());
    let mut mates = Mates::default();
    each(draft, items, |work, free| {
        let mut picked = Picked::with_cells(work, free)?;
        // A field stands for what it is a field of.
        picked.whole.extend(picked.fields.iter().map(|(symbol, _)| *symbol));
        match to {
            Setting::Reference { to, on } => set_reference(work, &picked, to, path(on))?,
            Setting::Unit { to, on } => set_unit(work, &picked, *to, path(on))?,
            Setting::Variant { to, on } => {
                let path = path(on);
                let here = |i: &&mut SymbolInstance| path.as_ref().is_none_or(|path| *path == i.path);
                for symbol in work.symbols.iter_mut().filter(|s| picked.has(s.src)) {
                    symbol
                        .instances
                        .iter_mut()
                        .filter(here)
                        .for_each(|i| put_variant(&mut i.variants, to.clone()));
                }
            }
            Setting::RenameVariant { from, to } => {
                for symbol in work.symbols.iter_mut().filter(|s| picked.has(s.src)) {
                    symbol
                        .instances
                        .iter_mut()
                        .for_each(|i| rename_variant(&mut i.variants, from, to.as_ref()));
                }
            }
            Setting::Field {
                name,
                to: FieldSetting::Value(value),
            } if &**name == "Reference" => {
                set_reference(work, &picked, value, None)?;
            }
            Setting::Field {
                name,
                to: FieldSetting::Value(_),
            } if &**name == "Sheetfile" => {
                return Err(Error::Unfit("Change the file in the sheet's own properties."));
            }
            Setting::Field { name, to } => {
                if matches!(to, FieldSetting::Value(_)) {
                    mates.add(work, &picked);
                }
                change(work, &picked, name, to)?;
            }
            Setting::Function { pin, name } => set_function(work, &picked, pin, name.as_ref())?,
            Setting::Text(text) => set_text(work, &picked, text)?,
            Setting::Table(table) => {
                for &src in &picked.whole {
                    set_table(work, src, table)?;
                }
            }
            Setting::Shape(kinds) => {
                for &src in &picked.whole {
                    reshape(work, Some(src), kinds)?;
                }
            }
            mark if is_mark(mark) => {
                mates.add(work, &picked);
                set_plain(work, &picked, mark)?;
            }
            other => set_plain(work, &picked, other)?,
        }
        Ok(())
    })?;
    if matches!(to, Setting::Field { name, .. } if &**name == "Sheetname") {
        draft.uses_change();
    }
    if !mates.is_empty() {
        set_in_mates(draft, &mates, to)?;
    }
    Ok(())
}

/// Whether it says what happens to a part, and so goes for all of its units.
fn is_mark(setting: &Setting) -> bool {
    use Setting::*;
    matches!(setting, DoNotFit(_) | InPartsList(_) | OnBoard(_) | InPositions(_))
}

/// Gives the other units of the chosen parts the same value or mark, as KiCad does.
fn set_in_mates(draft: &mut Draft, mates: &Mates, to: &Setting) -> Result<(), Error> {
    for n in 0..draft.before().sheets.len() {
        let whole = mates.on(draft.symbols(n).0);
        if !whole.is_empty() {
            let picked = Picked {
                whole,
                ..Picked::default()
            };
            let work = draft.sheet(n as u32)?;
            match to {
                Setting::Field { name, to } => change(work, &picked, name, to)?,
                mark => set_plain(work, &picked, mark)?,
            }
        }
    }
    Ok(())
}

fn set_reference(work: &mut Work, picked: &Picked, to: &Arc<str>, path: Option<Arc<str>>) -> Result<(), Error> {
    if to.trim().is_empty() {
        return Err(Error::Unfit("A part needs a reference."));
    }
    for symbol in work.symbols.iter_mut().filter(|s| picked.has(s.src)) {
        let paths: Vec<Arc<str>> = symbol.instances.iter().map(|i| i.path.clone()).collect();
        for one in paths.iter().filter(|p| path.as_ref().is_none_or(|path| path == *p)) {
            number::rename(symbol, one, to);
        }
    }
    Ok(())
}

fn set_unit(work: &mut Work, picked: &Picked, to: u32, path: Option<Arc<str>>) -> Result<(), Error> {
    let library = work.library.clone();
    for symbol in work.symbols.iter_mut().filter(|s| picked.has(s.src)) {
        let def = symbol.def.and_then(|d| library.get(d));
        if to == 0 || !def.is_some_and(|d| d.units.iter().any(|u| u.unit == to)) {
            return Err(Error::Unfit("The symbol doesn't have that unit."));
        }
        let here = |i: &&mut SymbolInstance| path.as_ref().is_none_or(|path| *path == i.path);
        symbol.instances.iter_mut().filter(here).for_each(|i| i.unit = to);
        follow_first_use(symbol);
    }
    Ok(())
}

fn set_function(work: &mut Work, picked: &Picked, pin: &Arc<str>, name: Option<&Arc<str>>) -> Result<(), Error> {
    let chosen: Vec<usize> = (0..work.symbols.len())
        .filter(|&n| picked.has(work.symbols[n].src))
        .collect();
    for n in chosen {
        let Some((def, plain)) = work.symbols[n].def.and_then(|d| Some((d, work.plain_drawing(d)?))) else {
            continue;
        };
        let offers = |f: &PinFunction| f.pin == *pin && Some(&f.name) == name;
        if name.is_some() && !work.library[plain].functions.iter().any(offers) {
            return Err(Error::Unfit("The pin doesn't have that function."));
        }
        let mut functions = work.library[def].chosen_functions(&work.library[plain]);
        functions.retain(|(number, _)| number != pin);
        functions.extend(name.map(|name| (pin.clone(), name.clone())));
        functions.sort();
        work.symbols[n].def = Some(work.with_functions(plain, &functions));
    }
    Ok(())
}

fn set_text(work: &mut Work, picked: &Picked, text: &Arc<str>) -> Result<(), Error> {
    for label in work.labels.iter_mut().filter(|l| picked.has(l.src)) {
        label.text = label_text(&Label {
            text: text.clone(),
            ..label.clone()
        })?;
    }
    for pin in chosen_pins(work, picked) {
        pin.text = label_text(&Label {
            text: text.clone(),
            ..pin.clone()
        })?;
    }
    let texts = work.texts.iter_mut().filter(|t| picked.has(t.src));
    texts.for_each(|t| t.text = text.clone());
    picked
        .cells_in(&mut work.tables)
        .for_each(|cell| cell.text = text.clone());
    Ok(())
}

fn chosen_pins<'w>(work: &'w mut Work, picked: &'w Picked) -> impl Iterator<Item = &'w mut Label> {
    work.children.iter_mut().flat_map(move |child| {
        let src = child.src;
        let pins = child.pins.iter_mut().enumerate();
        pins.filter(move |(n, _)| src.is_some_and(|src| picked.pins.contains(&(src, *n))))
            .map(|(_, pin)| pin)
    })
}

fn set_plain(work: &mut Work, picked: &Picked, to: &Setting) -> Result<(), Error> {
    if matches!(to, Setting::Style(style) if !LETTER_HEIGHTS.contains(&style.size.1)) {
        return Err(Error::Unfit(NO_SUCH_HEIGHT));
    }
    for symbol in work.symbols.iter_mut().filter(|s| picked.has(s.src)) {
        match to {
            Setting::Body(body) => symbol.body = *body,
            Setting::DoNotFit(on) => symbol.do_not_fit = *on,
            Setting::InPartsList(on) => symbol.in_bom = *on,
            Setting::OnBoard(on) => symbol.on_board = *on,
            Setting::InPositions(on) => symbol.in_positions = *on,
            _ => {}
        }
    }
    for child in work.children.iter_mut().filter(|c| picked.has(c.src)) {
        match to {
            Setting::DoNotFit(on) => child.do_not_fit = *on,
            Setting::InPartsList(on) => child.in_bom = *on,
            Setting::OnBoard(on) => child.on_board = *on,
            Setting::Size(wide, high) => resize(child, *wide, *high)?,
            Setting::Line { colour, .. } => child.border = *colour,
            Setting::Fill(SchFill::Colour(colour)) => child.fill = Some(*colour),
            Setting::Fill(_) => child.fill = None,
            _ => {}
        }
    }
    set_labels(work, picked, to)?;
    set_drawings(work, picked, to)
}

fn set_labels(work: &mut Work, picked: &Picked, to: &Setting) -> Result<(), Error> {
    for label in work.labels.iter_mut().filter(|l| picked.has(l.src)) {
        match to {
            Setting::Style(style) => label.style = style.clone(),
            Setting::Label(kind) if (*kind == LabelKind::Directive) == (label.kind == LabelKind::Directive) => {
                label.kind = *kind;
            }
            Setting::Label(_) => {
                return Err(Error::Unfit(
                    "Labels and directives can't be converted into each other.",
                ));
            }
            _ => {}
        }
    }
    for pin in chosen_pins(work, picked) {
        match to {
            Setting::Style(style) => pin.style = style.clone(),
            Setting::Label(kind @ LabelKind::Hierarchical(_)) => pin.kind = *kind,
            _ => {}
        }
    }
    Ok(())
}

fn set_drawings(work: &mut Work, picked: &Picked, to: &Setting) -> Result<(), Error> {
    if matches!(to, Setting::Size(wide, high) if *wide <= 0 || *high <= 0) {
        return Err(Error::Unfit("A box needs a size."));
    }
    let line = match to {
        Setting::Line { width, style, colour } => Some((*width, *style, *colour)),
        _ => None,
    };
    for wire in work.wires.iter_mut().filter(|w| picked.has(w.src)) {
        if let Some(line) = line {
            (wire.width, wire.style, wire.colour) = line;
        }
    }
    for shape in work.shapes.iter_mut().filter(|s| picked.has(s.src)) {
        if let Some(line) = line {
            (shape.width, shape.style, shape.colour) = line;
        }
        if let Setting::Fill(fill) = to {
            shape.fill = *fill;
        }
    }
    for cell in picked.cells_in(&mut work.tables) {
        match to {
            Setting::Fill(fill) => cell.fill = *fill,
            Setting::Style(style) => cell.style = style.clone(),
            _ => {}
        }
    }
    if let Setting::Style(style) = to {
        for text in work.texts.iter_mut().filter(|t| picked.has(t.src)) {
            text.style = style.clone();
        }
    }
    if let Setting::Size(wide, high) = to {
        let texts = work.texts.iter().filter(|t| picked.has(t.src) && t.boxed.is_some());
        let boxes: Vec<_> = texts.map(|t| (t.src, t.at)).collect();
        for (src, at) in boxes {
            set_box(
                work,
                src,
                Rect {
                    min: at,
                    max: at + Point::new(*wide, *high),
                },
            )?;
        }
    }
    if let Setting::Scale(scale) = to {
        for picture in work.pictures.iter_mut().filter(|p| picked.has(p.src)) {
            check_scale(picture, *scale)?;
            picture.scale = *scale;
        }
    }
    if let Setting::Diameter(diameter) = to {
        let dots = work.junctions.iter_mut().filter(|j| picked.has(j.src));
        dots.for_each(|j| j.diameter = *diameter);
    }
    Ok(())
}

/// Gives a child sheet another size. Its pins stay on the edges they are on.
fn resize(child: &mut ChildSheet, wide: Nm, high: Nm) -> Result<(), Error> {
    if wide <= 0 || high <= 0 {
        return Err(Error::Unfit("A sheet needs a size."));
    }
    let (right, bottom) = (child.at.x + child.size.0, child.at.y + child.size.1);
    for pin in &mut child.pins {
        let old = pin.at;
        if pin.at.x == right {
            pin.at.x = child.at.x + wide;
        } else {
            pin.at.x = pin.at.x.min(child.at.x + wide);
        }
        if pin.at.y == bottom {
            pin.at.y = child.at.y + high;
        } else {
            pin.at.y = pin.at.y.min(child.at.y + high);
        }
        let by = pin.at - old;
        pin.properties.iter_mut().for_each(|f| f.text.at = f.text.at + by);
    }
    if let Some(file) = child.properties.iter_mut().find(|p| &*p.name == "Sheetfile") {
        file.text.at.y += high - child.size.1;
    }
    child.size = (wide, high);
    Ok(())
}
