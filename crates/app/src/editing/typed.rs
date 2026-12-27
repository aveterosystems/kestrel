//! Boxes that show what the design says until someone types in them. What is typed waits there until it is entered,
//! and when it cannot be done the box says why and shakes.

use std::{collections::BTreeMap, time::Instant};

use gpui::{App, AppContext, Context, Div, Entity, Focusable, Role, SharedString, Styled, Window, prelude::*, px};
use gpui_base::input::{InputAccessibility, InputEvent, InputState};

use crate::{
    theme::Theme,
    widgets::{field, progress, row_field},
    workspace::{Selection, Workspace},
};

/// What a box is about: the state of the design, and what was selected.
pub(crate) type About = (u64, Selection);

/// The boxes that have been on show, each with what is in it. `A` says what they are about.
pub(crate) struct TypedBoxes<K, A = About>(BTreeMap<K, Typed<A>>);

struct Typed<A> {
    state: Entity<InputState>,
    /// What the design said when it was last filled in.
    shown: String,
    /// What it says when it is empty.
    placeholder: SharedString,
    about: A,
    /// Why what was typed cannot be done, and when that was said.
    wrong: Option<(Instant, String)>,
    /// What was in the box when it was last entered. Anything else has not been refused.
    tried: String,
    /// What was being typed, as `typed_as_is` gives it, when the box was left. It is still entered, as the box is drawn once
    /// more before it is told that it was left.
    left: Option<(String, String, A)>,
}

