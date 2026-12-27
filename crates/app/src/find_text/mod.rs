//! Finding texts in the schematic, and replacing them.
//!
//! This file holds what is looked for and what was found. `search` keeps that up to date, goes from one to the next
//! and replaces them, and `bar` is the bar over the drawing. What fits and what a replacement does to a text is in
//! `ecad_edit::schematic`.

mod bar;
mod search;

use ecad_edit::schematic::{Found, Wanted};
use gpui::{Context, Focusable, Window};

use crate::{drawings::DrawingId, workspace::Workspace};

/// The bar, and what it has found.
#[derive(Default)]
pub(crate) struct FindText {
    is_open: bool,
    /// The keyboard goes to the bar once it is on show, as the schematic may still have to slide in.
    takes_keys: bool,
    /// The bar has the row for replacing too.
    replaces: bool,
    /// How to look. The words themselves are in the box.
    how: Wanted,
    only_this_sheet: bool,
    found: Vec<Found>,
    /// Which of them is selected.
    at: Option<usize>,
}

impl FindText {
    /// For another design. How to look stays.
    pub(crate) fn forget_design(&mut self) {
        (self.is_open, self.found, self.at) = (false, vec![], None);
    }
}

impl Workspace {
    /// Runs one of the commands of the bar. False if it is none of them.
    pub(crate) fn run_find_text(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match id {
            "findsch" => self.open_find_text(false, window, cx),
            "replace" => self.open_find_text(true, window, cx),
            "findnext" => self.step_to_text(true, window, cx),
            "findprev" => self.step_to_text(false, window, cx),
            _ => return false,
        }
        true
    }

    /// Opens the bar with the keyboard in it, on the schematic.
    fn open_find_text(&mut self, replaces: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.design.sheets.is_empty() {
            return self.flash("No schematic in this design.", cx);
        }
        if self.eye_of(DrawingId::Sheet, cx).is_none() || !self.sheet_active() {
            self.show_sheet(self.sheet, cx);
            self.on_sheet = true;
        }
        (self.find_text.is_open, self.find_text.replaces) = (true, replaces);
        self.find_text.takes_keys = true;
        self.search_texts(cx);
        self.type_in_find_text(window, cx);
    }

    fn type_in_find_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.inputs.find.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
    }

    /// Closes the bar if the keyboard is in it. False if it isn't.
    pub(crate) fn leave_find_text(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let is_here = self.types_in_find_text(window, cx);
        if is_here {
            self.close_find_text(window, cx);
        }
        is_here
    }

    fn close_find_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_text.is_open = false;
        self.search_texts(cx);
        self.panes_focus[0].focus(window, cx);
        cx.notify();
    }

    /// Goes from what to look for to what to put in its place, past the buttons between them. False if it isn't there.
    pub(crate) fn tab_in_find_text(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let is_here = self.find_text.is_open && self.inputs.find.read(cx).focus_handle(cx).is_focused(window);
        if !is_here || !self.find_text.replaces {
            return false;
        }
        self.inputs.replace.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        true
    }

    /// Whether the keyboard is in one of the boxes of the bar.
    pub(crate) fn types_in_find_text(&self, window: &Window, cx: &Context<Self>) -> bool {
        let boxes = [&self.inputs.find, &self.inputs.replace];
        self.find_text.is_open && boxes.iter().any(|b| b.read(cx).focus_handle(cx).is_focused(window))
    }
}
