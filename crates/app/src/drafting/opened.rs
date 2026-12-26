//! Empty fields that were opened to be filled in, the box for the name of a new one, and the list of what several parts
//! say. They stay in sight until something else is selected, so that nothing moves away under the pointer.

use std::sync::Arc;

use gpui::{Context, Window};

use crate::{
    drafting::Word,
    workspace::{Selection, Workspace},
};

/// What has been opened in the properties panel.
#[derive(Clone, Default)]
pub(crate) struct Opened {
    /// What was selected then. It means nothing for anything else.
    about: Selection,
    pub fields: Vec<Arc<str>>,
    /// The field whose different values are listed.
    pub listed: Option<Arc<str>>,
    /// Whether a new field is being named.
    pub names_one: bool,
    /// The box that the keyboard goes to as soon as it is there.
    next: Option<Word>,
}

impl Workspace {
    /// What is open for what is selected now.
    pub(crate) fn opened(&self) -> Opened {
        let opened = &self.drafting.opened;
        if opened.about == self.selection {
            opened.clone()
        } else {
            Opened::default()
        }
    }

    fn open_more(&mut self) -> &mut Opened {
        if self.drafting.opened.about != self.selection {
            self.drafting.opened = Opened {
                about: self.selection.clone(),
                ..Opened::default()
            };
        }
        &mut self.drafting.opened
    }

    /// Opens an empty field, with the keyboard in it.
    pub(crate) fn open_field(&mut self, name: Arc<str>, cx: &mut Context<Self>) {
        self.keep_open(&name);
        self.drafting.opened.listed = None;
        self.drafting.opened.next = Some(Word::Field(name));
        cx.notify();
    }

    /// Keeps a field in sight though it is empty.
    pub(super) fn keep_open(&mut self, name: &Arc<str>) {
        let fields = &mut self.open_more().fields;
        if !fields.contains(name) {
            fields.push(name.clone());
        }
    }

    pub(crate) fn shut_field(&mut self, name: &str, cx: &mut Context<Self>) {
        self.open_more().fields.retain(|open| **open != *name);
        cx.notify();
    }

    /// Only what says something has a row again.
    pub(crate) fn shut_fields(&mut self) {
        self.drafting.opened = Opened::default();
    }

    /// Lists the different values of a field, or puts the list away.
    pub(crate) fn list_values(&mut self, name: &Arc<str>, cx: &mut Context<Self>) {
        let listed = &mut self.open_more().listed;
        *listed = (listed.as_ref() != Some(name)).then(|| name.clone());
        cx.notify();
    }

    /// Asks for the name of a new field.
    pub(crate) fn ask_field_name(&mut self, cx: &mut Context<Self>) {
        let opened = self.open_more();
        (opened.names_one, opened.next) = (true, Some(Word::NewField));
        cx.notify();
    }

    /// Goes to a box that was asked for, now that it is drawn.
    pub(super) fn go_to_opened(&mut self, word: &Word, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_opened_now(word) {
            self.drafting.boxes.focus(word, window, cx);
        }
    }

    /// Whether a box was asked for just now. It is said once.
    pub(crate) fn is_opened_now(&mut self, word: &Word) -> bool {
        self.drafting.opened.next.take_if(|next| next == word).is_some()
    }

    /// Opens a row for a new field. Nothing is written until it says something, so a name alone changes nothing.
    pub(super) fn field_named(&mut self, name: &str, cx: &mut Context<Self>) -> Result<(), String> {
        if self
            .word_of_selection(&Word::Field(name.into()))
            .is_some_and(|said| said.as_deref() != Some(""))
            || matches!(name, "Reference" | "Value" | "Footprint")
        {
            return Err(format!("A field called {name} already exists."));
        }
        self.open_field(name.into(), cx);
        self.drafting.opened.names_one = false;
        Ok(())
    }
}
