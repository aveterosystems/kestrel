//! The units and body styles of the symbol in the properties panel: which is on show, adding and taking away units,
//! the De Morgan body style, whether units are interchangeable, and the other functions of the selected pins.

use ecad_edit::symbol::{Command, SymbolSetting, is_interchangeable, unit_count, unit_letters};
use ecad_model::SymbolDef;
use gpui::{AnyElement, Context, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use crate::{
    overlays::MenuLine,
    symbol_editor::{Field, SymbolEditor, choices::kind_name},
    widgets::{button, tick},
    workspace::Workspace,
};

impl SymbolEditor {
    /// Keeps the unit and body style on show among those the symbol has.
    pub(super) fn keep_unit_sensible(&mut self) {
        let s = self.history.symbol();
        self.unit = self.unit.clamp(1, unit_count(s).max(1));
        if !has_alternate_body(s) {
            self.body = 1;
        }
    }

    /// Shows the unit and body style of what is selected, when that is not on show, as after adding a unit.
    pub(super) fn show_selected_unit(&mut self) {
        let units = &self.history.symbol().units;
        let drawn = self.selection.iter().find_map(|i| units.get(i.unit()? as usize));
        let Some(drawn) = drawn.filter(|d| !ecad_edit::symbol::shows(d, self.unit, self.body)) else {
            return;
        };
        (self.unit, self.body) = (drawn.unit.max(1), drawn.body.max(1));
    }

    /// Shows another unit or body style, with nothing selected, as numbers of things differ between them.
    fn show_unit(&mut self, unit: u32, body: u32) {
        (self.unit, self.body, self.points) = (unit, body, vec![]);
        self.selection.clear();
    }
}

impl Workspace {
    /// The units and body styles, and what is said of them.
    pub(super) fn units_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = self.symbol.open.as_deref() else {
            return div().into_any_element();
        };
        let s = editor.history.symbol();
        let (count, unit, body) = (unit_count(s), editor.unit, editor.body);
        let (alternate, interchangeable) = (has_alternate_body(s), is_interchangeable(s));
        let theme = self.theme.clone();
        let now = format!("Unit {}", unit_letters(unit));
        let chooser = self.choice_box("sym-unit", "Unit shown", now, cx, |this| this.unit_lines());
        let act = |id: &'static str, name: &'static str, command: Command| {
            button(id, name, &theme).on_click(cx.listener(move |this, _, _, cx| this.edit_symbol_with(&command, cx)))
        };
        let buttons = div()
            .flex()
            .gap(px(6.))
            .mb(px(6.))
            .child(act("sym-add-unit", "Add unit", Command::AddUnit { copy: Some(unit) }))
            .when(count > 1, |s| {
                s.child(act("sym-remove-unit", "Remove unit", Command::RemoveUnit(unit)))
            });
        let hidden = tick("sym-hidden", "Show hidden pins", editor.show_hidden, &theme).on_click(cx.listener(
            |this, _, _, cx| {
                if let Some(editor) = this.symbol.open.as_deref_mut() {
                    editor.show_hidden = !editor.show_hidden;
                }
                this.symbol_changed(cx);
            },
        ));
        let mut body_rows = vec![
            chooser.mb(px(6.)).into_any_element(),
            hidden.mb(px(6.)).into_any_element(),
            buttons.into_any_element(),
        ];
        if count > 1 {
            let flip = Command::Symbol(SymbolSetting::Interchangeable(!interchangeable));
            let tick = tick("sym-swap", "Units are interchangeable", interchangeable, &theme);
            body_rows.push(
                tick.on_click(cx.listener(move |this, _, _, cx| this.edit_symbol_with(&flip, cx)))
                    .into_any_element(),
            );
        }
        let styles = tick("sym-demorgan", "De Morgan body style", alternate, &theme)
            .on_click(cx.listener(move |this, _, _, cx| this.edit_symbol_with(&Command::BodyStyles(!alternate), cx)));
        body_rows.push(styles.into_any_element());
        if alternate {
            let other = if body == 1 { 2 } else { 1 };
            let name = if body == 1 {
                "Show the De Morgan body"
            } else {
                "Show the standard body"
            };
            let show = button("sym-body", name, &theme)
                .mt(px(6.))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(editor) = this.symbol.open.as_deref_mut() {
                        editor.show_unit(unit, other);
                    }
                    this.symbol_changed(cx);
                }));
            body_rows.push(show.into_any_element());
        }
        let note = if count == 1 {
            "1 unit".to_owned()
        } else {
            format!("{count} units")
        };
        self.section("Units", note, body_rows, window, cx)
    }

    /// The other functions the selected pin can have, each with its name to type, and one more to add.
    pub(super) fn alternates_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.symbol.open.as_deref()?;
        let [pin] = editor.selected_pins()[..] else { return None };
        let number = pin.number.clone();
        let functions: Vec<(usize, &'static str)> = (0..)
            .zip(&editor.history.symbol().functions)
            .filter(|(_, f)| f.pin == number)
            .map(|(n, f)| (n, kind_name(f.kind)))
            .collect();
        let theme = self.theme.clone();
        let mut body = vec![];
        for (n, kind) in functions {
            let remove = button(("sym-alt-remove", n), "Remove", &theme)
                .on_click(cx.listener(move |this, _, _, cx| this.edit_symbol_with(&Command::RemoveAlternate(n), cx)));
            let name = self.symbol_boxes(&[Field::Alternate(n)], window, cx);
            let row = div()
                .flex()
                .items_end()
                .gap(px(6.))
                .child(name.flex_1())
                .child(remove.mb(px(6.)));
            body.push(row.into_any_element());
            body.push(
                div()
                    .mt(px(-4.))
                    .mb(px(6.))
                    .text_color(theme.ink3)
                    .child(kind)
                    .into_any_element(),
            );
        }
        let add = button("sym-alt-add", "Add function", &theme).on_click(
            cx.listener(move |this, _, _, cx| this.edit_symbol_with(&Command::AddAlternate(number.clone()), cx)),
        );
        body.push(add.into_any_element());
        Some(self.section("Other functions", "", body, window, cx))
    }

    /// The units to show.
    fn unit_lines(&self) -> Vec<MenuLine> {
        let Some(editor) = self.symbol.open.as_deref() else {
            return vec![];
        };
        let (count, now, body) = (unit_count(editor.history.symbol()), editor.unit, editor.body);
        (1..=count.max(1))
            .map(|unit| {
                let name = SharedString::from(format!("Unit {}", unit_letters(unit)));
                MenuLine::new(name, move |this: &mut Workspace, _, cx| {
                    if let Some(editor) = this.symbol.open.as_deref_mut() {
                        editor.show_unit(unit, body);
                    }
                    this.symbol_changed(cx);
                })
                .on(unit == now)
            })
            .collect()
    }
}

