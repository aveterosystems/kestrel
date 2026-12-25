//! The boxes in the properties panel where figures of the footprint and its selection are typed. A box shows what the
//! footprint says until someone types in it; Enter, or leaving the box, makes the change, which is one step.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

use ecad_edit::footprint::{Command, Item, PadSetting, Setting, first_point};
use ecad_model::{Footprint, Point};
use gpui::{Context, Div, ParentElement, Styled, Window, div, px};

use crate::{
    editing::{amount, typed::new_box},
    footprint_editor::FootprintEditor,
    settings::Unit,
    workspace::{Selection, Workspace},
};

/// What a box is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Field {
    Name,
    Description,
    X,
    Y,
    Angle,
    Width,
    Text,
    TextSize,
    Number,
    PadWidth,
    PadHeight,
    Drill,
    /// What makes rows of pads, and numbers them, before it is done.
    Columns,
    Rows,
    PitchX,
    PitchY,
    FirstNumber,
}

/// What the boxes that make rows of pads and number them hold, until they are used.
#[derive(Clone, Debug)]
pub(crate) struct RowChoices {
    pub columns: u32,
    pub rows: u32,
    pub pitch: Point,
    pub first: Arc<str>,
}

impl Default for RowChoices {
    fn default() -> Self {
        Self {
            columns: 1,
            rows: 4,
            pitch: Point::new(0, 1_270_000),
            first: "1".into(),
        }
    }
}

impl Field {
    fn name(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Description => "Description",
            Self::X => "X",
            Self::Y => "Y",
            Self::Angle => "Angle",
            Self::Width => "Line width",
            Self::Text => "Text",
            Self::TextSize => "Text height",
            Self::Number => "Number",
            Self::PadWidth => "Width",
            Self::PadHeight => "Height",
            Self::Drill => "Hole",
            Self::Columns => "Columns",
            Self::Rows => "Rows",
            Self::PitchX => "Pitch across",
            Self::PitchY => "Pitch down",
            Self::FirstNumber => "First number",
        }
    }

    /// What it is for one thing, as shown in the box. `None` for what has no such figure.
    fn of(self, f: &Footprint, item: Item, unit: Unit) -> Option<String> {
        let length = |nm: i64| unit.show(nm as f64, 3);
        let pad = |n: u32| f.pads.get(n as usize);
        let text = |item| match item {
            Item::Text(n) => f.texts.get(n as usize),
            Item::Property(n) => f.properties.get(n as usize)?.text.as_ref(),
            _ => None,
        };
        let at = match item {
            Item::Pad(n) => pad(n)?.at,
            Item::Shape(n) => first_point(&f.shapes.get(n as usize)?.kind),
            _ => text(item)?.at,
        };
        Some(match (self, item) {
            (Self::X, _) => length(at.x),
            (Self::Y, _) => length(at.y),
            (Self::Angle, Item::Pad(n)) => angle(pad(n)?.angle),
            (Self::Angle, Item::Text(_) | Item::Property(_)) => angle(text(item)?.angle),
            (Self::Width, Item::Shape(n)) => length(f.shapes.get(n as usize)?.width),
            (Self::Text, Item::Property(n)) => f.properties.get(n as usize)?.value.to_string(),
            (Self::Text, Item::Text(_)) => text(item)?.text.to_string(),
            (Self::TextSize, Item::Text(_) | Item::Property(_)) => length(text(item)?.style.size.1),
            (Self::Number, Item::Pad(n)) => pad(n)?.number.to_string(),
            (Self::PadWidth, Item::Pad(n)) => length(pad(n)?.size.0),
            (Self::PadHeight, Item::Pad(n)) => length(pad(n)?.size.1),
            (Self::Drill, Item::Pad(n)) => length(pad(n)?.drill?.0),
            _ => return None,
        })
    }

    /// The setting typed for what is selected.
    fn read(self, typed: &str, unit: Unit) -> Result<Setting, &'static str> {
        let length = || amount::length(typed, unit);
        let size = || {
            length().and_then(|nm| {
                if nm > 0 {
                    Ok(nm)
                } else {
                    Err("It has to be more than nothing.")
                }
            })
        };
        Ok(match self {
            Self::X => Setting::X(length()?),
            Self::Y => Setting::Y(length()?),
            Self::Angle => Setting::Angle(amount::angle(typed)?),
            Self::Width => Setting::Width(size()?),
            Self::Text => Setting::Text(typed.into()),
            Self::TextSize => Setting::TextSize(size()?),
            Self::Number => Setting::Pad(PadSetting::Number(typed.into())),
            Self::PadWidth => Setting::Pad(PadSetting::Width(size()?)),
            Self::PadHeight => Setting::Pad(PadSetting::Height(size()?)),
            Self::Drill => Setting::Pad(PadSetting::Drill(size()?)),
            _ => return Err("That cannot be typed here."),
        })
    }
}

