//! Asking for a part to be close to a pin.

use ecad_actions::{Action, Saying, needs::near};
use ecad_model::Nm;
use ecad_needs::{Kind, Need, Origin, Sure};
use gpui::{AnyElement, AppContext, Context, Entity, IntoElement, Styled, Subscription, Window, div, prelude::*, px};
use gpui_base::input::{InputEvent, InputState};

use crate::{
    editing::amount,
    layout::Rect,
    overlays::Popover,
    widgets::{field, heading, main_button, refusal, rows::named},
    workspace::{Selection, Workspace},
};

/// What is typed in the popover.
pub(super) struct Adding {
    pub part: Entity<InputState>,
    pub pin: Entity<InputState>,
    pub most: Entity<InputState>,
    /// Why it can't be added as it is.
    pub refused: Option<String>,
    _entered: [Subscription; 3],
}

impl Workspace {
    /// Opens the popover, with the selected part filled in.
    pub(crate) fn ask_for_layout_need(&mut self, at: Option<Rect>, window: &mut Window, cx: &mut Context<Self>) {
        let part = match &self.selection {
            Selection::Parts(parts) if parts.len() == 1 => self.design.board.footprints.get(parts[0]),
            _ => None,
        };
        let part = part.map_or(String::new(), |part| part.reference().to_owned());
        let mut input = |hint: &'static str, words: String| {
            cx.new(|cx| InputState::new(window, cx).placeholder(hint).default_value(words))
        };
        let inputs = [
            input("C4", part.clone()),
            input("U1.6", String::new()),
            input("As close as possible", String::new()),
        ];
        let first = inputs[usize::from(!part.is_empty())].clone();
        let entered = inputs.each_ref().map(|input| {
            cx.subscribe_in(input, window, |this, _, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    this.add_layout_need(window, cx);
                }
            })
        });
        let [part, pin, most] = inputs;
        self.layout_needs.adding = Some(Adding {
            part,
            pin,
            most,
            refused: None,
            _entered: entered,
        });
        self.open_popover(Popover::LayoutNeed, at, window, cx);
        first.update(cx, |input, cx| input.focus(window, cx));
    }

    pub(crate) fn layout_need_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(adding) = &self.layout_needs.adding else {
            return vec![];
        };
        let theme = &self.theme;
        let row = |name: &'static str, input: &Entity<InputState>| {
            let typed = field(input, theme, window, cx).debug_selector(move || name.into());
            named(theme, name, div().pr(px(6.)).child(typed)).mb(px(6.))
        };
        let add = main_button("addneed", "Add", theme)
            .debug_selector(|| "addneed".into())
            .w_full()
            .mt(px(8.))
            .on_click(cx.listener(|this, _, window, cx| this.add_layout_need(window, cx)));
        vec![
            heading("Add a layout need").into_any_element(),
            row("Part", &adding.part).into_any_element(),
            row("Close to pin", &adding.pin).into_any_element(),
            row("At most", &adding.most).into_any_element(),
            div()
                .children(refusal(adding.refused.as_deref(), theme))
                .into_any_element(),
            add.into_any_element(),
        ]
    }

    /// Adds what is typed, or says beneath it why that can't be.
    pub(super) fn add_layout_need(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(adding) = &self.layout_needs.adding else {
            return;
        };
        let words = [&adding.part, &adding.pin, &adding.most].map(|input| input.read(cx).value().trim().to_owned());
        match self.need_as_typed(words) {
            Ok(need) => {
                self.close_overlay(window, cx);
                self.act(Action::SetLayoutNeeds(vec![Saying::Needed(need)]), cx);
            }
            Err(why) => {
                if let Some(adding) = &mut self.layout_needs.adding {
                    adding.refused = Some(why);
                }
                cx.notify();
            }
        }
    }

    fn need_as_typed(&self, [part, pin, most]: [String; 3]) -> Result<Need, String> {
        if part.is_empty() || pin.is_empty() {
            return Err("Enter a part and a pin, such as C4 and U1.6.".into());
        }
        let ask = near(&self.design.board, &part, &pin, self.limit_as_typed(&most)?)?;
        Ok(Need {
            kind: Kind::Other,
            ask,
            reason: String::new(),
            sure: Sure::Certain,
            origin: Origin::User,
        })
    }

    fn limit_as_typed(&self, most: &str) -> Result<Option<Nm>, String> {
        if most.is_empty() {
            return Ok(None);
        }
        match amount::length(most, self.unit())? {
            limit if limit > 0 => Ok(Some(limit)),
            _ => Err("At most has to be above 0.".into()),
        }
    }
}
