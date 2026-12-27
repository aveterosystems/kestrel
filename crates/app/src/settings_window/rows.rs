//! A setting on a line of its own: what it is called, what can be chosen, and the way back to what it was.

use gpui::{AnyElement, App, ClickEvent, Context, Div, IntoElement, SharedString, Styled, Window, div, prelude::*, px};

use crate::{
    layout::Rect,
    overlays::{MenuLine, OverlayContent},
    theme::Theme,
    widgets::{Seg, boxed_chooser, choice, heading, link, opens, seg, switch},
    workspace::Workspace,
};

type Pressed = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Settings that belong together, under one heading.
pub(crate) struct Group {
    pub(super) name: SharedString,
    pub(super) rows: Vec<Row>,
}

impl Group {
    pub(crate) fn new(name: impl Into<SharedString>, rows: Vec<Row>) -> Self {
        Self {
            name: name.into(),
            rows,
        }
    }

    pub(super) fn view(self, theme: &Theme) -> AnyElement {
        div()
            .pb(px(6.))
            .child(heading(self.name))
            .children(self.rows.into_iter().map(|row| row.view(theme)))
            .into_any_element()
    }
}

/// One setting, or something else that takes the whole width.
pub(crate) struct Row {
    pub(super) name: SharedString,
    /// What else it is found by, such as its choices.
    pub(super) words: String,
    about: Option<SharedString>,
    reset: Option<Pressed>,
    control: AnyElement,
    is_whole: bool,
}

impl Row {
    /// A name with something at its right.
    pub(crate) fn new(name: impl Into<SharedString>, control: impl IntoElement) -> Self {
        Self {
            name: name.into(),
            words: String::new(),
            about: None,
            reset: None,
            control: control.into_any_element(),
            is_whole: false,
        }
    }

    /// Something that says itself what it is. `name` is what it is found by.
    pub(crate) fn whole(name: impl Into<SharedString>, control: impl IntoElement) -> Self {
        Self {
            is_whole: true,
            ..Self::new(name, control)
        }
    }

    /// A line below it, where the name doesn't say enough.
    pub(crate) fn about(mut self, about: impl Into<SharedString>) -> Self {
        self.about = Some(about.into());
        self
    }

    /// Has it found by these words as well.
    pub(crate) fn found_by(mut self, words: &str) -> Self {
        self.words = format!("{} {words}", self.words);
        self
    }

    /// Offers the way back, if it isn't as it was at first.
    pub(super) fn reset(
        mut self,
        is_changed: bool,
        reset: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.reset = is_changed.then(|| Box::new(reset) as Pressed);
        self
    }

    fn view(self, theme: &Theme) -> AnyElement {
        if self.is_whole {
            return self.control;
        }
        let name = self.name.clone();
        let reset = self.reset.map(|reset| {
            link(SharedString::from(format!("reset {name}")), "Reset", theme)
                .aria_label(format!("Reset {name}"))
                .debug_selector(|| format!("reset {name}"))
                .on_click(reset)
        });
        let line = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .min_h(px(35.))
            .child(div().flex_1().min_w_0().truncate().child(self.name))
            .children(reset)
            .child(self.control);
        let about = self
            .about
            .map(|about| div().pb(px(6.)).pr(px(60.)).text_color(theme.ink3).child(about));
        div().child(line).children(about).into_any_element()
    }
}

/// What a setting is, what it is at first, and what changes it.
pub(super) struct Of<T> {
    pub now: T,
    pub usual: T,
    pub set: fn(&mut Workspace, T, &mut Context<Workspace>),
}

impl Workspace {
    pub(super) fn switch_row(&self, name: &'static str, of: Of<bool>, cx: &mut Context<Self>) -> Row {
        let Of { now, usual, set } = of;
        let knob = switch(name, name, now, &self.theme)
            .debug_selector(|| name.into())
            .on_click(cx.listener(move |this, _, _, cx| set(this, !now, cx)));
        Row::new(name, knob).reset(now != usual, cx.listener(move |this, _, _, cx| set(this, usual, cx)))
    }

    /// All choices side by side, for a few with short names. `id` tells it from others of the same name.
    pub(super) fn seg_row<T: Copy + PartialEq + 'static>(
        &self,
        (id, name): (&'static str, &'static str),
        all: &'static [(T, &'static str)],
        of: Of<T>,
        cx: &mut Context<Self>,
    ) -> Row {
        let Of { now, usual, set } = of;
        let on = all.iter().position(|(one, _)| *one == now);
        let names = all.iter().map(|(_, name)| choice(*name)).collect();
        let buttons = seg(id, Seg::Plain, names, on, &self.theme, cx, move |this, i, _, cx| {
            set(this, all[i].0, cx);
        });
        let words: Vec<_> = all.iter().map(|(_, name)| *name).collect();
        Row::new(name, div().flex_none().debug_selector(|| id.into()).child(buttons))
            .found_by(&words.join(" "))
            .reset(now != usual, cx.listener(move |this, _, _, cx| set(this, usual, cx)))
    }

    /// A button that opens the list of choices, for many or for figures.
    pub(super) fn list_row<T: Copy + PartialEq + 'static>(
        &self,
        (id, name): (&'static str, &'static str),
        all: Vec<(T, String)>,
        of: Of<T>,
        cx: &mut Context<Self>,
    ) -> Row {
        let Of { now, usual, set } = of;
        let shown = all.iter().find(|(one, _)| *one == now);
        let shown = shown.map_or(String::new(), |(_, name)| name.clone());
        let words: Vec<_> = all.iter().map(|(_, name)| name.clone()).collect();
        let button = boxed_chooser(id, name, shown, &self.theme).debug_selector(|| id.into());
        let button = opens(button, cx, move |this, at: Rect, window, cx| {
            let line = |(one, name): &(T, String)| {
                let one = *one;
                let line = MenuLine::new(name.clone(), move |this: &mut Self, _, cx| set(this, one, cx));
                Some(line.on(one == now))
            };
            let lines = all.iter().map(line).collect();
            this.open_overlay(OverlayContent::Menu(lines, None), at, window, cx);
        });
        Row::new(name, div().flex_none().w(px(168.)).child(button))
            .found_by(&words.join(" "))
            .reset(now != usual, cx.listener(move |this, _, _, cx| set(this, usual, cx)))
    }

    /// Keeps a setting that nothing on show depends on until it is used.
    pub(super) fn keep_setting(&mut self, cx: &mut Context<Self>) {
        self.save_settings_soon(cx);
        cx.notify();
    }
}

/// A slider as wide as those of the window are.
pub(super) fn sliding(slider: impl IntoElement) -> Div {
    div().flex_none().w(px(190.)).flex().items_center().child(slider)
}