impl FootprintEditor {
    /// What a box shows: the figure of everything selected that has it, or nothing when they differ.
    fn shown(&self, field: Field, unit: Unit) -> String {
        let f = self.history.footprint();
        let rows = &self.rows;
        let length = |nm: i64| unit.show(nm as f64, 3);
        match field {
            Field::Name => return self.name(),
            Field::Description => return f.description.as_deref().unwrap_or("").to_owned(),
            Field::Columns => return rows.columns.to_string(),
            Field::Rows => return rows.rows.to_string(),
            Field::PitchX => return length(rows.pitch.x),
            Field::PitchY => return length(rows.pitch.y),
            Field::FirstNumber => return rows.first.to_string(),
            _ => {}
        }
        let mut all = self.selection.iter().filter_map(|&item| field.of(f, item, unit));
        let first = all.next().unwrap_or_default();
        if all.all(|v| v == first) { first } else { String::new() }
    }

    /// What a box is about: this version of the footprint, with this selection.
    fn stamp(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        (self.history.version(), &self.selection).hash(&mut hasher);
        hasher.finish()
    }
}

impl Workspace {
    /// Boxes side by side, each under its name, with what is wrong with what was typed under them.
    pub(super) fn footprint_boxes(&mut self, fields: &[Field], window: &mut Window, cx: &mut Context<Self>) -> Div {
        let boxes: Vec<Div> = fields.iter().map(|&f| self.footprint_box(f, window, cx)).collect();
        let wrong = self
            .footprint
            .open
            .as_deref()
            .and_then(|e| fields.iter().find_map(|f| e.boxes.wrong(f)));
        let wrong = wrong.map(str::to_owned);
        let theme = &self.theme;
        let named = fields.iter().zip(boxes).map(|(field, body)| {
            let name = div()
                .text_size(px(12.))
                .text_color(theme.ink3)
                .mb(px(1.))
                .child(field.name());
            div().flex_1().min_w_0().child(name).child(body)
        });
        div()
            .mb(px(6.))
            .child(div().flex().gap(px(6.)).children(named))
            .children(wrong.map(|why| div().mt(px(4.)).text_color(theme.err).child(why)))
    }

    fn footprint_box(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let unit = self.unit();
        let theme = self.theme.clone();
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return div();
        };
        let shown = editor.shown(field, unit);
        let about = (editor.stamp(), Selection::Nothing);
        let empty = if field == Field::Description { "None" } else { "Mixed" };
        let entered = move |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
            this.footprint_field_entered(field, leaving, window, cx)
        };
        let make = |window: &mut Window, cx: &mut Context<Self>| new_box(field.name().into(), entered, window, cx);
        editor
            .boxes
            .show(&field, (shown, empty, about), make, &theme, window, cx)
    }

    /// Makes the change that was typed, or says why it cannot be made.
    fn footprint_field_entered(&mut self, field: Field, leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let unit = self.unit();
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return;
        };
        let Some((words, shown, (stamp, _))) = editor.boxes.typed(&field, cx) else {
            return;
        };
        // What it was about holds only as long as neither the footprint nor the selection has changed.
        if words == shown || stamp != editor.stamp() {
            return self.fill_footprint_box(field, window, cx);
        }
        let is_choice = matches!(
            field,
            Field::Columns | Field::Rows | Field::PitchX | Field::PitchY | Field::FirstNumber
        );
        let done = if is_choice {
            editor.choose_rows(field, &words, unit).map_err(str::to_owned)
        } else {
            let items = editor.selection.clone();
            let command = match field {
                Field::Name => Ok(Command::Rename(words.into())),
                Field::Description => Ok(Command::Describe(Some(words.into()))),
                _ => field.read(&words, unit).map(|to| Command::Set { items, to }),
            };
            command
                .map_err(str::to_owned)
                .and_then(|command| self.apply_to_footprint(&command, cx))
        };
        match done {
            Ok(()) => self.fill_footprint_box(field, window, cx),
            Err(why) if leaving => {
                self.flash(format!("{why} {} stays as it was.", field.name()), cx);
                self.fill_footprint_box(field, window, cx);
            }
            Err(why) => {
                if let Some(editor) = self.footprint.open.as_deref_mut() {
                    editor.boxes.refuse(&field, why);
                }
            }
        }
        cx.notify();
    }

    fn fill_footprint_box(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        let unit = self.unit();
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return;
        };
        let (words, about) = (editor.shown(field, unit), (editor.stamp(), Selection::Nothing));
        editor.boxes.fill(&field, words, about, window, cx);
    }
}

impl FootprintEditor {
    /// Keeps what was typed for the rows of pads and their numbers.
    fn choose_rows(&mut self, field: Field, typed: &str, unit: Unit) -> Result<(), &'static str> {
        let count = || match typed.parse::<u32>() {
            Ok(n) if (1..=100).contains(&n) => Ok(n),
            _ => Err("A whole number from 1 to 100."),
        };
        let rows = &mut self.rows;
        match field {
            Field::Columns => rows.columns = count()?,
            Field::Rows => rows.rows = count()?,
            Field::PitchX => rows.pitch.x = amount::length(typed, unit)?,
            Field::PitchY => rows.pitch.y = amount::length(typed, unit)?,
            _ if typed.trim().is_empty() => return Err("Pads need a number to start from."),
            _ => rows.first = typed.trim().into(),
        }
        Ok(())
    }
}

fn angle(degrees: f64) -> String {
    format!("{}", (degrees * 100.).round() / 100.)
}
