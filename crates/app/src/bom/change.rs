//! What the user does to the columns on show and to the presets.

use ecad_fab::Column;
use gpui::{Context, Pixels, Window};

use super::{ColumnSet, presets::is_built_in};
use crate::{overlays::MenuLine, widgets::name_from, workspace::Workspace};

impl Workspace {
    pub(crate) fn change_columns(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut ColumnSet)) {
        change(&mut self.settings.bom.now);
        self.save_settings_soon(cx);
        cx.notify();
    }

    /// Shows a column that the design can fill, or hides it. The last one stays, as a list of nothing helps nobody.
    pub(crate) fn turn_column(&mut self, column: &Column, cx: &mut Context<Self>) {
        self.list_parts();
        let list = self.bom.list.clone();
        match list.columns.iter().find(|c| c.is(column)) {
            Some(_) if list.columns.len() == 1 => self.flash("A list needs at least one column.", cx),
            Some(shown) => self.change_columns(cx, |set| set.hide(shown)),
            None => self.change_columns(cx, |set| set.show(column.clone())),
        }
    }

    /// Moves a column of the list to where another one is now, or to the end.
    pub(super) fn move_column(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let list = self.bom.list.clone();
        let next = list.columns.get(to).map(|c| &c.column);
        if let Some(moved) = list.columns.get(from) {
            self.change_columns(cx, |set| set.move_before(&moved.column, next));
        }
    }

    /// What a right click on a title offers.
    pub(super) fn column_menu(&mut self, at: usize, x: Pixels, y: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        let list = self.bom.list.clone();
        let Some(shown) = list.columns.get(at) else {
            return;
        };
        let sort = |name: &'static str, down: bool| {
            let column = shown.column.clone();
            let on = self.settings.bom.now.sort == Some((column.clone(), down));
            let turn = move |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
                let sort = (!on).then(|| (column.clone(), down));
                this.change_columns(cx, |set| set.sort = sort);
            };
            Some(MenuLine::new(name, turn).on(on))
        };
        let mut lines = vec![sort("Sort upwards", false), sort("Sort downwards", true), None];
        if at > 0 {
            lines.push(Some(MenuLine::new("Move left", move |this, _, cx| {
                this.move_column(at, at - 1, cx)
            })));
        }
        if at + 1 < list.columns.len() {
            lines.push(Some(MenuLine::new("Move right", move |this, _, cx| {
                this.move_column(at, at + 2, cx)
            })));
        }
        let column = shown.column.clone();
        lines.push(Some(MenuLine::new(
            format!("Hide {}", shown.title),
            move |this, _, cx| {
                this.turn_column(&column, cx);
            },
        )));
        lines.push(None);
        lines.push(self.command_item("bomcolumns"));
        self.open_menu_at(lines, x.into(), y.into(), window, cx);
    }

    pub(crate) fn use_preset(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(set) = self.settings.bom.preset(name) {
            self.change_columns(cx, |now| *now = set);
        }
    }

    /// Saves the columns on show under the name in the box, or gives a preset that name.
    pub(crate) fn save_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = name_from(&self.inputs.preset, window, cx) else {
            return;
        };
        if is_built_in(&name) {
            self.flash(format!("{name} comes with the app. Choose another name."), cx);
            return;
        }
        let own = &mut self.settings.bom.own;
        if self.bom.renaming.as_ref().is_some_and(|was| *was != name) && own.contains_key(&name) {
            self.flash(format!("There is another preset called {name}."), cx);
            return;
        }
        let note = match self.bom.renaming.take().and_then(|was| Some((own.remove(&was)?, was))) {
            Some((set, was)) => {
                own.insert(name.clone(), set);
                format!("{was} is now called {name}.")
            }
            None => {
                own.insert(name.clone(), self.settings.bom.now.clone());
                format!("Saved the columns as {name}.")
            }
        };
        self.save_settings_soon(cx);
        self.flash(note, cx);
        cx.notify();
    }

    /// Puts the name of a preset in the box, to be changed there.
    pub(super) fn rename_preset(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.inputs.preset.update(cx, |input, cx| {
            input.set_value(name.clone(), window, cx);
            input.focus(window, cx);
        });
        self.bom.renaming = Some(name);
        cx.notify();
    }

    pub(super) fn delete_preset(&mut self, name: &str, cx: &mut Context<Self>) {
        self.settings.bom.own.remove(name);
        self.bom.renaming.take_if(|renamed| renamed == name);
        self.save_settings_soon(cx);
        cx.notify();
    }
}
