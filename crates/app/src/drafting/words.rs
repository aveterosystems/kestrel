//! What the selection on the sheets says, and changing it by typing in the boxes of the properties panel.

use std::sync::Arc;

use ecad_edit::schematic::{Change, Command, FieldSetting, Setting, SheetItem};
use ecad_model::{SchProperty, Schematic};
use ecad_nets::{Item, unescape};
use gpui::{Context, Div, InteractiveElement, ParentElement, Styled, Window, div};

use crate::{
    editing::typed::new_box,
    proposals::TRYING,
    widgets::refusal,
    workspace::{Selection, Workspace},
};

/// What a box is for.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Word {
    /// Of one part, on the sheet on show.
    Reference,
    /// A field of parts or child sheets, by its name.
    Field(Arc<str>),
    /// The name of a field to add.
    NewField,
    /// What labels, pins of sheets and texts say.
    Text,
    /// The file of a child sheet.
    File,
}

impl Word {
    /// What to call it in the panel.
    pub(crate) fn name(&self) -> String {
        match self {
            Self::Reference => "Reference".into(),
            Self::Field(name) if &**name == "Sheetname" => "Name".into(),
            Self::Field(name) => name.to_string(),
            Self::NewField => "New field".into(),
            Self::Text => "Text".into(),
            Self::File => "File".into(),
        }
    }

    /// What it is of one thing. `None` of what has no such words.
    fn of(&self, schematic: &Schematic, on: usize, thing: SheetItem) -> Option<String> {
        let sheet = schematic.sheets.get(thing.sheet as usize)?;
        let field = |fields: &[SchProperty], name: &str| {
            let found = fields.iter().find(|field| &*field.name == name);
            // Files write a lone tilde for a field that says nothing.
            let says = found
                .map(|field| field.text.text.to_string())
                .filter(|text| text != "~");
            Some(says.unwrap_or_default())
        };
        match (self, thing.item) {
            (Self::Reference, Item::Symbol(n)) => {
                let symbol = sheet.symbols.get(n as usize)?;
                let path = &schematic.instances.get(on)?.path;
                let here = symbol.instances.iter().find(|i| i.path == *path);
                Some(here.or(symbol.instances.first())?.reference.to_string())
            }
            (Self::Field(name), Item::Symbol(n)) => field(&sheet.symbols.get(n as usize)?.properties, name),
            (Self::Field(name), Item::Sheet(n)) => field(&sheet.children.get(n as usize)?.properties, name),
            (Self::File, Item::Sheet(n)) => Some(sheet.children.get(n as usize)?.file.to_string()),
            (Self::Text, Item::Label(n)) => Some(unescape(&sheet.labels.get(n as usize)?.text)),
            (Self::Text, Item::SheetPin(n, k)) => {
                let pin = sheet.children.get(n as usize)?.pins.get(k as usize)?;
                Some(unescape(&pin.text))
            }
            (Self::Text, Item::Text(n)) => Some(sheet.texts.get(n as usize)?.text.replace('\n', "\\n")),
            _ => None,
        }
    }

    /// The change that makes it say something else.
    fn set(&self, items: Vec<SheetItem>, words: &str, on: usize) -> Command {
        let field = |name: &str, to| Setting::Field { name: name.into(), to };
        let to = match self {
            Self::Reference => Setting::Reference {
                to: words.into(),
                on: Some(on),
            },
            Self::Field(name) => field(name, FieldSetting::Value(words.into())),
            // shortcut: a box holds one line, so the breaks in a text stand as \n, until boxes can have several lines.
            Self::Text => Setting::Text(words.replace("\\n", "\n").into()),
            Self::File | Self::NewField => Setting::Text(words.into()),
        };
        Command::Set { items, to }
    }
}

impl Workspace {
    /// A box for words of the selection, and under it why they cannot be what was typed.
    pub(crate) fn word_box(&mut self, word: Word, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.box_for(word, false, window, cx)
    }

    /// The same for a row of the panel.
    pub(crate) fn word_row(&mut self, word: Word, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.box_for(word, true, window, cx)
    }

