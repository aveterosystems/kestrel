//! What the rows of these sections have alike: who decides a value, and the button that gives it back to them.

use ecad_model::NetId;
use ecad_rules::{NetRules, Origin};
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px,
};

use crate::{
    design::Design,
    overlays::{MenuLine, OverlayContent},
    widgets::{
        icon_button, icons, opens, row_chooser,
        rows::{INSET, NAME, named},
        tip,
    },
    workspace::Workspace,
};

/// How wide the button at the end of a row is, or the room for it.
const CLEAR: f32 = 24.;

/// Who decides, as briefly as it goes below a box.
pub(super) fn briefly(origin: &Origin) -> String {
    match origin {
        Origin::Net => "This net".to_owned(),
        Origin::Class(name) | Origin::Rule(name) => name.to_string(),
        Origin::Board => "Board".to_owned(),
        Origin::Area => "Area".to_owned(),
    }
}

/// The same with what it is.
pub(super) fn in_full(origin: &Origin) -> String {
    match origin {
        Origin::Net => "This net".to_owned(),
        Origin::Class(name) => format!("Net class {name}"),
        Origin::Rule(name) => format!("Rule {name}"),
        Origin::Board => "Board setup".to_owned(),
        Origin::Area => "Copper area".to_owned(),
    }
}

/// The same within a sentence.
pub(super) fn in_sentence(origin: &Origin) -> String {
    let words = in_full(origin);
    match words.split_at_checked(1) {
        Some((first, rest)) => first.to_lowercase() + rest,
        None => words,
    }
}

impl Workspace {
    /// A row with its value, and what stands at its end: the button that clears it, if the nets have one of their own.
    pub(super) fn net_row(&self, name: &'static str, value: impl IntoElement, end: Option<AnyElement>) -> AnyElement {
        let end = div().flex_none().w(px(CLEAR)).children(end);
        let body = div().flex().gap(px(2.));
        let body = body.child(div().flex_1().min_w_0().child(value)).child(end);
        named(&self.theme, name, body).into_any_element()
    }

    /// Takes away what nets have of their own in a row.
    pub(super) fn clear_button(
        &self,
        name: &'static str,
        nets: &[NetId],
        clear: impl Fn(&mut NetRules) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let nets = nets.to_vec();
        let id = format!("clear {name}");
        let read_out = format!("Clear {}", name.to_lowercase());
        icon_button(
            SharedString::from(id.clone()),
            read_out,
            icons::CLEAR,
            true,
            &self.theme,
        )
        .text_color(self.theme.gold_text)
        .debug_selector(move || id)
        .tooltip(tip(&self.theme, "Follow class and rules", String::new()))
        .on_click(cx.listener(move |this, _, _, cx| {
            let change = |_, own: &mut NetRules| {
                clear(own);
                Ok(())
            };
            this.choose_net_rules(&nets, change, cx);
        }))
        .into_any_element()
    }

    /// A value that opens the list of what else it can be, grey while it is not the nets' own. Each choice has its name
    /// and whether it is chosen, and `give` gives it to one net.
    pub(super) fn net_chooser<T: Clone + 'static>(
        &self,
        (name, words, is_own): (&'static str, impl Into<SharedString>, bool),
        origin: Option<&Origin>,
        nets: &[NetId],
        choices: Vec<(impl Into<SharedString>, T, bool)>,
        give: impl Fn(&Design, NetId, &mut NetRules, &T) -> Result<(), String> + Copy + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ink = if is_own { self.theme.ink } else { self.theme.ink3 };
        let button = row_chooser(SharedString::from(format!("net {name}")), name, words, &self.theme)
            .text_color(ink)
            .when(is_own, |s| s.font_weight(FontWeight::SEMIBOLD))
            .debug_selector(move || format!("net {name}"));
        let choices: Vec<_> = choices
            .into_iter()
            .map(|(name, to, on)| (name.into(), to, on))
            .collect();
        let nets = nets.to_vec();
        let opened = opens(button, cx, move |this, at, window, cx| {
            let line = |(name, to, on): &(SharedString, T, bool)| {
                let (to, nets) = (to.clone(), nets.clone());
                let act = move |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
                    let design = this.design.clone();
                    this.choose_net_rules(&nets, |net, own| give(&design, net, own, &to), cx);
                };
                Some(MenuLine::new(name.clone(), act).on(*on))
            };
            let list = choices.iter().map(line).collect();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        let origin = origin.map(|origin| self.origin_words(format!("origin {name}").into(), origin));
        let body = div().flex().items_center().gap(px(4.));
        body.child(div().flex_1().min_w_0().child(opened))
            .children(origin)
            .into_any_element()
    }

    /// Who decides a value, small and grey, with the whole of it for whoever points at it.
    pub(super) fn origin_words(&self, id: SharedString, origin: &Origin) -> AnyElement {
        let selector = id.to_string();
        div()
            .id(id)
            .debug_selector(move || selector)
            .min_w_0()
            .truncate()
            .text_size(px(12.))
            .text_color(self.theme.ink3)
            .child(briefly(origin))
            .tooltip(tip(&self.theme, in_full(origin), String::new()))
            .into_any_element()
    }

    /// Titles of the columns above boxes.
    pub(super) fn box_titles(&self, titles: impl IntoIterator<Item = String>) -> AnyElement {
        let title = |title: String| div().flex_1().min_w_0().pl(px(INSET)).child(title);
        div()
            .flex()
            .gap(px(2.))
            .pl(px(NAME))
            // A long one may reach over the room for the button.
            .whitespace_nowrap()
            .pr(px(CLEAR + 2. - INSET + 2.))
            .text_size(px(12.))
            .text_color(self.theme.ink3)
            .children(titles.into_iter().map(title))
            .into_any_element()
    }
}
