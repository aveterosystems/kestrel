//! What a part or child sheet is kept out of: fitting, the parts list, the position files, or the board.

use ecad_edit::schematic::{Command, Setting, SheetItem};
use ecad_nets::Item;
use gpui::Context;

use crate::workspace::Workspace;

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
}

impl Workspace {
    /// Whether what is selected has a mark.
    pub(crate) fn has_mark(&self, mark: Mark) -> Marked {
        let states = self
            .chosen_on_sheets()
            .into_iter()
            .filter_map(|item| self.mark_of(item, mark));
        states.fold(Marked::Nothing, |all, on| match (all, on) {
            (Marked::Nothing | Marked::Yes, true) => Marked::Yes,
            (Marked::Nothing | Marked::No, false) => Marked::No,
            _ => Marked::Some,
        })
    }

    /// Marks all that is selected, or takes the mark away if all of it has it.
    pub(crate) fn toggle_mark(&mut self, mark: Mark, cx: &mut Context<Self>) {
        let can = |item: &SheetItem| self.mark_of(*item, mark).is_some();
        let set = Command::Set {
            items: self.chosen_on_sheets().into_iter().filter(can).collect(),
            to: mark.set(self.has_mark(mark) != Marked::Yes),
        };
        self.draft(&set, cx);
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
