//! What symbols and child sheets say about themselves: their fields and the unit. All of it is changed right here, for
//! everything that is selected at once.

use std::sync::Arc;

use ecad_edit::schematic::{Command, FieldSetting, Setting, SheetItem};
use ecad_model::{SchProperty, Symbol};
use ecad_nets::Item;
use gpui::{
    AnyElement, Context, Div, IntoElement, MouseButton, ParentElement, SharedString, Styled, Window, div, prelude::*,
    px,
};

use crate::{
    drafting::Word,
    overlays::{MenuLine, OverlayContent},
    widgets::{
        icon_button, icons, opens, press, row_chooser,
        rows::{ROW, named},
        tip,
    },
    workspace::Workspace,
};

/// Fields that belong to every part, so they cannot be taken away.
const KEPT: [&str; 5] = ["Reference", "Value", "Footprint", "Datasheet", "Description"];

/// Those that always have a row, in this order, empty or not.
const FIRST: [&str; 3] = ["Reference", "Value", "Footprint"];

/// A field of everything that is selected.
#[derive(Clone)]
pub(super) struct FieldRow {
    pub name: Arc<str>,
    /// Whether it is drawn with every one of them. `None` of one that they do not have yet.
    is_shown: Option<bool>,
    is_empty: bool,
}

