//! Looking for words in the texts of a schematic, and what to set so that others stand in their place.

use std::collections::HashSet;
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Item, unescape};
use regex::{NoExpand, Regex, RegexBuilder};

use super::command::{FieldSetting, Setting};
use super::item::SheetItem;

/// What to look for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub text: String,
    pub match_case: bool,
    /// Letters, digits and underscores may not go on beside what is found.
    pub whole_words: bool,
    /// `*` stands for any letters and `?` for any one of them, and the whole text has to fit.
    pub wildcards: bool,
    pub within: Searched,
    /// Looks in fields that are not shown too.
    pub hidden: bool,
}

/// Which texts to look in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Searched {
    #[default]
    All,
    /// Labels, the pins of child sheets, and the values of power symbols.
    NetNames,
    References,
}

/// A text that fits, on one use of its sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// A place in [`Schematic::instances`].
    pub instance: usize,
    pub item: SheetItem,
    /// What it says, as people read it.
    pub says: Arc<str>,
    text: Text,
    /// What is locked can only be read.
    pub is_fixed: bool,
}

impl Found {
    /// Whether the other one is the same text, whatever it says by now.
    pub fn is_where(&self, other: &Self) -> bool {
        (self.instance, self.item, &self.text) == (other.instance, other.item, &other.text)
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Text {
    Reference,
    Field(Arc<str>),
    Whole,
}

/// Something to look for, ready to be compared with many texts.
pub struct Search {
    pattern: Regex,
    within: Searched,
    hidden: bool,
}

impl Search {
    /// `None` when there is nothing to look for.
    pub fn new(wanted: &Wanted) -> Option<Self> {
        if wanted.text.is_empty() {
            return None;
        }
        let mut pattern = regex::escape(&wanted.text);
        if wanted.wildcards {
            pattern = format!("^{}$", pattern.replace(r"\*", ".*").replace(r"\?", "."));
        } else if wanted.whole_words {
            pattern = format!(r"\b{{start-half}}{pattern}\b{{end-half}}");
        }
        let pattern = RegexBuilder::new(&pattern)
            .case_insensitive(!wanted.match_case)
            .dot_matches_new_line(true)
            .build();
        Some(Self {
            pattern: pattern.ok()?,
            within: wanted.within,
            hidden: wanted.hidden,
        })
    }

    /// Everything that fits, on one use of a sheet or on all of them, sheet by sheet and from the top left.
    pub fn on(&self, schematic: &Schematic, instance: Option<usize>) -> Vec<Found> {
        let uses = schematic.instances.iter().enumerate();
        uses.filter(|(n, _)| instance.is_none_or(|only| only == *n))
            .filter_map(|(n, of)| Some((n, of, schematic.sheets.get(of.sheet)?)))
            .flat_map(|(n, of, sheet)| {
                let mut found = OnSheet {
                    search: self,
                    instance: n,
                    sheet: of.sheet as u32,
                    locked: &sheet.locked,
                    is_fixed: false,
                    found: vec![],
                };
                found.look_through(sheet, &of.path);
                found.found.sort_by_key(|(at, _)| (at.y, at.x));
                found.found.into_iter().map(|(_, found)| found)
            })
            .collect()
    }

    /// What to set so that every place that fits in this text says `with`. `None` for what cannot be changed.
    pub fn replaced(&self, found: &Found, with: &str) -> Option<(SheetItem, Setting)> {
        if found.is_fixed {
            return None;
        }
        let to: Arc<str> = self.pattern.replace_all(&found.says, NoExpand(with)).into();
        let setting = match &found.text {
            Text::Reference => Setting::Reference {
                to,
                on: Some(found.instance),
            },
            Text::Field(name) => Setting::Field {
                name: name.clone(),
                to: FieldSetting::Value(to),
            },
            Text::Whole => Setting::Text(to),
        };
        Some((found.item, setting))
    }
}

/// What was found on one use of a sheet so far, with where it stands.
struct OnSheet<'s> {
    search: &'s Search,
    instance: usize,
    sheet: u32,
    locked: &'s HashSet<u32>,
    /// Of what is looked at now.
    is_fixed: bool,
    found: Vec<(Point, Found)>,
}

impl OnSheet<'_> {
    fn is_locked(&self, src: Source) -> bool {
        src.is_some_and(|src| self.locked.contains(&src))
    }

