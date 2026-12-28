//! From the finished drawing to commands for the schematic.
//!
//! `new_parts` makes the symbols, `moved_parts` puts those that were there in their new places.

mod moved_parts;
mod new_parts;

use std::collections::HashMap;
use std::sync::Arc;

use ecad_edit::schematic::{Command, New, Outcome, SheetItem};
use ecad_model::*;

use crate::Error;
use crate::circuit::{Origin, Reading, Who};
use crate::drawing::unfit;
use crate::panels;
use crate::patch::{Patch, Words};
use crate::squares::Area;
use crate::symbols::{Flag, label_of, letters};
use crate::ties::shown;

/// The size of the name above a group, larger than all other texts.
pub(crate) const TITLE: Nm = 2_000_000;

/// Commands, and what each led to.
pub(crate) struct Written {
    pub commands: Vec<Command>,
    pub outcomes: Vec<Outcome>,
    pub schematic: Schematic,
    /// Which new part each new symbol is, by its uuid.
    pub who: HashMap<Arc<str>, Who>,
}

impl Written {
    /// Nothing done yet.
    pub fn on(schematic: &Schematic) -> Self {
        Self {
            commands: Vec::new(),
            outcomes: Vec::new(),
            schematic: schematic.clone(),
            who: HashMap::new(),
        }
    }

    pub fn run(&mut self, command: Command) -> Result<(), Error> {
        let outcome = command.on(&self.schematic)?;
        if !outcome.locked.is_empty() {
            return unfit("What's to be drawn again is locked. Unlock it first.");
        }
        self.schematic = outcome.schematic.clone();
        self.commands.push(command);
        self.outcomes.push(outcome);
        Ok(())
    }
}

/// Puts a drawing on the sheet.
pub(crate) fn write(sheet: u32, reading: &Reading, drawing: &Patch) -> Result<Written, Error> {
    let mut written = Written::on(&reading.loose.schematic);
    for (command, outcome) in &reading.loose.steps {
        if !outcome.locked.is_empty() {
            return unfit("What's to be drawn again is locked. Unlock it first.");
        }
        written.commands.push(command.clone());
        written.outcomes.push(outcome.clone());
    }
    let circuit = &reading.circuit;
    for placed in &drawing.symbols {
        let piece = &circuit.pieces[placed.piece];
        if let Origin::Again(symbol) = piece.origin {
            moved_parts::put(&mut written, sheet, symbol, piece, placed)?;
        }
    }
    for (words, at) in &drawing.texts {
        if let Words::Old(text) = words {
            moved_parts::put_text(&mut written, sheet, *text, *at)?;
        }
    }
    let gone = reading.old_panels.iter().flat_map(|panel| panel.items());
    let gone: Vec<SheetItem> = gone.map(|item| SheetItem { sheet, item }).collect();
    if !gone.is_empty() {
        written.run(Command::Delete { items: gone })?;
    }
    let first = written.schematic.sheets[sheet as usize].symbols.len();
    let new = all_new(reading, drawing);
    if !new.is_empty() {
        written.run(Command::Add { sheet, new })?;
    }
    let fresh = drawing.symbols.iter().filter_map(|placed| {
        let piece = &circuit.pieces[placed.piece];
        match piece.origin {
            Origin::New(part) => Some(Who::New(part, piece.unit)),
            Origin::Again(_) => None,
        }
    });
    let symbols = written.schematic.sheets[sheet as usize].symbols.clone();
    written.who = std::iter::zip(symbols[first..].iter().map(|s| s.uuid.clone()), fresh).collect();
    Ok(written)
}

/// Everything new, the parts first, so that they can be found again.
fn all_new(reading: &Reading, drawing: &Patch) -> Vec<New> {
    let circuit = &reading.circuit;
    let mut new = Vec::new();
    for placed in &drawing.symbols {
        let piece = &circuit.pieces[placed.piece];
        if matches!(piece.origin, Origin::New(_)) {
            new.push(New::Symbol(Box::new(new_parts::part(piece, placed))));
        }
    }
    for placed in &drawing.symbols {
        let pins = std::iter::zip(&circuit.pieces[placed.piece].pins, &placed.outline.pins);
        let unused = pins.filter(|(pin, _)| pin.unused);
        new.extend(unused.map(|(_, at)| New::NoConnect(at.at + placed.at.point())));
    }
    new.extend(reading.open_places.iter().map(|&at| New::NoConnect(at)));
    for mark in &drawing.marks {
        let (name, flag) = shown(circuit, mark);
        new.push(match flag {
            Flag::Supply(def) => New::Symbol(Box::new(new_parts::supply(def, name, flag.place(mark.at)))),
            Flag::Label(kind) => New::Label(label_of(*kind, name, mark.at, mark.way)),
        });
    }
    new.extend(drawing.wires.iter().map(|path| New::Wire {
        kind: WireKind::Wire,
        path: path.iter().map(|cell| cell.point()).collect(),
    }));
    new.extend(drawing.texts.iter().filter_map(|(words, at)| match words {
        Words::Title(text) => Some(New::Text(title(text, *at))),
        Words::Note(text) => Some(New::Text(SchText {
            at: *at,
            ..panels::note(text, i32::MAX / 2)
        })),
        Words::Old(_) => None,
    }));
    let frame = |area: &Area| New::Drawing(vec![panels::frame_shape(*area)]);
    new.extend(drawing.frames.iter().map(frame));
    new
}

pub(crate) fn title(text: &Arc<str>, at: Point) -> SchText {
    SchText {
        text: text.clone(),
        at,
        angle: 0.0,
        style: TextStyle {
            bold: true,
            ..letters(TITLE, HAlign::Left, VAlign::Bottom)
        },
        visible: true,
        boxed: None,
        src: None,
    }
}
