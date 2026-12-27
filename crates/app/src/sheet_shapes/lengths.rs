//! The boxes in the properties for the width of drawn lines, the height of letters and the size of pictures
//! on a sheet.

use ecad_model::Nm;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*};

use super::{letters::Lettering, looks::Look};
use crate::{
    editing::{amount, typed::new_box},
    widgets::{refusal, rows::named},
    workspace::Workspace,
};

/// What a box is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Length {
    LineWidth,
    TextHeight,
    PictureWidth,
    PictureHeight,
}

impl Length {
    fn name(self) -> &'static str {
        match self {
            Self::LineWidth => "Line width",
            Self::TextHeight => "Text height",
            Self::PictureWidth => "Picture width",
            Self::PictureHeight => "Picture height",
        }
    }

    /// What it is called in a section that says the rest.
    fn short_name(self) -> &'static str {
        match self {
            Self::LineWidth | Self::PictureWidth => "Width",
            Self::TextHeight | Self::PictureHeight => "Height",
        }
    }

    /// Why it can't be so long. Lines of no width have the usual one.
    fn check(self, length: Nm) -> Result<Nm, String> {
        match (self, length) {
            (Self::LineWidth, 0..=25_400_000) | (Self::TextHeight, 1_000..=250_000_000) => Ok(length),
            // What fits goes by the other side as well, which the step finds out.
            (Self::PictureWidth | Self::PictureHeight, _) => Ok(length),
            (Self::LineWidth, _) => Err("A line is up to 25.4 mm wide.".into()),
            (Self::TextHeight, _) => Err("The text height must be 0.001 to 250 mm.".into()),
        }
    }
}

impl Workspace {
    /// The row for a length, with what it is now. `None` for those that differ.
    pub(super) fn length_row(
        &mut self,
        what: Length,
        now: Option<Nm>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (shown, empty) = match (what, now) {
            (_, None) => (String::new(), "Mixed"),
            (Length::LineWidth, Some(0)) => (String::new(), "Default"),
            (Length::LineWidth, Some(..0)) => (String::new(), "None"),
            (_, Some(length)) => (self.unit().show(length as f64, 3), ""),
        };
        let about = (self.drafting.revision, self.selection.clone());
        let entered = move |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
            this.length_entered(what, leaving, window, cx)
        };
        let make = |window: &mut Window, cx: &mut Context<Self>| new_box(what.name().into(), entered, window, cx);
        let (theme, unit) = (self.theme.clone(), self.unit().name());
        let boxes = &mut self.sheet_shapes.lengths;
        let body = boxes.show_in_row(&what, (shown, (empty, unit), about), make, &theme, window, cx);
        let refusal = refusal(boxes.wrong(&what), &theme);
        let body = div()
            .relative()
            .debug_selector(move || format!("box {}", what.name()))
            .child(body)
            .children(refusal);
        named(&theme, what.short_name(), body).into_any_element()
    }

    fn apply_length(&mut self, what: Length, length: Nm, cx: &mut Context<Self>) -> Result<(), String> {
        match what {
            Length::LineWidth => self.give_look(Look::Width(length), false, cx),
            Length::TextHeight => self.give_lettering(Lettering::Height(length), cx),
            Length::PictureWidth | Length::PictureHeight => return self.size_pictures(what, length, cx),
        }
        Ok(())
    }

    /// What was typed. For a line nothing, or 0, is the usual width.
    fn length_entered(&mut self, what: Length, leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((words, shown, about)) = self.sheet_shapes.lengths.typed(&what, cx) else {
            return;
        };
        if words == shown || about != (self.drafting.revision, self.selection.clone()) {
            return self.sheet_shapes.lengths.fill(&what, shown, about, window, cx);
        }
        let length = match words.is_empty() && what == Length::LineWidth {
            true => Ok(0),
            false => amount::length(&words, self.unit()).map_err(str::to_owned),
        };
        let length = length.and_then(|length| what.check(length));
        match length.and_then(|length| self.apply_length(what, length, cx).map(|()| length)) {
            Ok(length) => {
                let words = if length == 0 { String::new() } else { words };
                let now = (self.drafting.revision, self.selection.clone());
                self.sheet_shapes.lengths.fill(&what, words, now, window, cx);
                // The next keys turn what follows the pointer.
                if !leaving && self.new_in_hand().is_some() {
                    self.panes_focus[0].focus(window, cx);
                }
            }
            Err(why) if leaving => {
                let name = what.name().to_lowercase();
                self.flash(format!("{why} The {name} wasn't changed."), cx);
                self.sheet_shapes.lengths.fill(&what, shown, about, window, cx);
            }
            Err(why) => self.sheet_shapes.lengths.refuse(&what, why),
        }
        cx.notify();
    }
}
