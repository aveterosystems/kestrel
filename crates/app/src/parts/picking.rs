//! Choosing another footprint for symbols, from a list that opens under the row that shows the one they have: first
//! those that suit the symbol, and with words typed any in the libraries.

use ecad_edit::schematic::{Command, FieldSetting, Setting, SheetItem};
use ecad_nets::Item;
use ecad_parts::{Index, footprints_for};
use gpui::{Context, Keystroke, Task, Window};

use crate::{
    drafting::Word, layout::Rect, overlays::OverlayContent, parts::reading::in_background, workspace::Workspace,
};

/// How many footprints the list names at most. With more, another word finds the right one sooner than looking.
const MOST: usize = 300;

/// What the list is for, and what is in it.
#[derive(Default)]
pub(super) struct Picking {
    symbols: Vec<SheetItem>,
    /// The library and name of their symbol.
    symbol: String,
    /// The one they have now. Empty when they have none, or not the same.
    pub now: String,
    /// Those that suit the symbol, the likeliest first, once that is known.
    pub suited: Option<Vec<String>>,
    finding: Option<Task<()>>,
    /// The words typed, and what they found.
    asked: String,
    found: Vec<String>,
    /// The line that Enter takes.
    pub at: usize,
}

impl Picking {
    /// The footprints in the list. An empty one stands for none.
    pub fn listed(&self) -> Vec<String> {
        if !self.asked.is_empty() {
            return self.found.clone();
        }
        let none = (!self.now.is_empty()).then(String::new);
        none.into_iter().chain(self.suited.iter().flatten().cloned()).collect()
    }
}

impl Workspace {
    /// Opens the list for the symbols that are selected.
    pub(crate) fn open_footprints(&mut self, under: Rect, window: &mut Window, cx: &mut Context<Self>) {
        let mut symbols = self.chosen_on_sheets();
        symbols.retain(|thing| matches!(thing.item, Item::Symbol(_)));
        let first = symbols.first().and_then(|thing| {
            let Item::Symbol(n) = thing.item else { return None };
            self.design
                .schematic
                .sheets
                .get(thing.sheet as usize)?
                .symbols
                .get(n as usize)
        });
        let symbol = first.map(|symbol| symbol.id.to_string()).unwrap_or_default();
        let now = self.word_of_selection(&Word::Field("Footprint".into())).flatten();
        self.parts.picking = Picking {
            symbols,
            symbol,
            now: now.unwrap_or_default(),
            ..Picking::default()
        };
        self.open_overlay(OverlayContent::Footprints, under, window, cx);
        self.inputs.part_footprint.clone().update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
    }

    /// Finds what suits the symbol, unless that is known or under way.
    pub(super) fn find_suited(&mut self, cx: &mut Context<Self>) {
        self.need_libraries(cx);
        let parts = &mut self.parts;
        if parts.picking.suited.is_some() || parts.picking.finding.is_some() {
            return;
        }
        let Some(search) = parts.search.clone() else { return };
        parts.used.keep_up(&self.design);
        let symbol = parts.picking.symbol.clone();
        let used = parts.used.footprints(&symbol);
        let made = in_background(cx, move || suited(&search.index, &symbol, &used));
        parts.picking.finding = Some(cx.spawn(async move |this, cx| {
            let made = made.await.unwrap_or_default();
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| {
                let picking = &mut this.parts.picking;
                picking.suited = Some(made);
                let now = picking.listed().iter().position(|id| *id == picking.now);
                picking.at = now.unwrap_or(0);
                this.footprints_asked(cx);
            });
        }));
    }

    /// Looks for the words typed.
    pub(crate) fn footprints_asked(&mut self, cx: &mut Context<Self>) {
        let asked = self.inputs.part_footprint.read(cx).value().trim().to_owned();
        let parts = &mut self.parts;
        if asked != parts.picking.asked {
            parts.picking.at = 0;
        }
        parts.picking.found = match &parts.search {
            Some(search) if !asked.is_empty() => found(
                &search.index,
                parts.picking.suited.as_deref().unwrap_or_default(),
                &asked,
            ),
            _ => vec![],
        };
        parts.picking.asked = asked;
        cx.notify();
    }

    /// Gives the symbols the footprint on a line of the list, as one step.
    pub(crate) fn take_footprint(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.parts.picking.listed().into_iter().nth(line) else {
            return;
        };
        self.close_overlay(window, cx);
        let picking = &self.parts.picking;
        if id == picking.now && !id.is_empty() {
            return;
        }
        let set = Command::Set {
            items: picking.symbols.clone(),
            to: Setting::Field {
                name: "Footprint".into(),
                to: FieldSetting::Value(id.into()),
            },
        };
        self.draft(&set, cx);
    }

    /// The keys that go through the list. Enter reaches it from the field.
    pub(crate) fn footprints_key(&mut self, keystroke: &Keystroke, cx: &mut Context<Self>) -> bool {
        let count = self.parts.picking.listed().len();
        let by = match keystroke.key.as_str() {
            "down" => 1,
            "up" => count.saturating_sub(1),
            _ => return false,
        };
        if count > 0 {
            let to = (self.parts.picking.at + by) % count;
            self.parts.picking.at = to;
            self.parts.choices.scroll_to_item(to, gpui::ScrollStrategy::Nearest);
            cx.notify();
        }
        true
    }

    pub(crate) fn enter_footprint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_open = matches!(self.overlay.as_ref().map(|o| &o.what), Some(OverlayContent::Footprints));
        if is_open {
            self.take_footprint(self.parts.picking.at, window, cx);
        }
    }
}

