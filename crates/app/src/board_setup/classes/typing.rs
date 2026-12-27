//! The boxes for the names and values of net classes, and what is typed there.

use ecad_actions::{Action, ClassChange, widths::OHMS};
use ecad_edit::{Command, NetEdit};
use ecad_model::{ClassSettings, NetClass};
use gpui::{Context, Div, Styled, TextAlign, Window, prelude::*, px};

use super::ClassBox;
use crate::{
    editing::{amount, typed::new_box},
    workspace::{Selection, Workspace},
};

impl Workspace {
    pub(super) fn class_box(
        &mut self,
        class: &ClassSettings,
        what: ClassBox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let shown = self.class_words(class, what);
        let key = (class.id, what);
        let make = |window: &mut Window, cx: &mut Context<Self>| {
            let entered = move |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
                this.class_entered(key, leaving, window, cx)
            };
            let name = format!("{}, {}", class.values.name, what.title());
            let state = new_box(name.into(), entered, window, cx);
            if what != ClassBox::Name {
                state.update(cx, |state, cx| state.set_text_align(TextAlign::Right, cx));
            }
            state
        };
        let theme = self.theme.clone();
        let about = (0, Selection::Nothing);
        self.classes_page
            .boxes
            .show(&key, (shown, "–", about), make, &theme, window, cx)
            .h(px(23.))
            .px(px(7.))
            .rounded(px(6.))
            .debug_selector(move || format!("{what:?} {}", key.0))
    }

    /// What a box says when nobody types in it.
    fn class_words(&self, class: &ClassSettings, what: ClassBox) -> String {
        let mut values = class.values.clone();
        match what.slot(&mut values) {
            None => values.name.to_string(),
            Some(length) => length.map_or(String::new(), |length| self.unit().show(length as f64, 3)),
        }
    }

    /// Makes the change that was typed, or says why it cannot be done.
    fn class_entered(&mut self, key: (u32, ClassBox), leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (id, what) = key;
        let known = |this: &Self| {
            let classes = &this.design.board.net_settings.classes;
            classes.iter().find(|class| class.id == id).cloned()
        };
        let Some((words, shown, _)) = self.classes_page.boxes.typed(&key, cx) else {
            return;
        };
        let Some(mut to) = known(self) else { return };
        if let Some(ohms) = typed_ohms(&words)
            && matches!(what, ClassBox::Track | ClassBox::PairTrack)
        {
            if !OHMS.contains(&ohms) {
                let (least, most) = (OHMS.start(), OHMS.end());
                self.classes_page
                    .boxes
                    .refuse(&key, format!("Impedances go from {least} to {most} Ω."));
                return cx.notify();
            }
            self.classes_page
                .boxes
                .fill(&key, shown, (0, Selection::Nothing), window, cx);
            let is_pair = what == ClassBox::PairTrack;
            let change = ClassChange {
                class: to.values.name.clone(),
                nets: Vec::new(),
                values: NetClass::default(),
                track_ohms: (!is_pair).then_some(ohms),
                pair_ohms: is_pair.then_some(ohms),
            };
            return self.act(Action::SetNetClass(change), cx);
        }
        let old = to.values.name.clone();
        let read = match what.slot(&mut to.values) {
            _ if words == shown => Ok(()),
            Some(length) if words.is_empty() || words == "–" => {
                *length = None;
                Ok(())
            }
            Some(length) => amount::length(&words, self.unit()).map(|typed| *length = Some(typed)),
            None => {
                to.values.name = words.as_str().into();
                Ok(())
            }
        };
        let edit = NetEdit::Class(Box::new(to));
        let fits = read.map_err(str::to_owned).and_then(|()| {
            let tried = Command::Nets(edit.clone()).on(self.editing.history().board());
            tried.map(|_| ()).map_err(|why| why.to_string())
        });
        match fits {
            Err(why) if !leaving => self.classes_page.boxes.refuse(&key, why),
            fits => {
                match fits {
                    Err(why) => self.flash(format!("{why} {} wasn't changed.", what.title()), cx),
                    Ok(()) if self.change_classes(edit, cx).is_some() && what == ClassBox::Name => {
                        self.say_labels(&old, cx)
                    }
                    Ok(()) => {}
                }
                let now = known(self).map_or(String::new(), |class| self.class_words(&class, what));
                let about = (0, Selection::Nothing);
                self.classes_page.boxes.fill(&key, now, about, window, cx);
            }
        }
        cx.notify();
    }

    /// Adds a class with the next free name, which is ready to be typed over.
    pub(super) fn add_class(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let taken = |name: &str| self.design.board.net_settings.class(name).is_some();
        let Some(name) = (1..).map(|n| format!("Class {n}")).find(|name| !taken(name)) else {
            return;
        };
        let class = NetClass {
            name: name.as_str().into(),
            ..NetClass::default()
        };
        self.change_classes(NetEdit::AddClass(Box::new(ClassSettings::new(class, 0))), cx);
        let Some(class) = self.design.board.net_settings.class(&name).cloned() else {
            return;
        };
        // Its box has to be there before the keyboard can go to it.
        self.class_box(&class, ClassBox::Name, window, cx);
        self.classes_page.boxes.focus(&(class.id, ClassBox::Name), window, cx);
        cx.notify();
    }

    /// Says so when labels on the schematic go on naming a class that has gone or is called something else now.
    pub(super) fn say_labels(&mut self, old: &str, cx: &mut Context<Self>) {
        let assigned = &self.design.board.net_settings.assigned;
        if assigned.values().flatten().any(|class| **class == *old) {
            self.flash(
                format!("Labels on the schematic still say {old}. Change them there."),
                cx,
            );
        }
    }
}

/// The impedance in words such as "90 Ω" or "50ohm". `None` for anything else, such as a length.
fn typed_ohms(words: &str) -> Option<f64> {
    let words = words.trim().to_lowercase();
    // Small omega is what both the letter and the sign for ohms become.
    let units = ["ω", "ohms", "ohm"];
    let number = units.iter().find_map(|unit| words.strip_suffix(unit))?;
    number.trim().replace(',', ".").parse().ok()
}
