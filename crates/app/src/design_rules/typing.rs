//! The box for the clearance that is picked, and what is typed there.

use ecad_model::Nm;
use ecad_rules::{Between, Sides};
use gpui::{Context, Div, Styled, TextAlign, Window, prelude::*, px};

use crate::{
    editing::{
        amount,
        typed::{About, new_box},
    },
    workspace::{Selection, Workspace},
};

impl Workspace {
    pub(super) fn between_box(
        &mut self,
        in_setup: bool,
        sides: Sides,
        between: Between,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let shown = self.unit().show(between.least as f64, 3);
        let name = format!("{}, clearance", self.sides_in_words(sides));
        let key = (in_setup, sides);
        let make = |window: &mut Window, cx: &mut Context<Self>| {
            let entered = move |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
                this.clearance_entered(key, leaving, window, cx)
            };
            let state = new_box(name.into(), entered, window, cx);
            state.update(cx, |state, cx| state.set_text_align(TextAlign::Right, cx));
            state
        };
        let theme = self.theme.clone();
        let boxes = &mut self.design_rules.boxes;
        boxes
            .show(&key, (shown, "", about(between)), make, &theme, window, cx)
            .h(px(23.))
            .px(px(7.))
            .rounded(px(6.))
            .debug_selector(|| "clearance box".into())
    }

    /// Makes a value a box with the keyboard in it.
    pub(super) fn pick_clearance(&mut self, in_setup: bool, sides: Sides, window: &mut Window, cx: &mut Context<Self>) {
        self.select(Selection::Nothing, true, cx);
        self.design_rules.picked = Some(sides);
        self.rules_follow(cx);
        if let Ok(rules) = self.rules_now() {
            // The box has to be there before the keyboard can go to it.
            self.between_box(in_setup, sides, rules.clearance_between(sides), window, cx);
            self.design_rules.boxes.focus(&(in_setup, sides), window, cx);
        }
        cx.notify();
    }

    /// Makes the change that was typed, or says why it can't be done.
    fn clearance_entered(&mut self, key: (bool, Sides), leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((words, shown, _)) = self.design_rules.boxes.typed(&key, cx) else {
            return;
        };
        let read = match &*words {
            "" | "–" => Ok(None),
            _ => amount::length(&words, self.unit()).map(Some),
        };
        let fits = match read {
            _ if words == shown => Ok(()),
            Err(why) => Err(why.to_owned()),
            Ok(to) => self.set_clearance(key.1, to, cx),
        };
        match fits {
            Err(why) if !leaving => self.design_rules.boxes.refuse(&key, why),
            fits => {
                if let Err(why) = fits {
                    self.flash(format!("{why} The clearance wasn't changed."), cx);
                }
                self.fill_clearance(key, window, cx);
            }
        }
        cx.notify();
    }

    /// Gives two sides back to what their classes ask for.
    pub(super) fn clear_clearance(&mut self, sides: Sides, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(why) = self.set_clearance(sides, None, cx) {
            self.flash(why, cx);
        }
        for in_setup in [false, true] {
            self.fill_clearance((in_setup, sides), window, cx);
        }
        cx.notify();
    }

    /// Shows in a box what counts now.
    fn fill_clearance(&mut self, key: (bool, Sides), window: &mut Window, cx: &mut Context<Self>) {
        let Ok(rules) = self.rules_now() else { return };
        let between = rules.clearance_between(key.1);
        let now = self.unit().show(between.least as f64, 3);
        self.design_rules.boxes.fill(&key, now, about(between), window, cx);
    }

    fn set_clearance(&mut self, sides: Sides, to: Option<Nm>, cx: &mut Context<Self>) -> Result<(), String> {
        let change = self.rules_now()?.set_clearance_between(sides, to)?;
        self.take_in(change, cx);
        Ok(())
    }
}

/// Another when the value is, so that a box with the keyboard in it follows an undo.
fn about(between: Between) -> About {
    let own = u64::from(between.is_own);
    (between.least as u64 * 2 + own, Selection::Nothing)
}
