//! Looking for the texts, going from one to the next, and replacing them.

use std::slice;

use ecad_edit::schematic::{Command, Found, Search, Wanted};
use ecad_model::Nm;
use ecad_nets::Item;
use ecad_render::Mark;
use gpui::{Context, Window};

use super::bar::WIDE;
use crate::workspace::{Selection, Workspace};

/// How far from a text the box round it is, so that it can still be read.
const ROUND: Nm = 500_000;

/// How much of the top right corner of the drawing the bar covers, in interface pixels.
const COVERED: [f32; 2] = [WIDE + 16., 150.];

/// Why something that was found is not replaced.
const STAYS: &str = "locked or in a table";

impl Workspace {
    /// Looks again, after another word, another way of looking or a change to the schematic. What was selected of what
    /// is found stays so if it is still there.
    pub(crate) fn search_texts(&mut self, cx: &mut Context<Self>) {
        let was = self.find_text.at.and_then(|at| self.find_text.found.get(at)).cloned();
        self.find_text.found = match self.text_search(cx) {
            Some(search) if self.find_text.is_open => {
                let only = self.find_text.only_this_sheet.then_some(self.sheet);
                search.on(&self.design.schematic, only)
            }
            _ => vec![],
        };
        let found = &self.find_text.found;
        self.find_text.at = was.and_then(|was| found.iter().position(|f| *f == was));
        cx.notify();
    }

    fn text_search(&self, cx: &Context<Self>) -> Option<Search> {
        Search::new(&Wanted {
            text: self.inputs.find.read(cx).value().to_string(),
            ..self.find_text.how.clone()
        })
    }

    /// Selects the next text that was found, or the one before it. After the last comes the first. With none selected
    /// yet it begins at the sheet on show.
    pub(crate) fn step_to_text(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.find_text.is_open {
            self.open_find_text(false, window, cx);
        }
        let found = &self.find_text.found;
        let Some(last) = found.len().checked_sub(1) else {
            return;
        };
        let next = match (self.find_text.at, forward) {
            (Some(at), true) => (at + 1) % found.len(),
            (Some(at), false) => at.checked_sub(1).unwrap_or(last),
            (None, true) => found.iter().position(|f| f.instance >= self.sheet).unwrap_or(0),
            (None, false) => found.iter().rposition(|f| f.instance <= self.sheet).unwrap_or(last),
        };
        self.go_to_text(next, cx);
    }

    fn go_to_text(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(found) = self.find_text.found.get(at) else {
            return;
        };
        let (instance, item) = (found.instance, self.shown_item(found));
        self.find_text.at = Some(at);
        self.show_sheet(instance, cx);
        self.select(Selection::Drawn(vec![(instance as u32, item)]), true, cx);
        self.show_on_sheet(None, cx);
        if let Some(area) = self.sheet_scene().map(|scene| scene.item_bounds(item)) {
            self.update_sheet(cx, |sheet| sheet.eye.bring_out_of_corner(area, COVERED));
        }
    }

    /// What to select for a text. A field that isn't drawn is shown by its symbol.
    fn shown_item(&self, found: &Found) -> Item {
        let Item::Field(symbol, field) = found.item.item else {
            return found.item.item;
        };
        let sheet = self.design.schematic.sheets.get(found.item.sheet as usize);
        let symbols = sheet.and_then(|sheet| sheet.symbols.get(symbol as usize));
        let field = symbols.and_then(|s| s.properties.get(field as usize));
        match field.is_some_and(|f| f.text.visible) {
            true => found.item.item,
            false => Item::Symbol(symbol),
        }
    }

    /// A box round everything that was found on the sheet on show.
    pub(crate) fn found_text_marks(&self) -> Vec<Mark> {
        let Some(scene) = self.sheet_scene() else {
            return vec![];
        };
        let here = self.find_text.found.iter().filter(|f| f.instance == self.sheet);
        let areas = here.map(|f| scene.item_bounds(self.shown_item(f)));
        areas
            .filter(|area| !area.is_empty())
            .map(|area| Mark::Box {
                area: area.grown(ROUND),
                touching: false,
            })
            .collect()
    }

    /// Replaces the text that is selected of those found, and goes on to the next. With none selected it only goes to
    /// the first.
    pub(crate) fn replace_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was = self.find_text.found.clone();
        let Some((at, one)) = self.find_text.at.and_then(|at| Some((at, was.get(at)?))) else {
            return self.step_to_text(true, window, cx);
        };
        if one.is_fixed {
            return self.flash(format!("That text is {STAYS}, so it stayed."), cx);
        }
        if !self.replace_found(slice::from_ref(one), cx) {
            return;
        }
        // What it now says may fit as well, so it goes by where the texts are.
        let mut rest = was[at + 1..].iter().chain(&was[..at]);
        let next = rest.find_map(|r| self.find_text.found.iter().position(|f| f.is_where(r)));
        match next {
            Some(next) => self.go_to_text(next, cx),
            None => self.find_text.at = None,
        }
    }

    pub(super) fn replace_all_texts(&mut self, cx: &mut Context<Self>) {
        let all = self.find_text.found.clone();
        let stayed = all.iter().filter(|f| f.is_fixed).count();
        let replaced = all.len() - stayed;
        if replaced == 0 {
            let why = match stayed {
                0 => "Nothing found to replace.".to_owned(),
                _ => format!("Everything found is {STAYS}."),
            };
            return self.flash(why, cx);
        }
        if self.replace_found(&all, cx) {
            let texts = if replaced == 1 { "text" } else { "texts" };
            let rest = match stayed {
                0 => String::new(),
                _ => format!(" {stayed} stayed: {STAYS}."),
            };
            self.flash(format!("Replaced {replaced} {texts}.{rest}"), cx);
        }
    }

    /// In one step. False when nothing changed, which it has then said if there is a reason.
    fn replace_found(&mut self, found: &[Found], cx: &mut Context<Self>) -> bool {
        let Some(search) = self.text_search(cx) else {
            return false;
        };
        let with = self.inputs.replace.read(cx).value();
        let settings = found.iter().filter_map(|f| search.replaced(f, &with)).collect();
        self.draft(&Command::Replace(settings), cx).is_some()
    }
}
