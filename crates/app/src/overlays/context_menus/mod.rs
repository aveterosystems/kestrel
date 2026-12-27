//! What a right click offers. What is done most with a thing comes first, then groups under the same names as on the
//! toolbar, then copying and deleting it, and its properties last. What can't be used on it is left out.
//!
//! - `board`: on things on the board, on a net and on a part
//! - `sheet`: on things on a sheet
//! - `panel`: on a panel and its sections

mod board;
mod panel;
mod sheet;

use ecad_model::NetId;
use gpui::{Context, Window};

use crate::{
    commands::{
        COMMANDS, Place,
        groups::{DATASHEET, IN_LIBRARY, Ids, short_name},
        index,
    },
    drawings::DrawingId,
    overlays::MenuLine,
    workspace::{View, Workspace},
};

/// Lines of a menu, with `None` for a line between groups.
type Lines = Vec<Option<MenuLine>>;

impl Workspace {
    pub(crate) fn canvas_menu(&mut self, x: f32, y: f32, window: &mut Window, cx: &mut Context<Self>) {
        let list = match self.active_drawing() {
            _ if self.in_footprint() => {
                let any = self.footprint.open.as_deref().is_some_and(|e| !e.selection.is_empty());
                self.editor_menu(any, &["fp-pad", "fp-line", "fp-text", "measure", "", "fit", "all"])
            }
            _ if self.in_symbol() => {
                let any = self.symbol.open.as_deref().is_some_and(|e| !e.selection.is_empty());
                self.editor_menu(any, &["sym-pin", "sym-rect", "sym-text", "measure", "", "fit", "all"])
            }
            DrawingId::Sheet if !self.chosen_on_sheets().is_empty() => self.drawn_menu(cx),
            DrawingId::Sheet => self.sheet_menu(),
            DrawingId::Solid if self.selection.things().is_empty() => {
                let ids = [
                    "see-top",
                    "see-bottom",
                    "see-iso",
                    "",
                    "fit",
                    "flip",
                    "",
                    "bodies",
                    "ortho",
                    "image",
                ];
                ids.iter().map(|id| self.command_item(id)).collect()
            }
            DrawingId::Board | DrawingId::Solid => self.board_menu(cx),
        };
        self.open_menu_at(list, x, y, window, cx);
    }

    fn editor_menu(&self, any: bool, tools: Ids) -> Lines {
        let ids = if any {
            &["rotate", "duplicate", "delete", "", "fit"]
        } else {
            tools
        };
        ids.iter().map(|id| self.command_item(id)).collect()
    }

    /// A line for a command, under its short name.
    pub(crate) fn short_item(&self, id: &'static str) -> Option<MenuLine> {
        let line = self.command_item(id)?;
        Some(match short_name(id) {
            Some(name) => line.named(name),
            None => line,
        })
    }

    /// The lines for these commands, without the groups in which nothing can be used.
    fn lines(&self, ids: Ids) -> Lines {
        let groups = ids.split(|id| id.is_empty());
        sections(groups.map(|ids| ids.iter().filter_map(|id| self.item_here(id)).map(Some).collect()))
    }

    /// A line for a command, if it is for the drawing that is worked on.
    fn item_here(&self, id: &'static str) -> Option<MenuLine> {
        let other = if self.sheet_active() {
            Place::Board
        } else {
            Place::Schematic
        };
        let is_here = index(id).is_some_and(|i| COMMANDS[i].place != other);
        self.short_item(id).filter(|_| is_here)
    }

    /// Only those of these commands that can be used.
    fn usable_lines(&self, ids: Ids) -> Lines {
        let lines = ids.iter().filter_map(|id| self.item_here(id));
        lines.filter(MenuLine::can_be_used).map(Some).collect()
    }

    /// A line that leads to these commands, if any of them can be used.
    fn leading_to(&self, name: &'static str, ids: Ids) -> Option<MenuLine> {
        leading(name, self.lines(ids))
    }

    /// What can be done with a net as a whole.
    fn lines_of_net(&self, net: NetId) -> Lines {
        let name = self.design.net_name(net);
        vec![
            self.show_in_both_line(),
            Some(MenuLine::new("Copy net name", move |this, _, cx| {
                this.copy(name.clone(), cx)
            })),
            self.command_item("nets"),
        ]
    }

    fn show_in_both_line(&self) -> Option<MenuLine> {
        Some(MenuLine::new("Show in both views", |this, _, cx| {
            this.set_view(View::Split, cx);
        }))
    }

    /// The last group of every menu on a thing.
    fn last_lines(&self) -> Lines {
        let ask = || MenuLine::new("Ask about this", |this, window, cx| this.open_assistant(window, cx));
        let ask = self.settings.assistant.then(ask);
        ask.into_iter().chain(self.short_item("props")).map(Some).collect()
    }

    /// Editing the footprint and the symbol of the one part that is selected, as far as it has them.
    fn library_line(&self) -> Option<MenuLine> {
        let has = |id: &&&str| match **id {
            "editsym" => self.placed_symbol_id().is_some(),
            _ => self.selected_parts().len() == 1,
        };
        let lines = IN_LIBRARY.iter().filter(has).map(|id| self.short_item(id));
        leading("Edit in library", lines.collect())
    }

    /// The datasheet of the one part that is selected.
    fn datasheet_line(&self) -> Option<MenuLine> {
        self.leading_to("Datasheet", DATASHEET)
    }
}

/// A line that leads to others, if any of them can be used.
fn leading(name: impl Into<gpui::SharedString>, lines: Lines) -> Option<MenuLine> {
    Some(MenuLine::leading_to(name, lines)).filter(MenuLine::can_be_used)
}

/// Groups of lines as one menu, without those in which nothing can be used.
fn sections(groups: impl IntoIterator<Item = Lines>) -> Lines {
    let mut all = vec![];
    for group in groups {
        if group.iter().flatten().any(MenuLine::can_be_used) {
            all.extend((!all.is_empty()).then_some(None));
            all.extend(group);
        }
    }
    all
}
