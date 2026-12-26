//! What a part or child sheet is kept out of: fitting, the parts list, the position files, or the board. The commands
//! work on the drawing in use, so on a board they mark its footprints.

use ecad_edit::{
    self as board,
    schematic::{Command, Setting, SheetItem},
};
use ecad_model::FootprintFlags;
use ecad_nets::Item;
use gpui::Context;

use crate::workspace::{Selection, Workspace};

/// One thing that parts can be kept out of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    DoNotPlace,
    NotInPartsList,
    NotInPositions,
    NotOnBoard,
}

impl Mark {
    pub(crate) const ALL: [Self; 4] = [
        Self::DoNotPlace,
        Self::NotInPartsList,
        Self::NotInPositions,
        Self::NotOnBoard,
    ];

    /// The command that sets it.
    pub(crate) fn command(self) -> &'static str {
        match self {
            Self::DoNotPlace => "dnp",
            Self::NotInPartsList => "nobom",
            Self::NotInPositions => "nopos",
            Self::NotOnBoard => "noboard",
        }
    }

    pub(crate) fn of_command(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mark| mark.command() == id)
    }

    fn set(self, on: bool) -> Setting {
        match self {
            Self::DoNotPlace => Setting::DoNotFit(on),
            Self::NotInPartsList => Setting::InPartsList(!on),
            Self::NotInPositions => Setting::InPositions(!on),
            Self::NotOnBoard => Setting::OnBoard(!on),
        }
    }

    /// The same for a footprint. `None` of what only a symbol can have.
    fn set_on_board(self, on: bool) -> Option<board::Setting> {
        match self {
            Self::DoNotPlace => Some(board::Setting::DoNotFit(on)),
            Self::NotInPartsList => Some(board::Setting::InPartsList(!on)),
            Self::NotInPositions => Some(board::Setting::InPositions(!on)),
            Self::NotOnBoard => None,
        }
    }

    fn of_footprint(self, flags: FootprintFlags) -> Option<bool> {
        match self {
            Self::DoNotPlace => Some(flags.do_not_fit),
            Self::NotInPartsList => Some(flags.not_in_bom),
            Self::NotInPositions => Some(flags.not_in_positions),
            Self::NotOnBoard => None,
        }
    }

    /// What a part is once it has the mark, or has it no more, as in "R1 is not to be placed."
    fn in_words(self, on: bool) -> &'static str {
        match (self, on) {
            (Self::DoNotPlace, true) => "not to be placed",
            (Self::DoNotPlace, false) => "to be placed",
            (Self::NotInPartsList, true) => "not in the parts list",
            (Self::NotInPartsList, false) => "in the parts list",
            (Self::NotInPositions, true) => "not in the position files",
            (Self::NotInPositions, false) => "in the position files",
            (Self::NotOnBoard, true) => "not on the board",
            (Self::NotOnBoard, false) => "on the board",
        }
    }
}

impl Workspace {
    /// Whether what is selected has a mark.
    pub(crate) fn has_mark(&self, mark: Mark) -> Marked {
        Marked::all(self.marked(mark).into_iter())
    }

    /// The same for each thing that can have it.
    pub(crate) fn marked(&self, mark: Mark) -> Vec<bool> {
        if self.sheet_active() {
            return self.marked_on_sheets(&self.selection, mark);
        }
        let footprints = &self.design.board.footprints;
        let parts = self.chosen_footprints();
        let chosen = parts.iter().filter_map(|&part| footprints.get(part));
        chosen
            .filter_map(|footprint| mark.of_footprint(footprint.flags))
            .collect()
    }

    fn marked_on_sheets(&self, selection: &Selection, mark: Mark) -> Vec<bool> {
        let items = self.things_of(selection).into_iter();
        items.filter_map(|item| self.mark_of(item, mark)).collect()
    }

    /// The parts among what is selected on the board.
    fn chosen_footprints(&self) -> Vec<usize> {
        let things = self.selection.things().into_iter();
        let part = |item| match item {
            board::Item::Footprint(n) => Some(n as usize),
            _ => None,
        };
        things.filter_map(part).collect()
    }

    /// Marks all that is selected, or takes the mark away if all of it has it.
    pub(crate) fn toggle_mark(&mut self, mark: Mark, cx: &mut Context<Self>) {
        self.set_mark(mark, self.has_mark(mark) != Marked::Yes, cx);
    }

    /// Marks all that is selected, or takes the mark away from all of it.
    pub(crate) fn set_mark(&mut self, mark: Mark, on: bool, cx: &mut Context<Self>) {
        if !self.sheet_active() {
            return self.mark_on_board(mark, on, cx);
        }
        let can = |item: &SheetItem| self.mark_of(*item, mark).is_some();
        let set = Command::Set {
            items: self.chosen_on_sheets().into_iter().filter(can).collect(),
            to: mark.set(on),
        };
        self.draft(&set, cx);
    }

    fn mark_on_board(&mut self, mark: Mark, on: bool, cx: &mut Context<Self>) {
        let Some(to) = mark.set_on_board(on) else { return };
        let parts = self.chosen_footprints();
        let items = parts.iter().map(|&part| board::Item::Footprint(part as u32)).collect();
        if self.edit(&board::Command::Set { items, to }, cx).is_none() {
            return;
        }
        let who = match parts[..] {
            [part] => format!("{} is", self.design.board.footprints[part].reference()),
            _ => format!("{} parts are", parts.len()),
        };
        let but = match (
            Marked::all(self.marked_on_sheets(&Selection::Parts(parts), mark).into_iter()),
            on,
        ) {
            (Marked::Nothing, _) | (Marked::Yes, true) | (Marked::No, false) => "",
            (Marked::Some, _) => " The schematic says otherwise for some, and the next update goes by it.",
            _ => " The schematic says otherwise, and the next update goes by it.",
        };
        self.flash(format!("{who} {}.{but}", mark.in_words(on)), cx);
    }

    /// `None` of things that cannot have it. Power symbols are no parts.
    fn mark_of(&self, item: SheetItem, mark: Mark) -> Option<bool> {
        let sheet = self.design.schematic.sheets.get(item.sheet as usize)?;
        match item.item {
            Item::Symbol(n) => {
                let symbol = sheet.symbols.get(n as usize)?;
                let is_power = symbol
                    .def
                    .and_then(|def| sheet.library.get(def))
                    .is_some_and(|def| def.power);
                (!is_power).then_some(match mark {
                    Mark::DoNotPlace => symbol.do_not_fit,
                    Mark::NotInPartsList => !symbol.in_bom,
                    Mark::NotInPositions => !symbol.in_positions,
                    Mark::NotOnBoard => !symbol.on_board,
                })
            }
            Item::Sheet(n) => {
                let child = sheet.children.get(n as usize)?;
                match mark {
                    Mark::DoNotPlace => Some(child.do_not_fit),
                    Mark::NotInPartsList => Some(!child.in_bom),
                    Mark::NotInPositions => None,
                    Mark::NotOnBoard => Some(!child.on_board),
                }
            }
            _ => None,
        }
    }
}

/// How much of the selection has a mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Marked {
    /// Nothing that is selected can have it.
    Nothing,
    No,
    Some,
    Yes,
}

impl Marked {
    fn all(states: impl Iterator<Item = bool>) -> Self {
        states.fold(Self::Nothing, |all, on| match (all, on) {
            (Self::Nothing | Self::Yes, true) => Self::Yes,
            (Self::Nothing | Self::No, false) => Self::No,
            _ => Self::Some,
        })
    }
}
