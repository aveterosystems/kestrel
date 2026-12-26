//! The boxes in the properties panel where figures and words of the symbol and its selection are typed. A box shows
//! what the symbol says until someone types in it; Enter, or leaving the box, makes the change, which is one step.

use std::hash::{DefaultHasher, Hash, Hasher};

use ecad_edit::footprint::first_point;
use ecad_edit::symbol::{Command, Item, Setting, SymbolSetting};
use ecad_model::{PinFunction, SymbolDef};
use gpui::{Context, Div, Window, div};

use crate::{
    editing::{amount, typed::new_box},
    library_editor::labelled_boxes,
    settings::Unit,
    symbol_editor::SymbolEditor,
    workspace::{Selection, Workspace},
};

/// What a box is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Field {
    Name,
    NameOffset,
    X,
    Y,
    Number,
    PinName,
    Length,
    Text,
    TextSize,
    Angle,
    Width,
    Label,
    /// What makes a row of pins from the selected one, before it is done.
    RowCount,
    RowStepX,
    RowStepY,
    RowNumbers,
    /// The name of another function of the pins, by its place in the symbol's list.
    Alternate(usize),
}

impl Field {
    fn name(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::NameOffset => "Pin name inset",
            Self::X => "X",
            Self::Y => "Y",
            Self::Number => "Number",
            Self::PinName => "Name",
            Self::Length => "Length",
            Self::Text => "Text",
            Self::TextSize => "Text height",
            Self::Angle => "Angle",
            Self::Width => "Line width",
            Self::Label => "Field name",
            Self::RowCount => "Pins",
            Self::RowStepX => "Step across",
            Self::RowStepY => "Step down",
            Self::RowNumbers => "Number step",
            Self::Alternate(_) => "Function",
        }
    }

    /// What it is for one thing, as shown in the box. `None` for what has no such figure.
    fn of(self, s: &SymbolDef, item: Item, unit: Unit) -> Option<String> {
        let length = |nm: i64| unit.show(nm as f64, 3);
        let drawn = |u: u32| s.units.get(u as usize);
        let text = |item| match item {
            Item::Text(u, k) => drawn(u)?.texts.get(k as usize),
            Item::Field(k) => Some(&s.properties.get(k as usize)?.text),
            _ => None,
        };
        let pin = |item| match item {
            Item::Pin(u, k) => drawn(u)?.pins.get(k as usize),
            _ => None,
        };
        let at = match item {
            Item::Pin(..) => pin(item)?.at,
            Item::Shape(u, k) => first_point(&drawn(u)?.shapes.get(k as usize)?.kind),
            _ => text(item)?.at,
        };
        Some(match (self, item) {
            (Self::X, _) => length(at.x),
            (Self::Y, _) => length(at.y),
            (Self::Number, Item::Pin(..)) => pin(item)?.number.to_string(),
            (Self::PinName, Item::Pin(..)) => pin(item)?.name.to_string(),
            (Self::Length, Item::Pin(..)) => length(pin(item)?.length),
            (Self::TextSize, Item::Pin(..)) => length(pin(item)?.name_size),
            (Self::Width, Item::Shape(u, k)) => length(drawn(u)?.shapes.get(k as usize)?.width),
            (Self::Text, Item::Text(..) | Item::Field(_)) => text(item)?.text.to_string(),
            (Self::TextSize, Item::Text(..) | Item::Field(_)) => length(text(item)?.style.size.1),
            (Self::Angle, Item::Text(..) | Item::Field(_)) => format!("{}", text(item)?.angle),
            (Self::Label, Item::Field(k)) => s.properties.get(k as usize)?.name.to_string(),
            _ => return None,
        })
    }

    /// The command for what was typed.
    fn read(self, typed: &str, unit: Unit, editor: &SymbolEditor) -> Result<Command, String> {
        let length = || amount::length(typed, unit).map_err(str::to_owned);
        let items = editor.selection.clone();
        let set = |to| {
            Ok(Command::Set {
                items: items.clone(),
                to,
            })
        };
        match self {
            Self::Name => Ok(Command::Symbol(SymbolSetting::Name(typed.trim().into()))),
            Self::NameOffset => Ok(Command::Symbol(SymbolSetting::PinNameOffset(length()?))),
            Self::X => set(Setting::X(length()?)),
            Self::Y => set(Setting::Y(length()?)),
            Self::Number => set(Setting::Number(typed.trim().into())),
            Self::PinName => set(Setting::Name(typed.into())),
            Self::Length => set(Setting::Length(length()?)),
            Self::Text => set(Setting::Text(typed.into())),
            Self::TextSize => set(Setting::TextSize(positive(length()?)?)),
            Self::Angle => set(Setting::Angle(amount::angle(typed).map_err(str::to_owned)?)),
            Self::Width => set(Setting::Width(length()?.max(0))),
            Self::Label => set(Setting::FieldName(typed.trim().into())),
            Self::Alternate(n) => {
                let was = editor
                    .history
                    .symbol()
                    .functions
                    .get(n)
                    .ok_or("That function no longer exists.")?;
                let name = typed.trim();
                if name.is_empty() {
                    return Err("A function needs a name.".into());
                }
                Ok(Command::SetAlternate(
                    n,
                    PinFunction {
                        name: name.into(),
                        ..was.clone()
                    },
                ))
            }
            _ => Err("Not a valid value.".into()),
        }
    }
}