/// The footprints for a symbol. For one that is in no library those that the project gives it.
fn suited(index: &Index, symbol: &str, used: &[String]) -> Vec<String> {
    let used: Vec<&str> = used.iter().map(|id| &**id).collect();
    let entry = index.find_symbol(symbol).and_then(|at| index.symbol(at));
    match entry {
        Some((_, entry)) => footprints_for(index, entry, &used),
        None => {
            let mut all: Vec<String> = vec![];
            for id in used {
                if !all.iter().any(|known| known == id) {
                    all.push(id.to_owned());
                }
            }
            all
        }
    }
}

/// The footprints whose names hold all the words, those that suit the symbol first. A whole name that no library has
/// can be taken as it was typed, as its library may be on another computer.
fn found(index: &Index, suited: &[String], asked: &str) -> Vec<String> {
    let words = asked.to_lowercase();
    let words: Vec<_> = words.split_whitespace().collect();
    let is_found = |id: &str| {
        let id = id.to_lowercase();
        words.iter().all(|word| id.contains(word))
    };
    let all = index
        .footprints
        .iter()
        .flat_map(|library| library.footprints.iter().map(|one| library.id(one)));
    let others = all.filter(|id| !suited.contains(id));
    let mut found: Vec<String> = suited
        .iter()
        .cloned()
        .chain(others)
        .filter(|id| is_found(id))
        .take(MOST)
        .collect();
    let is_whole = asked
        .split_once(':')
        .is_some_and(|(library, name)| !library.is_empty() && !name.is_empty());
    if is_whole && !found.iter().any(|id| id == asked) {
        found.push(asked.to_owned());
    }
    found
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_parts::{FootprintEntry, FootprintLibrary, Index};

    use super::found;

    #[test]
    fn words_find_what_suits_first_and_a_whole_name_stands() {
        let entry = |name: &str| FootprintEntry {
            name: name.into(),
            description: "".into(),
            tags: "".into(),
            pads: "1 2".into(),
        };
        let index = Index {
            footprints: vec![FootprintLibrary {
                name: "Resistor_SMD".into(),
                path: Default::default(),
                footprints: Arc::new(vec![entry("R_0402_1005Metric"), entry("R_0603_1608Metric")]),
            }],
            ..Index::default()
        };
        let suited = ["Resistor_SMD:R_0603_1608Metric".to_owned()];
        let all = found(&index, &suited, "resistor r_");
        assert_eq!(
            all,
            ["Resistor_SMD:R_0603_1608Metric", "Resistor_SMD:R_0402_1005Metric"]
        );
        assert_eq!(found(&index, &suited, "0402"), ["Resistor_SMD:R_0402_1005Metric"]);
        assert_eq!(found(&index, &suited, "Mine:Odd"), ["Mine:Odd"]);
        assert!(found(&index, &suited, "Mine:").is_empty() && found(&index, &suited, "odd").is_empty());
    }
}
