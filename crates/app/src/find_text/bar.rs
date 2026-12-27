//! The bar at the top right of the schematic: what to look for, how, and what to put in its place.

use ecad_edit::schematic::{Searched, Wanted};
use gpui::{AnyElement, App, Context, Div, MouseDownEvent, SharedString, Window, div, prelude::*, px};

use crate::{
    overlays::{MenuLine, OverlayContent},
    widgets::{NOTE, button, chooser, field, floating, icon_button, icons, opens, quiet, tip},
    workspace::Workspace,
};

pub(super) const WIDE: f32 = 348.;

/// What stands under the box begins where the box does, after the button before it.
const INDENT: f32 = 27.;

/// Where to look, with what the bar and its menu call it.
const TEXTS: [(Searched, &str); 3] = [
    (Searched::All, "All texts"),
    (Searched::NetNames, "Net names"),
    (Searched::References, "References"),
];

/// A way of looking that is on or off: what its button says, what it does, and where it is kept.
type Way = (&'static str, &'static str, fn(&mut Wanted) -> &mut bool);

const WAYS: [Way; 3] = [
    ("Aa", "Match case", |how| &mut how.match_case),
    ("Word", "Whole words only", |how| &mut how.whole_words),
    (
        "* ?",
        "Wildcards. * is any text, ? is any character. The whole text has to match.",
        |how| &mut how.wildcards,
    ),
];

