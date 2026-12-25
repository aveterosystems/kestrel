//! The output sets of the project in the window: using one, saving the choices as one, and deleting one.

use ecad_fab::Target;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use super::sets::{self, OutputSet};
use crate::{widgets::heading, workspace::Workspace};

impl Workspace {
    /// The sets to choose from, and a box to save the choices in under a name.
    pub(super) fn output_sets(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![heading("Output sets").into_any_element()];
        if self.design.file.is_none() {
            out.push(self.small_print("Sets are saved in a project. Open one to make them.".to_owned()));
            return out;
        }
        for (i, name) in self.export.sets.iter().enumerate() {
            let on = self.export.set.as_ref() == Some(name);
            let [used, deleted] = [name.clone(), name.clone()];
            out.push(self.saved_row(
                i,
                "set",
                name.clone(),
                on,
                cx.listener(move |this, _, window, cx| this.use_set(&used, window, cx)),
                None,
                cx.listener(move |this, _, _, cx| this.delete_set(&deleted, cx)),
            ));
        }
        let save = cx.listener(|this, _, window, cx| this.save_set(window, cx));
        out.push(self.save_row(&self.inputs.output_set, "Save", save, window, cx));
        let about = "A set keeps the files and choices below. KiCad's job sets read it, for the files KiCad makes too.";
        out.push(
            div()
                .mt(px(2.))
                .child(self.small_print(about.to_owned()))
                .into_any_element(),
        );
        out
    }

    /// Reads the names of the project's sets again.
    pub(super) fn list_sets(&mut self) {
        let folder = self.board_path().parent().map(|f| f.to_owned());
        self.export.sets = folder.map(|f| sets::names(&f)).unwrap_or_default();
        let sets = &self.export.sets;
        self.export.set.take_if(|set| !sets.contains(set));
    }

    /// Takes over the choices of a set and where its files go.
    pub(super) fn use_set(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let board = self.board_path();
        match sets::read(&board, name, &self.settings.export) {
            Ok(OutputSet { choices, destination }) => {
                self.settings.export = choices;
                let place = sets::resolve(&board, &destination);
                let target = if destination.is_zip {
                    Target::Zip(place)
                } else {
                    Target::Folder(place)
                };
                self.settings.export.places.choose(&board, &target);
                self.export.set = Some(name.to_owned());
                self.export.note = None;
                self.inputs
                    .output_set
                    .update(cx, |input, cx| input.set_value(name.to_owned(), window, cx));
                self.save_settings_soon(cx);
            }
            Err(why) => self.export.note = Some(why),
        }
        cx.notify();
    }

    /// Saves the choices as a set, under the name in the box.
    fn save_set(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.inputs.output_set.read(cx).value().trim().to_owned();
        if name.is_empty() {
            self.inputs.output_set.update(cx, |input, cx| input.focus(window, cx));
            return;
        }
        if let Some(why) = sets::refusal(&name) {
            self.export.note = Some(why);
            return cx.notify();
        }
        let board = self.board_path();
        let choices = self.settings.export.clone();
        let Some(target) = self.export_target() else {
            return;
        };
        let (place, is_zip) = match &target {
            Target::Folder(path) => (path, false),
            Target::Zip(path) => (path, true),
        };
        let set = OutputSet {
            destination: sets::destination_of(&board, place, is_zip),
            choices,
        };
        match sets::write(&board, &self.design.board, &name, &set) {
            Ok(()) => {
                self.list_sets();
                self.export.set = Some(name.clone());
                self.export.note = None;
                self.flash(format!("Saved the set {name}."), cx);
            }
            Err(why) => self.export.note = Some(why),
        }
        cx.notify();
    }

    fn delete_set(&mut self, name: &str, cx: &mut Context<Self>) {
        match sets::delete(&self.board_path(), name) {
            Ok(()) => {
                self.list_sets();
                self.flash(format!("Deleted the set {name}."), cx);
            }
            Err(why) => self.export.note = Some(why),
        }
        cx.notify();
    }
}
