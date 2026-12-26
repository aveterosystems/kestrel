//! Which drawings show, and the tool in hand.

use gpui::{Context, Window};

use crate::{
    commands::{COMMANDS, Place, index},
    layout::{Panel, Panes},
    panels::browse::BrowseList,
    widgets::SWAP,
    workspace::{Workspace, selection::Selection},
};

/// What the window is for at the moment: the buttons in the title bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum View {
    Schematic,
    Split,
    Board,
    Simulate,
    /// The footprint editor, while a footprint is open in it.
    Footprint,
    /// The symbol editor, while a symbol is open in it.
    Symbol,
}

impl Workspace {
    pub(crate) fn panes(&self) -> Panes {
        match self.view {
            View::Schematic => Panes::First,
            View::Split => Panes::Both,
            View::Board | View::Simulate | View::Footprint | View::Symbol => Panes::Second,
        }
    }

    /// Whether commands go to the schematic rather than the board.
    pub(crate) fn sheet_active(&self) -> bool {
        self.view == View::Schematic || (self.view == View::Split && !self.settings.layout.twin && self.on_sheet)
    }

    pub(crate) fn set_view(&mut self, v: View, cx: &mut Context<Self>) {
        if v == self.view {
            return;
        }
        self.put_back(cx);
        self.keep_arrangement();
        self.view = v;
        self.bring_arrangement();
        self.settings.layout.simulating = v == View::Simulate;
        self.tool = "select";
        if v == View::Board && matches!(self.selection, Selection::Drawn(_)) {
            // The symbols are out of sight, but not the parts they stand for.
            self.selection = self
                .selected_net()
                .map_or_else(|| Selection::of(self.selected_on_board()), Selection::Net);
        }
        if v == View::Simulate {
            self.change_layout(cx, |l| {
                l.show(Panel::Simulation, true);
                l.bring_up(Panel::Simulation);
            });
            self.look_at_selected_net();
            self.selection = Selection::Nothing;
            self.simulate(self.result_kind, cx);
        } else {
            self.leave_results(cx);
        }
        if matches!(v, View::Schematic | View::Footprint | View::Symbol) && self.browser.list == BrowseList::Sheets {
            self.browser.list = BrowseList::Design;
            self.fill_browser(cx);
        }
        self.keep_browse_kind_sensible(cx);
        self.sliding.next = Some((280, SWAP));
        cx.notify();
    }

    pub(crate) fn take_tool(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let place = index(id).map(|i| COMMANDS[i].place);
        if place == Some(Place::Schematic) && !(self.view == View::Split && !self.settings.layout.twin) {
            self.set_view(View::Schematic, cx);
        }
        if place == Some(Place::Board) && matches!(self.view, View::Schematic | View::Simulate) {
            self.set_view(View::Board, cx);
        }
        if place == Some(Place::Footprint) && self.footprint.open.is_some() {
            self.set_view(View::Footprint, cx);
        }
        if place == Some(Place::Symbol) && self.symbol.open.is_some() {
            self.set_view(View::Symbol, cx);
        }
        self.put_back(cx);
        self.end_outline(cx);
        self.tool = id;
        self.pointer.measured = None;
        let sheet = place == Some(Place::Schematic);
        if id != "select" {
            self.on_sheet = sheet;
            self.split_in_3d &= sheet;
        }
        self.panes_focus[usize::from(!self.sheet_active())].focus(window, cx);
        self.sheet_tool_taken(cx);
        self.get_ready_to_route(cx);
        cx.notify();
    }

    /// Puts the tool in hand away.
    pub(crate) fn put_tool_away(&mut self, cx: &mut Context<Self>) {
        self.end_drawing(false, cx);
        self.end_outline(cx);
        self.tool = "select";
        self.pointer.measured = None;
        cx.notify();
    }
}
