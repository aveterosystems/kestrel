//! A colour picker: the shades of a hue, the hues, and a box for a hex code.

use std::rc::Rc;

use gpui::{App, Context, ElementId, Entity, IntoElement, RenderOnce, Role, Subscription, Window, div, prelude::*, px};
use gpui_base::input::{InputAccessibility, InputEvent, InputState};

use super::pad::{Pad, pad};
use crate::{
    theme::{Hsv, Theme, read_hex},
    widgets::field,
};

/// Where the picker is while there is no colour.
const START: u32 = 0xe5484d;

type Set = Rc<dyn Fn(u32, &mut Window, &mut App)>;

/// A picker that shows `colour`, if there is one yet, and gives each new one to `set`.
pub(crate) fn colour_picker<V: 'static>(
    id: impl Into<ElementId>,
    colour: Option<u32>,
    theme: &Theme,
    cx: &mut Context<V>,
    set: impl Fn(&mut V, u32, &mut Context<V>) + 'static,
) -> ColourPicker {
    let view = cx.entity();
    ColourPicker {
        id: id.into(),
        colour,
        theme: theme.clone(),
        set: Rc::new(move |colour, _, cx| view.update(cx, |this, cx| set(this, colour, cx))),
    }
}

#[derive(IntoElement)]
pub(crate) struct ColourPicker {
    id: ElementId,
    colour: Option<u32>,
    theme: Theme,
    set: Set,
}

impl RenderOnce for ColourPicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (theme, colour) = (&self.theme, self.colour);
        let picking = window.use_keyed_state(self.id.clone(), cx, |window, cx| {
            Picking::new(colour, self.set.clone(), window, cx)
        });
        picking.update(cx, |picking, cx| picking.follow(colour, self.set, window, cx));
        let is_refused = picking.read(cx).is_refused(cx);
        let Picking { at, code, .. } = picking.read(cx);
        let at = *at;
        let code = field(code, theme, window, cx)
            .w(px(92.))
            .debug_selector(|| "hex".into());
        // Beside the box, so that nothing moves.
        let why = is_refused.then(|| {
            let words = div().text_color(theme.err).child("Not a hex code");
            words.debug_selector(|| "wrong hex".into())
        });
        let code = div().flex().items_center().gap(px(8.)).child("Hex").child(code);
        div()
            .id(self.id)
            .flex()
            .flex_col()
            .gap(px(10.))
            .py(px(5.))
            .child(pad(Pad::Shades, at, &picking, theme).h(px(130.)))
            .child(pad(Pad::Hues, at, &picking, theme).h(px(14.)))
            .child(code.children(why))
    }
}

/// What a picker holds while it is on show.
pub(super) struct Picking {
    at: Hsv,
    /// The colour of what it is for.
    colour: Option<u32>,
    code: Entity<InputState>,
    /// The words that were entered and aren't a colour.
    refused: Option<String>,
    set: Set,
    _typed: Subscription,
}

impl Picking {
    fn new(colour: Option<u32>, set: Set, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let code = cx.new(|cx| {
            let mut code = InputState::new(window, cx);
            code.set_accessibility(InputAccessibility::new(Some(Role::TextInput)).with_label(Some("Hex code".into())));
            code
        });
        Self {
            at: Hsv::of(colour.unwrap_or(START)),
            colour,
            _typed: cx.subscribe_in(&code, window, |this, _, e, window, cx| this.typed(e, window, cx)),
            code,
            refused: None,
            set,
        }
    }

    pub(super) fn at(&self) -> Hsv {
        self.at
    }

    /// Whether the refused words are still in the box. Enter can type a line break after it, so a change alone says
    /// nothing.
    fn is_refused(&self, cx: &App) -> bool {
        let words = self.code.read(cx).value();
        self.refused.as_deref() == Some(words.trim())
    }

    /// Goes somewhere in the picker, and gives the colour there.
    pub(super) fn go(&mut self, to: Hsv, window: &mut Window, cx: &mut Context<Self>) {
        self.at = to;
        self.give(to.colour(), window, cx);
        cx.notify();
    }

    fn give(&mut self, colour: u32, window: &mut Window, cx: &mut Context<Self>) {
        if self.colour != Some(colour) {
            self.colour = Some(colour);
            (self.set.clone())(colour, window, cx);
        }
    }

    /// Shows the colour as it is now. What is being typed stays, unless the colour became another.
    fn follow(&mut self, colour: Option<u32>, set: Set, window: &mut Window, cx: &mut Context<Self>) {
        self.set = set;
        let is_other = self.colour != colour || colour.is_some_and(|colour| self.at.colour() != colour);
        self.colour = colour;
        if let Some(colour) = colour {
            self.at.follow(colour);
        }
        let code = self.code.read(cx);
        let is_typed = gpui::Focusable::focus_handle(code, cx).is_focused(window) && !is_other;
        if !is_typed && read_hex(&code.value()) != colour {
            self.refused = None;
            let words = colour.map_or(String::new(), |colour| format!("#{colour:06x}"));
            self.code.update(cx, |code, cx| code.set_value(words, window, cx));
        }
    }

    fn typed(&mut self, event: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        let words = self.code.read(cx).value();
        let read = read_hex(&words);
        match event {
            InputEvent::Change => {
                // Three digits may be on their way to six.
                if let Some(colour) = read.filter(|_| words.trim().trim_start_matches('#').len() == 6) {
                    self.give(colour, window, cx);
                }
            }
            InputEvent::PressEnter { .. } => {
                self.refused = read.is_none().then(|| words.trim().to_owned());
                if let Some(colour) = read {
                    self.give(colour, window, cx);
                }
            }
            _ => {}
        }
        cx.notify();
    }
}