impl<K, A> Default for TypedBoxes<K, A> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<K: Ord + Clone + 'static, A: Clone + PartialEq> TypedBoxes<K, A> {
    /// The box with what it should show now, unless someone is typing in it. `make` makes it the first time.
    pub(crate) fn show(
        &mut self,
        key: &K,
        (shown, placeholder, about): (String, impl Into<SharedString>, A),
        make: impl FnOnce(&mut Window, &mut Context<Workspace>) -> Entity<InputState>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Div {
        let (state, shaken) = self.keep_up(key, (shown, placeholder.into(), about), make, window, cx);
        shaking(field(&state, theme, window, cx), shaken, theme)
    }

    /// The same for a row of the panel, where it reads as plain words until it is used. Between what it should show and
    /// what that is about stand what it says when it is empty, and the unit after a figure.
    pub(crate) fn show_in_row(
        &mut self,
        key: &K,
        (shown, (placeholder, unit), about): (String, (impl Into<SharedString>, &'static str), A),
        make: impl FnOnce(&mut Window, &mut Context<Workspace>) -> Entity<InputState>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Div {
        let placeholder = placeholder.into();
        let (state, shaken) = self.keep_up(key, (shown, placeholder.clone(), about), make, window, cx);
        shaking(row_field(&state, (placeholder, unit), theme, window, cx), shaken, theme)
    }

    /// Brings a box up to date, and says how far it is through shaking when what is in it was refused.
    fn keep_up(
        &mut self,
        key: &K,
        (shown, placeholder, about): (String, SharedString, A),
        make: impl FnOnce(&mut Window, &mut Context<Workspace>) -> Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> (Entity<InputState>, Option<f32>) {
        let typed = self.0.entry(key.clone()).or_insert_with(|| Typed {
            state: make(window, cx),
            shown: String::new(),
            placeholder: SharedString::default(),
            about: about.clone(),
            wrong: None,
            tried: String::new(),
            left: None,
        });
        if typed.placeholder != placeholder {
            typed.placeholder = placeholder.clone();
            typed
                .state
                .update(cx, |s, cx| s.set_placeholder(placeholder, window, cx));
        }
        let focused = typed.state.focus_handle(cx).is_focused(window);
        if typed.wrong.is_some() && typed.state.read(cx).value().trim() != typed.tried {
            typed.wrong = None;
        }
        let is_untouched = typed.state.read(cx).value().as_ref() == typed.shown;
        // Someone is typing there, unless it is about something else by now.
        if !focused || is_untouched || typed.about != about {
            let words = typed.state.read(cx).value().to_string();
            if typed.wrong.is_none() && words != typed.shown {
                typed.left = Some((words, typed.shown.clone(), typed.about.clone()));
            }
            if typed.shown != shown || typed.state.read(cx).value().as_ref() != shown {
                put_in(&typed.state, &shown, window, cx);
            }
            (typed.shown, typed.about, typed.wrong) = (shown, about, None);
        }
        let shaken = typed.wrong.as_ref().map(|(at, _)| progress(*at, 300, window, cx));
        (typed.state.clone(), shaken)
    }

    /// Puts the keyboard in a box that is on show.
    pub(crate) fn focus(&self, key: &K, window: &mut Window, cx: &mut Context<Workspace>) {
        if let Some(typed) = self.0.get(key) {
            let state = typed.state.clone();
            // It may be drawn for the first time just now, and can only be gone to after that.
            window.defer(cx, move |window, cx| {
                state.update(cx, |state, cx| {
                    state.focus(window, cx);
                    // What is typed takes the place of what is there.
                    state.select_all(window, cx);
                })
            });
        }
    }

    /// What is in a box now, entered or not.
    pub(super) fn words(&self, key: &K, cx: &App) -> Option<String> {
        Some(self.0.get(key)?.state.read(cx).value().trim().to_owned())
    }

    /// What has been typed, what was shown before that, and what about.
    pub(crate) fn typed(&mut self, key: &K, cx: &Context<Workspace>) -> Option<(String, String, A)> {
        let (words, shown, about) = self.typed_as_is(key, cx)?;
        Some((words.trim().to_owned(), shown, about))
    }

    /// The same with the spaces round it.
    pub(crate) fn typed_as_is(&mut self, key: &K, cx: &Context<Workspace>) -> Option<(String, String, A)> {
        let typed = self.0.get_mut(key)?;
        if let Some(left) = typed.left.take() {
            return Some(left);
        }
        let words = typed.state.read(cx).value().to_string();
        words.trim().clone_into(&mut typed.tried);
        Some((words, typed.shown.clone(), typed.about.clone()))
    }

    pub(crate) fn fill(&mut self, key: &K, words: String, about: A, window: &mut Window, cx: &mut Context<Workspace>) {
        if let Some(typed) = self.0.get_mut(key) {
            put_in(&typed.state, &words, window, cx);
            (typed.shown, typed.about, typed.wrong, typed.left) = (words, about, None, None);
        }
    }

    pub(crate) fn refuse(&mut self, key: &K, why: String) {
        if let Some(typed) = self.0.get_mut(key) {
            typed.wrong = Some((Instant::now(), why));
        }
    }

    pub(crate) fn wrong(&self, key: &K) -> Option<&str> {
        self.0.get(key)?.wrong.as_ref().map(|w| &*w.1)
    }

    /// What is wrong in any of the boxes.
    pub(crate) fn first_wrong(&self) -> Option<&str> {
        self.0.values().find_map(|typed| typed.wrong.as_ref()).map(|w| &*w.1)
    }

    /// Puts back what was typed and not entered.
    pub(crate) fn forget(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        for typed in self.0.values_mut() {
            typed
                .state
                .update(cx, |s, cx| s.set_value(typed.shown.clone(), window, cx));
            (typed.wrong, typed.left) = (None, None);
        }
    }

    #[cfg(test)]
    pub(crate) fn state(&self, key: &K) -> Entity<InputState> {
        self.0[key].state.clone()
    }

    #[cfg(test)]
    pub(crate) fn placeholder(&self, key: &K) -> &str {
        &self.0[key].placeholder
    }
}

/// Fills a box in. Where the keyboard is in it, what is typed next takes the place of that.
pub(crate) fn put_in(state: &Entity<InputState>, words: &str, window: &mut Window, cx: &mut Context<Workspace>) {
    state.update(cx, |state, cx| {
        state.set_value(words.to_owned(), window, cx);
        if state.focus_handle(cx).is_focused(window) {
            state.select_all(window, cx);
        }
    });
}

fn shaking(body: Div, shaken: Option<f32>, theme: &Theme) -> Div {
    body.relative().when_some(shaken, |s, p| {
        let off = 4. * (1. - p) * (p * std::f32::consts::TAU * 3.).sin();
        s.border_color(theme.err).left(px(off))
    })
}

/// A new box. `entered` is told of Enter, and of leaving the box with `true`.
pub(crate) fn new_box(
    name: SharedString,
    entered: impl Fn(&mut Workspace, bool, &mut Window, &mut Context<Workspace>) + 'static,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Entity<InputState> {
    let state = cx.new(|cx| {
        let mut state = InputState::new(window, cx);
        state.set_accessibility(InputAccessibility::new(Some(Role::TextInput)).with_label(Some(name)));
        state
    });
    cx.subscribe_in(&state, window, move |this, state, e: &InputEvent, window, cx| match e {
        InputEvent::PressEnter { .. } => {
            let before = this.versions();
            entered(this, false, window, cx);
            this.entered_in(state, before, cx);
            state.update(cx, |state, cx| state.select_all(window, cx));
        }
        InputEvent::Change => this.typed_in(state, cx),
        InputEvent::Blur => entered(this, true, window, cx),
        _ => {}
    })
    .detach();
    state
}
