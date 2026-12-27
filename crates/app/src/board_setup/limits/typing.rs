//! The boxes for the limits, and what is typed there.

use ecad_edit::Command;
use ecad_model::{Limit, Limits};
use gpui::{Context, Div, Styled, TextAlign, Window, prelude::*, px};

use super::usual;
use crate::{
    editing::{
        amount,
        typed::{About, new_box},
    },
    settings::Unit,
    workspace::{Selection, Workspace},
};

impl Workspace {
    pub(super) fn limit_box(&mut self, limit: Limit, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let unit = self.unit();
        let shown = in_words(limit, &self.design.board.limits, unit);
        let placeholder = usual(limit).map_or(String::new(), |length| unit.show(length as f64, 3));
        let make = |window: &mut Window, cx: &mut Context<Self>| {
            let entered = move |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
                this.limit_entered(limit, leaving, window, cx)
            };
            let state = new_box(limit.title().into(), entered, window, cx);
            state.update(cx, |state, cx| state.set_text_align(TextAlign::Right, cx));
            state
        };
        let theme = self.theme.clone();
        let about = about(limit, &self.design.board.limits);
        self.limits_page
            .boxes
            .show(&limit, (shown, placeholder, about), make, &theme, window, cx)
            .h(px(23.))
            .px(px(7.))
            .rounded(px(6.))
            .debug_selector(move || format!("limit {limit:?}"))
    }

    /// Makes the change that was typed, or says why it cannot be done.
    fn limit_entered(&mut self, limit: Limit, leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((words, shown, _)) = self.limits_page.boxes.typed(&limit, cx) else {
            return;
        };
        let unit = self.unit();
        let mut to = (*self.design.board.limits).clone();
        let read = match &*words {
            "" | "–" => Ok(None),
            _ => amount::length(&words, unit).map(Some),
        };
        let fits = match read {
            _ if words == shown => Ok(()),
            Err(why) => Err(why.to_owned()),
            Ok(length) => {
                limit.set(&mut to, length);
                self.take_limits(to, cx)
            }
        };
        match fits {
            Err(why) if !leaving => self.limits_page.boxes.refuse(&limit, why),
            fits => {
                if let Err(why) = fits {
                    self.flash(format!("{why} {} wasn't changed.", limit.title()), cx);
                }
                let now = in_words(limit, &self.design.board.limits, unit);
                self.limits_page
                    .boxes
                    .fill(&limit, now, about(limit, &self.design.board.limits), window, cx);
            }
        }
        cx.notify();
    }

    /// Gives the board other limits, or says why it can't have them.
    pub(super) fn take_limits(&mut self, to: Limits, cx: &mut Context<Self>) -> Result<(), String> {
        let command = Command::Limits(Box::new(to));
        command
            .on(self.editing.history().board())
            .map_err(|why| why.to_string())?;
        self.edit(&command, cx);
        Ok(())
    }
}

/// Another when the limit is, so that a box with the keyboard in it follows an undo.
fn about(limit: Limit, limits: &Limits) -> About {
    let length = limit.of(limits).map_or(0, |length| length as u64 + 1);
    (length, Selection::Nothing)
}

fn in_words(limit: Limit, limits: &Limits, unit: Unit) -> String {
    limit
        .of(limits)
        .map_or(String::new(), |length| unit.show(length as f64, 3))
}