impl Workspace {
    /// The fields of the symbols that are selected.
    pub(super) fn fields_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let mut symbols = self.chosen_on_sheets();
        symbols.retain(|i| matches!(i.item, Item::Symbol(_)));
        if symbols.is_empty() {
            return None;
        }
        let opened = self.opened();
        let (rows, empty): (Vec<_>, Vec<_>) = self
            .fields_of(&symbols)
            .into_iter()
            .partition(|field| !field.is_empty || FIRST.contains(&&*field.name) || opened.fields.contains(&field.name));
        let is_power = self
            .symbols_at(&symbols)
            .any(|s| s.properties[..].iter().any(is_power_name));
        let mut out: Vec<AnyElement> = vec![];
        for field in &rows {
            match &*field.name {
                "Reference" if symbols.len() > 1 => {}
                "Footprint" => out.push(self.footprint_row(field, &symbols, cx)),
                _ => out.push(self.field_row(field, &symbols, window, cx)),
            }
        }
        if !is_power {
            out.extend(self.unit_row(&symbols, cx));
            out.push(self.add_fields(&empty, opened.names_one, window, cx));
        }
        Some(self.section("Part", "", out, window, cx))
    }

    /// The name and file of the child sheet that is selected.
    pub(super) fn frame_section(
        &mut self,
        frames: &[SheetItem],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if frames.len() > 1 {
            return None;
        }
        let words = [Word::Field("Sheetname".into()), Word::File];
        let mut rows: Vec<AnyElement> = vec![];
        for word in words {
            let name = word.name();
            let body = self.word_row(word, window, cx);
            rows.push(named(&self.theme, name, body).into_any_element());
        }
        Some(self.section("Sheet", "", rows, window, cx))
    }

    fn symbols_at<'a>(&'a self, items: &'a [SheetItem]) -> impl Iterator<Item = &'a Symbol> {
        let sheets = &self.design.schematic.sheets;
        items.iter().filter_map(|item| {
            let Item::Symbol(n) = item.item else { return None };
            sheets.get(item.sheet as usize)?.symbols.get(n as usize)
        })
    }

    /// The fields that all of them have, those that every part has first, and then the new ones that are open.
    fn fields_of(&self, symbols: &[SheetItem]) -> Vec<FieldRow> {
        let Some(first) = self.symbols_at(symbols).next() else {
            return vec![];
        };
        let row = |field: &SchProperty| {
            let of = |s: &Symbol| {
                let found = s.properties.iter().find(|other| other.name == field.name)?;
                Some((found.text.visible, matches!(&*found.text.text, "" | "~")))
            };
            let all: Vec<_> = self.symbols_at(symbols).map(of).collect::<Option<_>>()?;
            Some(FieldRow {
                name: field.name.clone(),
                is_shown: Some(all.iter().all(|field| field.0)),
                is_empty: all.iter().all(|field| field.1),
            })
        };
        let mut fields: Vec<_> = first.properties.iter().filter_map(row).collect();
        fields.sort_by_key(|field| {
            FIRST
                .iter()
                .position(|first| *first == &*field.name)
                .unwrap_or(FIRST.len())
        });
        let known: Vec<_> = fields.iter().map(|field| field.name.clone()).collect();
        let says_nothing = |name: &Arc<str>| {
            self.word_of_selection(&Word::Field(name.clone()))
                .flatten()
                .is_some_and(|said| said.is_empty())
        };
        // Files may leave these out where they are empty.
        let usual = ["Datasheet", "Description"]
            .map(Arc::<str>::from)
            .into_iter()
            .filter(says_nothing);
        let mut new: Vec<_> = usual
            .chain(self.opened().fields)
            .filter(|name| !known.contains(name))
            .collect();
        new.sort_unstable();
        new.dedup();
        fields.extend(new.into_iter().map(|name| FieldRow {
            name,
            is_shown: None,
            is_empty: true,
        }));
        fields
    }

    fn field_row(
        &mut self,
        field: &FieldRow,
        symbols: &[SheetItem],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let word = if &*field.name == "Reference" {
            Word::Reference
        } else {
            Word::Field(field.name.clone())
        };
        let body = self.word_row(word, window, cx);
        let end = self.field_end(field, symbols, cx);
        named(
            &self.theme,
            field.name.to_string(),
            div().relative().child(body).child(end),
        )
        .into_any_element()
    }

    /// What can be done with a field besides typing: showing it on the sheet, and taking it away. It is there while the
    /// row is pointed at, or while the keyboard goes from one thing to the next.
    pub(super) fn field_end(&self, field: &FieldRow, symbols: &[SheetItem], cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let id = |what: &str| SharedString::from(format!("{what} {}", field.name));
        let set = |to: FieldSetting| {
            let name = field.name.clone();
            Command::Set {
                items: symbols.to_vec(),
                to: Setting::Field { name, to },
            }
        };
        let show = field.is_shown.map(|is_shown| {
            let (name, about) = if is_shown {
                ("On sheet", "Hide it on the sheet")
            } else {
                ("Hidden", "Show it on the sheet")
            };
            let (over, to) = (theme.ink, set(FieldSetting::Visible(!is_shown)));
            press(id("show"), about, theme)
                .debug_selector(|| format!("show {}", field.name))
                .px(px(5.))
                .rounded(px(5.))
                .text_size(px(12.))
                .text_color(theme.ink3)
                .hover(move |s| s.text_color(over))
                .tooltip(tip(theme, about, String::new()))
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| drop(this.draft(&to, cx))))
        });
        let remove = (!KEPT.contains(&&*field.name)).then(|| {
            let to = field.is_shown.map(|_| set(FieldSetting::Remove));
            let name = field.name.clone();
            icon_button(id("remove"), "Remove this field", icons::CLOSE, true, theme)
                .debug_selector(|| format!("remove {}", field.name))
                .size(px(20.))
                .tooltip(tip(theme, "Remove this field", String::new()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.shut_field(&name, cx);
                    if let Some(to) = &to {
                        this.draft(to, cx);
                    }
                }))
        });
        div()
            .absolute()
            .top(px(1.))
            .right(px(1.))
            .h(px(25.))
            .pl(px(4.))
            .pr(px(3.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .bg(theme.field)
            // It must not hide the row from the pointer, which would take it away again, but a press is not for the box.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(!self.by_tab, |s| s.opacity(0.).group_hover(ROW, |s| s.opacity(1.)))
            .children(show)
            .children(remove)
    }

    /// Which unit of its part it is, for parts that have several.
    fn unit_row(&mut self, symbols: &[SheetItem], cx: &mut Context<Self>) -> Option<AnyElement> {
        let sheets = &self.design.schematic.sheets;
        let units = |item: &SheetItem| {
            let sheet = &sheets[item.sheet as usize];
            let def = sheet
                .library
                .get(self.symbols_at(std::slice::from_ref(item)).next()?.def?)?;
            def.units.iter().map(|unit| unit.unit).max()
        };
        let count = symbols.iter().filter_map(units).min().filter(|count| *count > 1)?;
        let path = &self.design.schematic.instances.get(self.sheet)?.path;
        let unit = |s: &Symbol| s.instances.iter().find(|i| i.path == *path).map_or(s.unit, |i| i.unit);
        let mut now = self.symbols_at(symbols).map(unit);
        let first = now.next()?;
        let on = now.all(|unit| unit == first).then_some(first);
        let name = on.map_or("Mixed".into(), |unit| format!("{} of {count}", letter(unit)));
        let button = row_chooser("unit", "Unit", name, &self.theme);
        let symbols = symbols.to_vec();
        let button = opens(button, cx, move |this, at, window, cx| {
            let line = |unit: u32| {
                let to = Setting::Unit {
                    to: unit,
                    on: Some(this.sheet),
                };
                let set = Command::Set {
                    items: symbols.clone(),
                    to,
                };
                let line = MenuLine::new(format!("Unit {}", letter(unit)), move |this, _, cx| {
                    drop(this.draft(&set, cx));
                });
                Some(line.on(on == Some(unit)))
            };
            let list = (1..=count).map(line).collect();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        Some(named(&self.theme, "Unit", div().child(button)).into_any_element())
    }
}

/// Power symbols are no parts, and have a reference that nobody sees.
fn is_power_name(field: &SchProperty) -> bool {
    &*field.name == "Reference" && field.text.text.starts_with('#')
}

/// A for the first unit. Few parts have more units than there are letters, and those go by their number.
fn letter(unit: u32) -> String {
    let letter = u8::try_from(unit).ok().filter(|unit| (1..=26).contains(unit));
    letter.map_or(unit.to_string(), |unit| char::from(b'A' + unit - 1).to_string())
}