fn positive(nm: i64) -> Result<i64, String> {
    if nm > 0 {
        Ok(nm)
    } else {
        Err("Must be greater than 0.".into())
    }
}

impl SymbolEditor {
    /// What a box shows: the figure of everything selected that has it, or nothing when they differ.
    fn shown_in(&self, field: Field, unit: Unit) -> String {
        let s = self.history.symbol();
        let length = |nm: i64| unit.show(nm as f64, 3);
        let rows = &self.rows;
        match field {
            Field::Name => return self.name(),
            Field::NameOffset => return length(s.pin_name_offset),
            Field::RowCount => return rows.count.to_string(),
            Field::RowStepX => return length(rows.step.x),
            Field::RowStepY => return length(rows.step.y),
            Field::RowNumbers => return rows.numbers.to_string(),
            Field::Alternate(n) => return s.functions.get(n).map_or_else(String::new, |f| f.name.to_string()),
            _ => {}
        }
        let mut all = self.selection.iter().filter_map(|&item| field.of(s, item, unit));
        let first = all.next().unwrap_or_default();
        if all.all(|v| v == first) { first } else { String::new() }
    }

    /// What a box is about: this version of the symbol, with this selection.
    fn stamp(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        (self.history.version(), &self.selection).hash(&mut hasher);
        hasher.finish()
    }

    /// Keeps what was typed for the row of pins.
    fn choose_rows(&mut self, field: Field, typed: &str, unit: Unit) -> Result<(), String> {
        let rows = &mut self.rows;
        match field {
            Field::RowCount => match typed.trim().parse::<u32>() {
                Ok(n) if (2..=256).contains(&n) => rows.count = n,
                _ => return Err("Enter a whole number from 2 to 256.".into()),
            },
            Field::RowStepX => rows.step.x = amount::length(typed, unit)?,
            Field::RowStepY => rows.step.y = amount::length(typed, unit)?,
            _ => match typed.trim().parse::<i64>() {
                Ok(n) if n != 0 && n.abs() <= 100 => rows.numbers = n,
                _ => return Err("Enter a whole number from -100 to 100, except 0.".into()),
            },
        }
        Ok(())
    }
}

impl Workspace {
    /// Boxes side by side, each under its name, with what is wrong with what was typed under them.
    pub(super) fn symbol_boxes(&mut self, fields: &[Field], window: &mut Window, cx: &mut Context<Self>) -> Div {
        let boxes: Vec<Div> = fields.iter().map(|&f| self.symbol_box(f, window, cx)).collect();
        let editor = self.symbol.open.as_deref();
        let wrong = editor
            .and_then(|e| fields.iter().find_map(|f| e.boxes.wrong(f)))
            .map(str::to_owned);
        let named = fields.iter().map(|f| f.name()).zip(boxes).collect();
        labelled_boxes(named, wrong, &self.theme)
    }

    fn symbol_box(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let unit = self.unit();
        let theme = self.theme.clone();
        let Some(editor) = self.symbol.open.as_deref_mut() else {
            return div();
        };
        let shown = editor.shown_in(field, unit);
        let about = (editor.stamp(), Selection::Nothing);
        let empty = if field == Field::PinName { "None" } else { "Mixed" };
        let entered = move |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
            this.symbol_field_entered(field, leaving, window, cx)
        };
        let make = |window: &mut Window, cx: &mut Context<Self>| new_box(field.name().into(), entered, window, cx);
        editor
            .boxes
            .show(&field, (shown, empty, about), make, &theme, window, cx)
    }

    /// Makes the change that was typed, or says why it cannot be made.
    fn symbol_field_entered(&mut self, field: Field, leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let unit = self.unit();
        let Some(editor) = self.symbol.open.as_deref_mut() else {
            return;
        };
        let Some((words, shown, (stamp, _))) = editor.boxes.typed(&field, cx) else {
            return;
        };
        // What it was about holds only as long as neither the symbol nor the selection has changed.
        if words == shown || stamp != editor.stamp() {
            return self.fill_symbol_box(field, window, cx);
        }
        let is_choice = matches!(
            field,
            Field::RowCount | Field::RowStepX | Field::RowStepY | Field::RowNumbers
        );
        let done = if is_choice {
            editor.choose_rows(field, &words, unit)
        } else {
            field
                .read(&words, unit, editor)
                .and_then(|command| self.apply_to_symbol(&command, cx))
        };
        match done {
            Ok(()) => self.fill_symbol_box(field, window, cx),
            Err(why) if leaving => {
                self.flash(format!("{why} {} wasn't changed.", field.name()), cx);
                self.fill_symbol_box(field, window, cx);
            }
            Err(why) => {
                if let Some(editor) = self.symbol.open.as_deref_mut() {
                    editor.boxes.refuse(&field, why);
                }
            }
        }
        cx.notify();
    }

    fn fill_symbol_box(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        let unit = self.unit();
        let Some(editor) = self.symbol.open.as_deref_mut() else {
            return;
        };
        let (words, about) = (editor.shown_in(field, unit), (editor.stamp(), Selection::Nothing));
        editor.boxes.fill(&field, words, about, window, cx);
    }
}