impl Workspace {
    /// The strip under the symbol: the unit and body style on show, and how much they hold.
    pub(crate) fn symbol_strip(&self, rect: crate::layout::Rect) -> AnyElement {
        let Some(editor) = self.symbol.open.as_deref() else {
            return div().into_any_element();
        };
        let s = editor.history.symbol();
        let shown = s
            .units
            .iter()
            .filter(|u| ecad_edit::symbol::shows(u, editor.unit, editor.body));
        let pins: usize = shown.clone().map(|u| u.pins.len()).sum();
        let drawings: usize = shown.map(|u| u.shapes.len()).sum();
        let count = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
        let mut words = format!("Unit {} of {}", unit_letters(editor.unit), unit_count(s).max(1));
        if unit_count(s) > 1 {
            words.push_str(if is_interchangeable(s) {
                ", interchangeable"
            } else {
                ", not interchangeable"
            });
        }
        if editor.body == 2 {
            words.push_str(", De Morgan");
        }
        let words = format!("{words} · {} · {}", count(pins, "pin"), count(drawings, "drawing"));
        self.strip("symbol-strip", "Symbol", rect)
            .px(px(12.))
            .text_color(self.theme.ink3)
            .child(words)
            .into_any_element()
    }
}

/// Whether the symbol has the De Morgan body style.
fn has_alternate_body(s: &SymbolDef) -> bool {
    s.units.iter().any(|u| u.body == 2)
}
