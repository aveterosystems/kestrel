//! What symbols and child sheets say about themselves: their fields, and what is made of them. All of it is changed
//! right here, for everything that is selected at once.

use std::sync::Arc;

use ecad_edit::schematic::{Command, FieldSetting, Setting, SheetItem};
use ecad_model::{SchProperty, Symbol};
use ecad_nets::Item;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use crate::{
    commands::{COMMANDS, index},
    drafting::{Mark, Marked, Word},
    overlays::{MenuLine, OverlayContent},
    widgets::{chooser, icon_button, icons, mixed_tick, opens},
    workspace::Workspace,
};

/// Fields that belong to every part, so they cannot be taken away.
const KEPT: [&str; 5] = ["Reference", "Value", "Footprint", "Datasheet", "Description"];

/// A field of everything that is selected.
struct FieldRow {
    name: Arc<str>,
    /// Whether it is drawn with every one of them.
    is_shown: bool,
}

impl Workspace {
    /// The fields and switches of the symbols that are selected.
    pub(super) fn symbol_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let items = self.chosen_on_sheets();
        let symbols: Vec<SheetItem> = items
            .into_iter()
            .filter(|i| matches!(i.item, Item::Symbol(_)))
            .collect();
        if symbols.is_empty() {
            return vec![];
        }
        let fields = self.fields_of(&symbols);
        let is_power = self
            .symbols_at(&symbols)
            .any(|s| s.properties[..].iter().any(is_power_name));
        let mut rows: Vec<AnyElement> = vec![];
        for field in fields
            .iter()
            .filter(|field| symbols.len() == 1 || &*field.name != "Reference")
        {
            rows.push(self.field_row(field, &symbols, window, cx));
        }
        if !is_power {
            rows.extend(self.unit_row(&symbols, cx));
            rows.push(self.word_box(Word::NewField, window, cx).mt(px(6.)).into_any_element());
        }
        let mut out = vec![self.section("Fields", "", rows, window, cx)];
        if !is_power {
            let switches = self.mark_switches(cx);
            out.push(self.section("Assembly", "", switches, window, cx));
        }
        out
    }

    /// The name, file and switches of the child sheets that are selected.
    pub(super) fn frame_section(
        &mut self,
        frames: Vec<SheetItem>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut words = vec![];
        if frames.len() == 1 {
            words = vec![Word::Field("Sheetname".into()), Word::File];
        }
        let mut rows: Vec<AnyElement> = vec![];
        for word in words {
            let name = word.name();
            let body = self.word_box(word, window, cx);
            rows.push(self.named(name, body).into_any_element());
        }
        rows.extend(self.mark_switches(cx));
        vec![self.section("Sheet", "", rows, window, cx)]
    }

    /// A name with a box beside it.
    pub(super) fn named(&self, name: impl Into<SharedString>, body: Div) -> Div {
        let name = div()
            .flex_none()
            .w(px(84.))
            .truncate()
            .text_color(self.theme.ink3)
            .child(name.into());
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .mb(px(4.))
            .child(name)
            .child(body)
    }

    fn symbols_at<'a>(&'a self, items: &'a [SheetItem]) -> impl Iterator<Item = &'a Symbol> {
        let sheets = &self.design.schematic.sheets;
        items.iter().filter_map(|item| {
            let Item::Symbol(n) = item.item else { return None };
            sheets.get(item.sheet as usize)?.symbols.get(n as usize)
        })
    }

    /// The fields that all of them have, in the order of the first one.
    fn fields_of(&self, symbols: &[SheetItem]) -> Vec<FieldRow> {
        let Some(first) = self.symbols_at(symbols).next() else {
            return vec![];
        };
        let row = |field: &SchProperty| {
            let same = |s: &Symbol| {
                let found = s.properties.iter().find(|other| other.name == field.name);
                found.map(|field| field.text.visible)
            };
            let shown: Option<Vec<bool>> = self.symbols_at(symbols).map(same).collect();
            Some(FieldRow {
                name: field.name.clone(),
                is_shown: shown?.into_iter().all(|shown| shown),
            })
        };
        first.properties.iter().filter_map(row).collect()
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
        let body = self.word_box(word, window, cx);
        let id = |what: &str| SharedString::from(format!("{what} {}", field.name));
        let (about, picture) = if field.is_shown {
            ("Hide it on the sheet", icons::EYE)
        } else {
            ("Show it on the sheet", icons::EYE_OFF)
        };
        let set = |to: FieldSetting| {
            let to = Setting::Field {
                name: field.name.clone(),
                to,
            };
            Command::Set {
                items: symbols.to_vec(),
                to,
            }
        };
        let show = set(FieldSetting::Visible(!field.is_shown));
        let eye = icon_button(id("show"), about, picture, true, &self.theme)
            .debug_selector(|| format!("show {}", field.name))
            .when(!field.is_shown, |s| s.opacity(0.55))
            .on_click(cx.listener(move |this, _, _, cx| drop(this.draft(&show, cx))));
        let remove = set(FieldSetting::Remove);
        let remove = (!KEPT.contains(&&*field.name)).then(|| {
            icon_button(id("remove"), "Remove this field", icons::CLOSE, true, &self.theme)
                .debug_selector(|| format!("remove {}", field.name))
                .on_click(cx.listener(move |this, _, _, cx| drop(this.draft(&remove, cx))))
        });
        let row = self.named(field.name.to_string(), body);
        row.child(div().flex().flex_none().mx(px(-6.)).child(eye).children(remove))
            .into_any_element()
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
        let theme = &self.theme;
        let button = chooser("unit", "Unit", name, theme)
            .w_full()
            .h(px(27.))
            .px(px(9.))
            .rounded(px(7.))
            .border_1()
            .border_color(theme.line)
            .bg(theme.field);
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
        Some(
            self.named("Unit", div().flex_1().min_w_0().child(button))
                .into_any_element(),
        )
    }

    /// What they are kept out of. A mark that only some of them have stands half way.
    fn mark_switches(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let switch = |mark: Mark| {
            let on = match self.has_mark(mark) {
                Marked::Nothing => return None,
                Marked::Some => None,
                all => Some(all == Marked::Yes),
            };
            let (id, name) = (mark.command(), index(mark.command()).map_or("", |i| COMMANDS[i].title));
            let press = cx.listener(move |this, _, window, cx| this.run(id, window, cx));
            let switch = mixed_tick(id, name, on, &self.theme)
                .debug_selector(|| name.into())
                .on_click(press);
            Some(switch.into_any_element())
        };
        Mark::ALL.into_iter().filter_map(switch).collect()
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
