//! The choices for placing parts, in the popover that the command opens.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::Scope;
use crate::{
    editing::boxes::Figure,
    widgets::{Seg, choice, heading, link, main_button, seg, tick, tip},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn autoplace_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let selected = self.parts_to_place().len();
        let mut scopes = vec![
            (Scope::Beside, "Off the board".to_owned()),
            (Scope::All, "All".to_owned()),
        ];
        if selected > 0 {
            scopes.insert(0, (Scope::Selected, format!("Selected, {selected}")));
        }
        let chosen = scopes.iter().position(|(scope, _)| *scope == self.autoplacing.scope);
        let names = scopes.iter().map(|(_, name)| choice(name.clone())).collect();
        let pick = move |this: &mut Self, n: usize, _: &mut Window, cx: &mut Context<Self>| {
            this.autoplacing.scope = scopes[n].0;
            cx.notify();
        };
        let small = || div().mt(px(6.)).text_size(px(12.)).text_color(theme.ink3);
        let stays = match self.autoplacing.scope {
            Scope::Selected => "Locked parts stay.",
            Scope::Beside => "Parts on the board stay.",
            Scope::All => "Locked parts, mounting holes and connectors on the board stay.",
        };
        let go = main_button("autoplacenow", "Place", &theme)
            .debug_selector(|| "autoplacenow".into())
            .w_full()
            .mt(px(12.))
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_overlay(window, cx);
                this.autoplace(cx);
            }));
        let compares = tick(
            "autocompare",
            "Compare layouts by routing",
            !self.autoplacing.first_only,
            &theme,
        )
        .debug_selector(|| "autocompare".into())
        .tooltip(tip(
            &theme,
            "Routes twelve layouts briefly and takes the tidiest to route. Can take some minutes more on large boards.",
            String::new(),
        ))
        .on_click(cx.listener(|this, _, _, cx| {
            this.autoplacing.first_only ^= true;
            cx.notify();
        }));
        // A few parts are placed quickly, and what they join may not be on the board yet.
        let compares = (self.autoplacing.scope != Scope::Selected).then_some(compares);
        vec![
            heading("Place parts automatically").into_any_element(),
            seg("autoparts", Seg::Wide, names, chosen, &theme, cx, pick).into_any_element(),
            small().child(stays).into_any_element(),
            self.figure_boxes(&[Figure::PartRoom], window, cx)
                .mt(px(10.))
                .into_any_element(),
            div().mt(px(8.)).flex().children(compares).into_any_element(),
            heading("Layout needs").into_any_element(),
            self.needs_to_go_by(cx),
            go.into_any_element(),
        ]
    }

    /// How many needs the parts are placed by, with the way to the list of them.
    fn needs_to_go_by(&self, cx: &mut Context<Self>) -> AnyElement {
        let count = self.layout_needs_in_use();
        let words = match (count, self.missed_layout_needs()) {
            (None, _) | (_, None) => "Working them out…".to_owned(),
            (Some(0), _) => "None found".to_owned(),
            (Some(count), Some(missed)) => format!("{count}, {missed} not met now"),
        };
        let show = link("autoplaceneeds", "Show", &self.theme)
            .debug_selector(|| "autoplaceneeds".into())
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_overlay(window, cx);
                this.run("needs", window, cx);
            }));
        let row = div().flex().justify_between().child(words).child(show);
        row.into_any_element()
    }
}
