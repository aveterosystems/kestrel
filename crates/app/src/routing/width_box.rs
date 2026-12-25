//! The box for the width of the track that is on its way, and the list of widths beside it.

use ecad_model::Nm;
use gpui::{
    AnyElement, AppContext, Context, Entity, Focusable, IntoElement, ParentElement, Role, Styled, Window, div, px,
};
use gpui_base::input::{InputAccessibility, InputEvent, InputState};

use crate::{editing::amount, overlays::MenuLine, widgets::field, workspace::Workspace};

/// The box, and why what was typed in it cannot be.
pub(super) struct WidthBox {
    state: Entity<InputState>,
    wrong: Option<&'static str>,
}

impl Workspace {
    /// The box to type a width in, and beside it the widths that are at hand.
    pub(super) fn width_boxes(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(width) = self.routing.track().map(|track| track.route.width()) else {
            return div().into_any_element();
        };
        let shown = self.unit().show(width as f64, 3);
        let state = self.width_state(window, cx);
        // Someone may be typing there.
        if !state.focus_handle(cx).is_focused(window) && state.read(cx).value().as_ref() != shown {
            state.update(cx, |state, cx| state.set_value(shown, window, cx));
        }
        let theme = self.theme.clone();
        let title = div()
            .text_size(px(12.))
            .text_color(theme.ink3)
            .mb(px(1.))
            .child("Width");
        let body = div()
            .flex_1()
            .min_w_0()
            .child(title)
            .child(field(&state, &theme, window, cx));
        let list = self.choice_box(
            "widths",
            "Usual widths",
            self.name_of_width(width),
            cx,
            Self::width_lines,
        );
        let wrong = self.routing.width_box.as_ref().and_then(|typed| typed.wrong);
        div()
            .child(div().flex().gap(px(6.)).child(body).child(list))
            .children(wrong.map(|why| div().mt(px(4.)).text_color(theme.err).child(why)))
            .into_any_element()
    }

    /// Goes to the box, once it is on show.
    pub(super) fn type_width(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.routing.track().is_some() {
            let state = self.width_state(window, cx);
            // What is typed takes the place of the width that is there.
            state.update(cx, |state, cx| {
                state.focus(window, cx);
                state.select_all(window, cx);
            });
        }
    }

    fn width_state(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some(typed) = &self.routing.width_box {
            return typed.state.clone();
        }
        let state = cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            state.set_accessibility(InputAccessibility::new(Some(Role::TextInput)).with_label(Some("Width".into())));
            state
        });
        cx.subscribe_in(&state, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => this.width_typed(window, cx),
            InputEvent::Blur => {
                this.routing.width_box.iter_mut().for_each(|typed| typed.wrong = None);
                cx.notify();
            }
            _ => {}
        })
        .detach();
        self.routing.width_box = Some(WidthBox {
            state: state.clone(),
            wrong: None,
        });
        state
    }

    /// Takes the width that was typed, and gives the keys back to the board.
    fn width_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let unit = self.unit();
        let Some(typed) = &mut self.routing.width_box else {
            return;
        };
        let words = typed.state.read(cx).value().trim().to_owned();
        match amount::length(&words, unit) {
            Ok(width) if width > 0 => {
                typed.wrong = None;
                self.set_track_width(Some(width), cx);
                self.say_if_kept(width, cx);
                self.panes_focus[1].focus(window, cx);
            }
            Ok(_) => typed.wrong = Some("A track is wider than that."),
            Err(why) => typed.wrong = Some(why),
        }
        cx.notify();
    }

    /// Says so when the rules allow another width only.
    fn say_if_kept(&mut self, wanted: Nm, cx: &mut Context<Self>) {
        let Some(width) = self.routing.track().map(|track| track.route.width()) else {
            return;
        };
        if width != wanted {
            let limit = self.unit().full(width as f64, 3);
            let words = if width > wanted { "at least" } else { "at most" };
            self.flash(format!("The rules ask for {words} {limit} here."), cx);
        }
    }

    fn name_of_width(&self, width: Nm) -> &'static str {
        let widths = self.routing.track().map(|track| track.route.widths());
        match widths {
            Some(widths) if width == widths.usual => "Usual",
            Some(widths) if width == widths.least => "Narrowest",
            Some(widths) if Some(width) == widths.most => "Widest",
            _ => "Other",
        }
    }

    /// What the rules prefer and allow, and the widths this net has already.
    fn width_lines(&self) -> Vec<MenuLine> {
        let Some(track) = self.routing.track() else {
            return vec![];
        };
        let (widths, now, net) = (track.route.widths(), track.route.width(), track.route.net());
        let named = [
            ("Usual", Some(widths.usual)),
            ("Narrowest", Some(widths.least)),
            ("Widest", widths.most),
        ];
        let mut all: Vec<(String, Nm)> = vec![];
        let mut add = |name: &str, width: Nm| {
            if width > 1 && !all.iter().any(|(_, known)| *known == width) {
                all.push((format!("{name}, {}", self.unit().full(width as f64, 3)), width));
            }
        };
        named
            .into_iter()
            .for_each(|(name, width)| width.into_iter().for_each(|width| add(name, width)));
        let facts = self.design.net(net);
        if facts.tracks > 0 {
            add("On this net", facts.width.0);
            add("On this net", facts.width.1);
        }
        let line = |(name, width): (String, Nm)| {
            MenuLine::new(name, move |this, _, cx| this.set_track_width(Some(width), cx)).on(width == now)
        };
        all.into_iter().map(line).collect()
    }
}
