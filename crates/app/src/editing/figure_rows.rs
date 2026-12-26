//! The boxes of `boxes` as rows of the panel: the name, the figure and its unit. Also what is being typed in one, for
//! whatever stands beneath it, and giving the selection a length that a button offers.

use ecad_edit::Command;
use ecad_model::Nm;
use gpui::{AnyElement, App, Context, IntoElement, ParentElement, Window, div, prelude::*};

use super::{amount, boxes::Figure};
use crate::{
    widgets::{refusal, rows::named},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn figure_row(&mut self, figure: Figure, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let body = self.figure_box(figure, true, window, cx);
        let refusal = refusal(self.editing.boxes.wrong(&figure), &self.theme);
        let body = div()
            .debug_selector(move || format!("box {}", figure.name()))
            .child(body)
            .children(refusal);
        named(&self.theme, figure.name(), body).into_any_element()
    }

    /// The length in a box as it is typed. What cannot be read counts for nothing, so the design's own holds.
    pub(crate) fn length_typed(&self, figure: Figure, cx: &App) -> Option<Nm> {
        let own = self.figure_of_selection(figure).flatten()?;
        let words = self.editing.boxes.words(&figure, cx).unwrap_or_default();
        // The box may be rounded, so it counts only once it says something else.
        if words == figure.show(own, self.unit()) {
            return Some(own as Nm);
        }
        Some(amount::length(&words, self.unit()).unwrap_or(own as Nm))
    }

    /// Gives all that is selected a length, in place of whatever was being typed for it.
    pub(crate) fn give_length(&mut self, figure: Figure, to: Nm, window: &mut Window, cx: &mut Context<Self>) {
        let Some(to) = figure.of_length(to) else { return };
        let items = self.selection.things();
        self.edit(&Command::Set { items, to }, cx);
        let now = self.figure_of_selection(figure).flatten();
        let now = now.map_or(String::new(), |now| figure.show(now, self.unit()));
        self.fill_figure_box(figure, now, window, cx);
    }
}
