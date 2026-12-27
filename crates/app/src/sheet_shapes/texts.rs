//! Putting texts and text boxes on a sheet, how the next ones will look, and changing what one says in its place.

use ecad_edit::schematic::{Command, New, Setting, SheetItem};
use ecad_model::{HAlign, Point, Rect, SchText, ShapeKind, TextStyle, VAlign};
use ecad_nets::Item;
use gpui::{AnyElement, Context, Window};

use super::looks::Looks;
use crate::{
    drafting::Word,
    drawings::schematic::GRID,
    editing::places::snapped,
    sheet_tools::{Naming, usual_style},
    workspace::{Selection, Workspace},
};

/// The tools, by their ids among the commands.
const TEXT: &str = "note";
pub(crate) const TEXT_BOX: &str = "textbox";

/// How the next text and the next text box will look.
pub(super) struct NextTexts {
    plain: TextStyle,
    boxed: TextStyle,
    pub looks: Looks,
}

impl Default for NextTexts {
    /// As KiCad has them: a text stands on its place, and one in a box begins at its top left.
    fn default() -> Self {
        let from_left = |v| TextStyle {
            h: HAlign::Left,
            v,
            ..usual_style()
        };
        Self {
            plain: from_left(VAlign::Bottom),
            boxed: from_left(VAlign::Top),
            looks: Looks::default(),
        }
    }
}

impl Workspace {
    /// Whether the tool in hand puts texts or text boxes on a sheet.
    pub(super) fn places_text(&self) -> bool {
        matches!(self.tool, TEXT | TEXT_BOX) && self.can_draft()
    }

    /// The letters of the next text, while the tool for it is in hand.
    pub(super) fn next_letters(&mut self) -> Option<&mut TextStyle> {
        if !self.places_text() {
            return None;
        }
        let next = &mut self.sheet_shapes.next_texts;
        Some(if self.tool == TEXT_BOX {
            &mut next.boxed
        } else {
            &mut next.plain
        })
    }

    /// What the properties show while such a tool is in hand and nothing is selected.
    pub(crate) fn next_text_properties(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        if !self.places_text() || self.selection != Selection::Nothing {
            return None;
        }
        let title = if self.tool == TEXT_BOX {
            "New text box"
        } else {
            "New text"
        };
        let mut out = vec![self.heading(title, "On this sheet", vec![])];
        let rows = self.letter_rows(window, cx);
        out.push(self.section("Text", "", rows, window, cx));
        out.extend(self.looks_section(window, cx));
        Some(out)
    }

    pub(crate) fn ask_for_text(&mut self, at: Point, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_name(snapped(at, GRID), "", Naming::Text(None), window, cx);
    }

    /// Asks for what the text or cell at a place says now. False when there is none.
    pub(crate) fn reword_at(&mut self, at: Point, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(item) = self.sheet_thing(at, cx) else {
            return false;
        };
        if let Item::Table(_) = item {
            let sheet = self.design.schematic.instances[self.sheet].sheet as u32;
            return self.type_in_cell_at(SheetItem { sheet, item }, at, window, cx);
        }
        let [
            on @ SheetItem {
                sheet,
                item: Item::Text(n),
            },
        ] = self.things_of(&self.whole_on_sheet(item))[..]
        else {
            return false;
        };
        let text = &self.design.schematic.sheets[sheet as usize].texts[n as usize];
        let (at, words) = (text.at, text.text.to_string());
        self.ask_name(at, &words, Naming::Words(on), window, cx);
        true
    }

    /// Puts a text on the sheet, in a box that fills an area if there is one, and selects it.
    pub(crate) fn add_text(&mut self, at: Point, area: Option<Rect>, words: &str, cx: &mut Context<Self>) -> bool {
        let next = &self.sheet_shapes.next_texts;
        let text = |style: &TextStyle, at, boxed| SchText {
            text: words.into(),
            at,
            angle: 0.,
            style: style.clone(),
            visible: true,
            boxed,
            src: None,
        };
        let new = match area {
            None => New::Text(text(&next.plain, at, None)),
            Some(area) => {
                let size = area.max - area.min;
                let (a, b) = (area.min, area.max);
                New::TextBox {
                    text: text(&next.boxed, area.min, Some((size.x, size.y))),
                    outline: next.looks.of_new(ShapeKind::Rect { a, b, radius: 0 }),
                }
            }
        };
        let Some(change) = self.draft(&self.adding(new), cx) else {
            return false;
        };
        let placed = self.selection_of(&change.added);
        self.select(placed, false, cx);
        true
    }

    /// Makes a text say something else.
    pub(crate) fn reword_text(&mut self, text: SheetItem, words: &str, cx: &mut Context<Self>) -> bool {
        // The box leaves out the spaces and empty lines round them, which is no change by itself.
        let said = self.words_of(&Word::Text, text).unwrap_or_default();
        if said.replace("\\n", "\n").trim() != words {
            let command = Command::Set {
                items: vec![text],
                to: Setting::Text(words.into()),
            };
            self.draft(&command, cx);
        }
        true
    }
}