    fn look_through(&mut self, sheet: &Sheet, path: &Arc<str>) {
        let within = self.search.within;
        for (n, symbol) in (0..).zip(sheet.symbols.iter()) {
            self.is_fixed = self.is_locked(symbol.src);
            self.look_at_symbol(n, symbol, sheet, path);
        }
        if within != Searched::References {
            for (n, label) in (0..).zip(sheet.labels.iter()) {
                self.is_fixed = self.is_locked(label.src);
                self.look_at_label(Item::Label(n), label);
            }
            for (n, child) in (0..).zip(sheet.children.iter()) {
                self.is_fixed = self.is_locked(child.src);
                for (p, pin) in (0..).zip(&child.pins) {
                    self.look_at_label(Item::SheetPin(n, p), pin);
                }
            }
        }
        if within == Searched::All {
            for (n, child) in (0..).zip(sheet.children.iter()) {
                self.is_fixed = self.is_locked(child.src);
                // The file is no text of the drawing: another name would be another sheet.
                let fields = child.properties.iter().filter(|f| &*f.name != "Sheetfile");
                fields.for_each(|f| self.look_at_field(Item::Sheet(n), f));
            }
            for (n, text) in (0..).zip(sheet.texts.iter()) {
                self.is_fixed = self.is_locked(text.src);
                self.look_at(Item::Text(n), text.at, &text.text, Text::Whole);
            }
            for (n, table) in (0..).zip(sheet.tables.iter()) {
                self.is_fixed = self.is_locked(table.src);
                for cell in (0..table.cells.len()).filter(|&k| !table.cells[k].is_covered()) {
                    let (at, says) = (table.cell_area(cell).min, &table.cells[cell].text);
                    self.look_at(Item::Cell(n, cell as u32), at, says, Text::Whole);
                }
            }
        }
    }

    fn look_at_symbol(&mut self, n: u32, symbol: &Symbol, sheet: &Sheet, path: &Arc<str>) {
        let within = self.search.within;
        let is_power = symbol.def.and_then(|d| sheet.library.get(d)).is_some_and(|d| d.power);
        for (f, field) in (0..).zip(&symbol.properties) {
            let item = Item::Field(n, f);
            if &*field.name == "Reference" {
                let here = symbol.instances.iter().find(|i| i.path == *path);
                let says = here.map_or(&field.text.text, |i| &i.reference);
                // Those of power symbols are only for the program.
                let is_read = field.text.visible || self.search.hidden;
                if within != Searched::NetNames && is_read && !says.starts_with('#') {
                    self.look_at(item, field.text.at, says, Text::Reference);
                }
            } else if within == Searched::All || within == Searched::NetNames && is_power && &*field.name == "Value" {
                self.look_at_field(item, field);
            }
        }
    }

    fn look_at_label(&mut self, item: Item, label: &Label) {
        // A directive has no name, but fields.
        if label.kind != LabelKind::Directive {
            self.look_at(item, label.at, &unescape(&label.text).into(), Text::Whole);
        }
        if self.search.within == Searched::All && matches!(item, Item::Label(_)) {
            label.properties.iter().for_each(|f| self.look_at_field(item, f));
        }
    }

    fn look_at_field(&mut self, item: Item, field: &SchProperty) {
        if field.text.visible || self.search.hidden {
            let text = Text::Field(field.name.clone());
            self.look_at(item, field.text.at, &field.text.text, text);
        }
    }

    fn look_at(&mut self, item: Item, at: Point, says: &Arc<str>, text: Text) {
        if self.search.pattern.is_match(says) {
            let found = Found {
                instance: self.instance,
                item: SheetItem {
                    sheet: self.sheet,
                    item,
                },
                says: says.clone(),
                text,
                is_fixed: self.is_fixed,
            };
            self.found.push((at, found));
        }
    }
}