    fn box_for(&mut self, word: Word, in_row: bool, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let shown = self.word_of_selection(&word);
        let placeholder = match (&word, &shown) {
            (Word::NewField, _) => "Name",
            (_, Some(None)) => "Mixed",
            _ => "",
        };
        let shown = shown.flatten().unwrap_or_default();
        let about = (self.drafting.revision, self.selection.clone());
        let entered = {
            let word = word.clone();
            move |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
                this.word_entered(&word, leaving, window, cx)
            }
        };
        let name = word.name().into();
        let make = |window: &mut Window, cx: &mut Context<Self>| new_box(name, entered, window, cx);
        let theme = self.theme.clone();
        let boxes = &mut self.drafting.boxes;
        let body = if in_row {
            let what = (shown, (placeholder, ""), about);
            boxes.show_in_row(&word, what, make, &theme, window, cx)
        } else {
            boxes.show(&word, (shown, placeholder, about), make, &theme, window, cx)
        };
        let refusal = refusal(boxes.wrong(&word), &theme);
        self.go_to_opened(&word, window, cx);
        div()
            .debug_selector(|| format!("box {}", word.name()))
            .flex_1()
            .min_w_0()
            .child(body)
            .children(refusal)
    }

    /// What one thing says, on the sheet on show if it says something else on every sheet.
    pub(crate) fn words_of(&self, word: &Word, thing: SheetItem) -> Option<String> {
        word.of(&self.design.schematic, self.sheet, thing)
    }

    /// What the selection says. `Some(None)` when not all of it says the same.
    pub(crate) fn word_of_selection(&self, word: &Word) -> Option<Option<String>> {
        let things = self.chosen_on_sheets().into_iter();
        let mut all = things.filter_map(|thing| self.words_of(word, thing));
        let first = all.next()?;
        Some(all.all(|other| other == first).then_some(first))
    }

    /// Makes the change that was typed.
    fn word_entered(&mut self, word: &Word, leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((words, shown, about)) = self.drafting.boxes.typed(word, cx) else {
            return;
        };
        let is_empty = |this: &Self| {
            this.word_of_selection(word)
                .flatten()
                .is_some_and(|said| said.is_empty())
        };
        if let (Word::Field(name), true) = (word, leaving && !is_empty(self)) {
            // Where several differ, the list of what they say takes its place again.
            self.shut_field(name, cx);
        }
        // What it was about has other numbers once something else has changed the schematic.
        let holds = about.0 == self.drafting.revision && self.drafting.carried.is_none();
        if words == shown.trim() || !holds {
            return self.drafting.boxes.fill(word, shown, about, window, cx);
        }
        if *word == Word::NewField {
            return match self.field_named(&words, cx) {
                Ok(()) => self.drafting.boxes.fill(word, String::new(), about, window, cx),
                Err(why) if leaving => {
                    self.flash(why, cx);
                    self.drafting.boxes.fill(word, String::new(), about, window, cx);
                }
                Err(why) => self.drafting.boxes.refuse(word, why),
            };
        }
        if let (Word::Field(name), "") = (word, &*words) {
            self.keep_open(name);
        }
        match self.make_it_say(word, &words, &about.1) {
            Ok(change) => {
                // Under another reference a symbol is no longer that part of the board, and it is the symbol that stays.
                if *word == Word::Reference && matches!(about.1, Selection::Parts(_)) && about.1 == self.selection {
                    self.selection = self.selection_of(&self.things_of(&about.1));
                }
                self.schematic_edited(&change, cx);
                let now = self.word_of_selection(word).flatten().unwrap_or_default();
                let about = (self.drafting.revision, self.selection.clone());
                self.drafting.boxes.fill(word, now, about, window, cx);
            }
            Err(why) if leaving => {
                self.flash(format!("{why} {} wasn't changed.", word.name()), cx);
                self.drafting.boxes.fill(word, shown, about, window, cx);
            }
            Err(why) => self.drafting.boxes.refuse(word, why),
        }
        cx.notify();
    }

    /// Gives a field of all that is selected the same words.
    pub(crate) fn give_field(&mut self, name: &Arc<str>, words: &str, _: &mut Window, cx: &mut Context<Self>) {
        if words.is_empty() {
            self.keep_open(name);
        }
        match self.make_it_say(&Word::Field(name.clone()), words, &self.selection.clone()) {
            Ok(change) => self.schematic_edited(&change, cx),
            Err(why) => self.flash(why, cx),
        }
    }

    fn make_it_say(&mut self, word: &Word, words: &str, about: &Selection) -> Result<Change, String> {
        if self.is_trying() {
            return Err(TRYING.into());
        }
        let items = self.things_of(about);
        let command = match (word, &items[..]) {
            (Word::File, [child]) => self.renaming(*child, words)?,
            (Word::File, _) => return Err("Each file needs a unique name.".into()),
            _ => word.set(items, words, self.sheet),
        };
        let outcome = self.drafting.history.apply(&command).map_err(|e| e.to_string())?;
        if outcome.change.is_empty() && !outcome.locked.is_empty() {
            return Err("It is locked.".into());
        }
        Ok(outcome.change)
    }

    /// The command that gives the file of a child sheet another name.
    fn renaming(&self, child: SheetItem, file: &str) -> Result<Command, String> {
        let Item::Sheet(n) = child.item else {
            return Err("Only a sheet has a file.".into());
        };
        let sheets = &self.design.schematic.sheets;
        let old = &sheets[child.sheet as usize].children[n as usize].file;
        let sheet = sheets.iter().position(|sheet| sheet.file == *old);
        let is_free = self.design.schematic_file.as_ref().is_none_or(|f| f.has_room_for(file));
        // With another ending the engine says what is wrong.
        if !is_free && file.ends_with(".kicad_sch") {
            return Err(format!("{file} already exists."));
        }
        Ok(Command::RenameFile {
            sheet: sheet.ok_or("The sheet has no file.")? as u32,
            file: file.into(),
        })
    }
}