impl Workspace {
    /// Below the bar that every drawing has.
    pub(crate) fn find_text_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.find_text.is_open {
            return None;
        }
        if std::mem::take(&mut self.find_text.takes_keys) && !self.types_in_find_text(window, cx) {
            self.type_in_find_text(window, cx);
        }
        let body = floating(&self.theme, NOTE)
            .occlude()
            .w_full()
            .max_w(px(WIDE))
            .p(px(6.))
            .flex()
            .flex_col()
            .gap(px(5.))
            .child(self.find_row(window, cx))
            .when(self.find_text.replaces, |s| s.child(self.replace_row(window, cx)))
            .child(self.ways_row(cx));
        let place = div()
            .absolute()
            .top(px(43.))
            .left(px(8.))
            .right(px(8.))
            .flex()
            .justify_end()
            .child(body);
        Some(place.into_any_element())
    }

    fn find_row(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let step = |id: &'static str, name: &'static str, cx: &mut Context<Self>| {
            let look = icons::action(if id == "findnext" { "nextfound" } else { "prevfound" }, false);
            icon_button(id, name, look, true, theme)
                .debug_selector(move || id.into())
                .tooltip(tip(theme, name, self.keys.text(id)))
                .on_click(cx.listener(move |this, _, window, cx| this.step_to_text(id == "findnext", window, cx)))
        };
        let replaces = self.find_text.replaces;
        let (fold, about) = match replaces {
            true => (icons::CARET, "Hide replace"),
            false => (icons::CARET_SHUT, "Replace"),
        };
        let fold = icon_button("show-replace", about, fold, true, theme)
            .aria_expanded(replaces)
            .debug_selector(|| "show-replace".into())
            .tooltip(tip(theme, about, self.keys.text("replace")))
            .on_click(cx.listener(|this, _, window, cx| {
                let shown = !this.find_text.replaces;
                this.find_text.replaces = shown;
                let input = if shown { &this.inputs.replace } else { &this.inputs.find };
                input.clone().update(cx, |input, cx| input.focus(window, cx));
                cx.notify();
            }));
        row()
            .child(buttons().child(fold))
            .child(field(&self.inputs.find, theme, window, cx).flex_1().min_w_0())
            .child(
                div()
                    .flex_none()
                    .px(px(5.))
                    .text_color(theme.ink3)
                    .child(self.how_many_texts(cx)),
            )
            .child(
                buttons()
                    .child(step("findprev", "Previous match", cx))
                    .child(step("findnext", "Next match", cx))
                    .child(
                        icon_button("close-find", "Close", icons::CLOSE, true, theme)
                            .debug_selector(|| "close-find".into())
                            .tooltip(tip(theme, "Close", "Esc".into()))
                            .on_click(cx.listener(|this, _, window, cx| this.close_find_text(window, cx))),
                    ),
            )
    }

    pub(crate) fn how_many_texts(&self, cx: &App) -> SharedString {
        let all = self.find_text.found.len();
        match self.find_text.at {
            _ if self.inputs.find.read(cx).value().is_empty() => "".into(),
            Some(at) => format!("{} of {all}", at + 1).into(),
            None if all == 0 => "None".into(),
            None => format!("{all} found").into(),
        }
    }

    fn replace_row(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        row()
            .pl(px(INDENT))
            .child(field(&self.inputs.replace, theme, window, cx).flex_1().min_w_0())
            .child(
                buttons()
                    .child(
                        button("replace-one", "Replace", theme)
                            .debug_selector(|| "replace-one".into())
                            .on_click(cx.listener(|this, _, window, cx| this.replace_text(window, cx))),
                    )
                    .child(
                        button("replace-all", "Replace all", theme)
                            .debug_selector(|| "replace-all".into())
                            .on_click(cx.listener(|this, _, _, cx| this.replace_all_texts(cx))),
                    ),
            )
    }

    /// How to look, and where.
    fn ways_row(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let ways = WAYS.map(|(name, about, at)| {
            let on = *at(&mut self.find_text.how.clone());
            quiet(name, name, on, theme)
                .aria_label(about)
                .aria_toggled(on.into())
                .debug_selector(move || format!("way {name}"))
                .tooltip(tip(theme, about, String::new()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let way = at(&mut this.find_text.how);
                    *way = !*way;
                    this.search_texts(cx);
                }))
        });
        let where_from = if self.find_text.only_this_sheet {
            "This sheet"
        } else {
            "All sheets"
        };
        let what = TEXTS.iter().find(|(within, _)| *within == self.find_text.how.within);
        let what = what.map_or("", |(_, name)| name);
        let sheets = chooser("find-sheets", "Sheets", where_from, theme).debug_selector(|| "find-sheets".into());
        let texts = chooser("find-texts", "Texts", what, theme).debug_selector(|| "find-texts".into());
        buttons()
            .flex_shrink_1()
            .min_w_0()
            .pl(px(INDENT))
            .children(ways)
            .child(opens(sheets.px(px(6.)), cx, |this, at, window, cx| {
                let list = this.sheet_choices();
                this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
            }))
            .child(opens(texts.px(px(6.)), cx, |this, at, window, cx| {
                let list = this.text_choices();
                this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
            }))
    }

    fn sheet_choices(&self) -> Vec<Option<MenuLine>> {
        let line = |name: &'static str, only: bool| {
            let line = MenuLine::new(name, move |this: &mut Workspace, _, cx| {
                this.find_text.only_this_sheet = only;
                this.search_texts(cx);
            });
            Some(line.on(only == self.find_text.only_this_sheet))
        };
        vec![line("All sheets", false), line("This sheet", true)]
    }

    fn text_choices(&self) -> Vec<Option<MenuLine>> {
        let how = &self.find_text.how;
        let mut list: Vec<_> = TEXTS
            .iter()
            .map(|(within, name)| {
                let line = MenuLine::new(*name, move |this: &mut Workspace, _, cx| {
                    this.find_text.how.within = *within;
                    this.search_texts(cx);
                });
                Some(line.on(*within == how.within))
            })
            .collect();
        let hidden = MenuLine::new("Hidden fields too", |this: &mut Workspace, _, cx| {
            this.find_text.how.hidden = !this.find_text.how.hidden;
            this.search_texts(cx);
        });
        list.extend([None, Some(hidden.on(how.hidden))]);
        list
    }
}

fn row() -> Div {
    div().flex().items_center().gap(px(3.))
}

/// Buttons that leave the keyboard in the box, so that Enter and Escape go on working after them.
fn buttons() -> Div {
    let keep = |_: &MouseDownEvent, window: &mut Window, _: &mut App| window.prevent_default();
    row().flex_none().capture_any_mouse_down(keep)
}
