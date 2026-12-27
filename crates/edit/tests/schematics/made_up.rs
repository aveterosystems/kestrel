//! Changes that a user might make, made up but the same every time.

use std::path::Path;

use ecad_edit::schematic::{Corners, *};
use ecad_edit::{Axis, Edge};
use ecad_model::*;
use ecad_nets::Item;

use super::small::{at, label, style, text};

/// Numbers that look random and are the same every time.
pub struct Dice(u64);

impl Dice {
    pub fn of(path: &Path) -> Self {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        Self(name.bytes().fold(7, |n, b| n * 31 % 1_000_003 + u64::from(b)))
    }

    pub fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n.max(1)
    }

    pub fn pick<T: Clone>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())].clone()
    }

    fn by(&mut self) -> Point {
        at(self.below(41) as Nm - 20, self.below(41) as Nm - 20)
    }
}

pub type Kind = fn(u32) -> Item;

pub fn all_items(s: &Schematic, sheet: u32) -> Vec<SheetItem> {
    let one = &s.sheets[sheet as usize];
    let kinds: [(Kind, usize); 9] = [
        (Item::Symbol, one.symbols.len()),
        (Item::Wire, one.wires.len()),
        (Item::Junction, one.junctions.len()),
        (Item::NoConnect, one.no_connects.len()),
        (Item::BusEntry, one.bus_entries.len()),
        (Item::Label, one.labels.len()),
        (Item::Sheet, one.children.len()),
        (Item::Shape, one.shapes.len()),
        (Item::Text, one.texts.len()),
    ];
    let items = kinds.iter().flat_map(|&(kind, n)| (0..n as u32).map(kind));
    items.map(|item| SheetItem { sheet, item }).collect()
}

/// A change that a user might make.
pub fn command(dice: &mut Dice, s: &Schematic) -> Command {
    let sheet = s.instances[dice.below(s.instances.len())].sheet as u32;
    let all = all_items(s, sheet);
    let count = 1 + dice.below(8);
    let items: Vec<SheetItem> = (0..count)
        .filter(|_| !all.is_empty())
        .map(|_| dice.pick(&all))
        .collect();
    let by = dice.by();
    let wires = dice.pick(&[
        Wires::Leave,
        Wires::Follow(Corners::Right),
        Wires::Follow(Corners::Free),
    ]);
    let about = dice.pick(&[Pivot::Each, Pivot::Point(at(40, 40))]);
    let references = dice.pick(&[References::Next, References::Clear, References::Keep]);
    match dice.below(16) {
        0..=2 => Command::Move { items, by, wires },
        3 => Command::Turn {
            items,
            clockwise: dice.below(2) == 0,
            about,
            wires,
        },
        4 => Command::Mirror {
            items,
            along: dice.pick(&[Axis::X, Axis::Y]),
            about,
            wires,
        },
        5 | 6 => Command::Delete { items },
        7 => Command::Duplicate { items, by, references },
        8 => Command::Align {
            items,
            to: dice.pick(&[Edge::Left, Edge::Middle, Edge::Bottom]),
            wires,
        },
        9 => Command::Tidy { sheet },
        10 => Command::Number(Numbering {
            again: dice.below(3) == 0,
            split_repeated: true,
            ..Numbering::default()
        }),
        11 | 12 => Command::Add {
            sheet,
            new: new_things(dice, s, sheet),
        },
        13 => match Clipboard::copy(s, 0, &items) {
            Ok(clipboard) => Command::Paste {
                clipboard: clipboard.into(),
                sheet: 0,
                by,
                references,
            },
            Err(_) => Command::Lock { items, locked: true },
        },
        _ => Command::Set {
            items,
            to: setting(dice),
        },
    }
}

pub fn new_things(dice: &mut Dice, s: &Schematic, sheet: u32) -> Vec<New> {
    let (a, b) = (dice.by() + at(60, 60), dice.by() + at(60, 60));
    let line = SchShape {
        kind: ShapeKind::Line { start: a, end: b },
        width: 0,
        style: LineStyle::Dash,
        fill: SchFill::None,
        colour: None,
        src: None,
    };
    let name = format!("NET {}", dice.below(5));
    let global = Label {
        kind: LabelKind::Global(PortShape::Output),
        at: b,
        ..label(&name, 0, 0)
    };
    let mut new = vec![
        New::Wire {
            kind: WireKind::Wire,
            path: elbow(a, b, None),
        },
        New::Label(Label {
            at: a,
            ..label(&name, 0, 0)
        }),
        New::Label(global),
        New::NoConnect(b + at(3, 3)),
        New::BusEntry(a + at(5, 5), a + at(7, 7)),
        New::Drawing(vec![line]),
        New::Text(text("A \"new\" text", a)),
    ];
    let library = &s.sheets[sheet as usize].library;
    if let Some(def) = library
        .iter()
        .find(|d| d.plain.is_none() && d.written.is_some() && !d.units.is_empty())
    {
        let unit = def.units.iter().map(|u| u.unit).max().unwrap().max(1);
        new.push(New::Symbol(Box::new(NewSymbol {
            unit,
            ..NewSymbol::new(def.clone(), a + at(10, 0))
        })));
    }
    vec![dice.pick(&new), dice.pick(&new)]
}

pub fn setting(dice: &mut Dice) -> Setting {
    let field = |name: &str, to| Setting::Field { name: name.into(), to };
    let value = FieldSetting::Value(format!("\"{}\" µF", dice.below(100)).into());
    let all = [
        field("Value", value.clone()),
        field("Maker", value),
        field("Value", FieldSetting::Place(dice.by() + at(50, 50))),
        field("Footprint", FieldSetting::Visible(true)),
        field(
            "Value",
            FieldSetting::Look {
                angle: 90.0,
                style: style(),
            },
        ),
        Setting::DoNotFit(true),
        Setting::InPartsList(false),
        Setting::OnBoard(true),
        Setting::Line {
            width: 200_000,
            style: LineStyle::Dot,
            colour: Some([1, 2, 3, 255]),
        },
        Setting::Text("OTHER".into()),
        Setting::Style(TextStyle { bold: true, ..style() }),
    ];
    dice.pick(&all)
}
