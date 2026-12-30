//! The choices for marking up the silkscreen, in the popover that the command opens.

use ecad_actions::{OnSide, References, TextKind, Wording};
use gpui::{AnyElement, AppContext, Context, IntoElement, ParentElement, Role, Styled, Window, div, prelude::*, px};
use gpui_base::input::{InputAccessibility, InputEvent, InputState};

use super::NEW_LINE;
use crate::{
    editing::boxes::Figure,
    widgets::{Seg, choice, field, follows, heading, main_button, seg, tick},
    workspace::Workspace,
};

/// How high the list of texts gets before it scrolls.
const LIST: f32 = 232.;

impl Workspace {
    pub(crate) fn silkscreen_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let mut out = vec![heading("Mark up silkscreen").into_any_element()];
        out.extend(self.silkscreen_scope(cx));
        out.extend(self.silkscreen_references(cx));
        out.push(self.silkscreen_kinds(cx));
        let side = OnSide::ALL.iter().position(|side| *side == self.silkscreen.side);
        let pick = |this: &mut Self, n: usize, _: &mut Window, cx: &mut Context<Self>| {
            this.silkscreen.side = OnSide::ALL[n];
            cx.notify();
        };
        let sides = ["Part's side", "Other side", "Both sides"].map(choice).into();
        let height = self.figure_boxes(&[Figure::MarkingHeight], window, cx);
        out.extend([
            height.mt(px(8.)).into_any_element(),
            heading("Side, for through-hole parts").into_any_element(),
            seg("silkside", Seg::Wide, sides, side, &theme, cx, pick).into_any_element(),
            heading("Texts").into_any_element(),
            self.silkscreen_texts(window, cx),
        ]);
        let go = main_button("silkscreennow", "Place", &theme)
            .debug_selector(|| "silkscreennow".into())
            .w_full()
            .mt(px(12.))
            .on_click(cx.listener(|this, _, window, cx| {
                if this.silkscreen.kinds.is_empty() && this.silkscreen.references == References::Kept {
                    return this.flash("Tick what to place.", cx);
                }
                this.close_overlay(window, cx);
                this.mark_up(cx);
            }));
        out.push(go.into_any_element());
        out
    }

    /// Whether it is for the selected parts, where some are.
    fn silkscreen_scope(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let selected = self.parts_with_names().len();
        if selected == 0 {
            return None;
        }
        let names = vec![choice(format!("Selected, {selected}")), choice("All")];
        let on = Some(usize::from(!self.silkscreen.selected_only));
        let pick = |this: &mut Self, n: usize, _: &mut Window, cx: &mut Context<Self>| {
            this.silkscreen.selected_only = n == 0;
            cx.notify();
        };
        Some(seg("silkparts", Seg::Wide, names, on, &self.theme, cx, pick).into_any_element())
    }

    fn silkscreen_references(&self, cx: &mut Context<Self>) -> [AnyElement; 3] {
        let names = ["Hidden", "Shown", "As they are"].map(choice).into();
        let on = References::ALL
            .iter()
            .position(|one| *one == self.silkscreen.references);
        let pick = |this: &mut Self, n: usize, _: &mut Window, cx: &mut Context<Self>| {
            this.silkscreen.references = References::ALL[n];
            cx.notify();
        };
        [
            heading("References").into_any_element(),
            seg("silkreferences", Seg::Wide, names, on, &self.theme, cx, pick).into_any_element(),
            heading("Labels").into_any_element(),
        ]
    }

    fn silkscreen_kinds(&self, cx: &mut Context<Self>) -> AnyElement {
        let one = |kind: TextKind| {
            let name = match kind {
                TextKind::Functions => "Functions",
                TextKind::Pins => "Pins",
                TextKind::Polarity => "Pin 1 and polarity",
                TextKind::Warnings => "Warnings",
                TextKind::Board => "Board name",
            };
            let on = self.silkscreen.kinds.contains(&kind);
            tick(("silkkind", kind as usize), name, on, &self.theme)
                .debug_selector(move || format!("silk {}", kind.name()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let kinds = &mut this.silkscreen.kinds;
                    match kinds.iter().position(|other| *other == kind) {
                        Some(at) => _ = kinds.remove(at),
                        None => kinds.push(kind),
                    }
                    cx.notify();
                }))
        };
        let pairs = TextKind::ALL
            .chunks(2)
            .map(|pair| div().flex().gap(px(24.)).children(pair.iter().map(|&kind| one(kind))));
        div().mt(px(6.)).children(pairs.collect::<Vec<_>>()).into_any_element()
    }

    /// Each text with a box to say it in other words.
    fn silkscreen_texts(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let small = || div().text_size(px(12.)).text_color(theme.ink3);
        let shown = self.wordings_shown();
        if shown.is_empty() {
            return small().child("None for this choice.").into_any_element();
        }
        let rows: Vec<_> = shown
            .iter()
            .map(|wording| {
                let name = match wording.kind {
                    TextKind::Board => "Board".to_owned(),
                    _ => wording.name.clone(),
                };
                let name = div().w(px(92.)).flex_none().truncate().child(name);
                let body = self.wording_box(wording, window, cx);
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .mt(px(4.))
                    .child(name)
                    .child(body.flex_1().min_w_0())
            })
            .collect();
        let list = div().id("silktexts").max_h(px(LIST)).overflow_y_scroll();
        let list = follows(
            list,
            &self.scroll("silktexts"),
            div().px(px(1.)).pb(px(2.)).children(rows),
        );
        let hint = small()
            .mt(px(6.))
            .child("“ / ” starts a new line. An empty text is left out.");
        div().child(list).child(hint).into_any_element()
    }

    /// The box for one text, made when it is first shown.
    fn wording_box(&mut self, wording: &Wording, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let Wording { name, says, .. } = wording;
        if !self.silkscreen.boxes.contains_key(name) {
            let (label, words) = (name.clone(), says.replace('\n', NEW_LINE));
            let state = cx.new(|cx| {
                let mut state = InputState::new(window, cx).placeholder("Not known. What is it for?");
                let role = InputAccessibility::new(Some(Role::TextInput));
                state.set_accessibility(role.with_label(Some(format!("Text of {label}").into())));
                state.set_value(words.clone(), window, cx);
                state
            });
            let name = name.clone();
            let changed =
                move |this: &mut Self, state: gpui::Entity<InputState>, e: &InputEvent, cx: &mut Context<Self>| {
                    if matches!(e, InputEvent::Change) {
                        let typed = state.read(cx).value().to_string();
                        match typed == words {
                            true => _ = this.silkscreen.typed.remove(&name),
                            false => _ = this.silkscreen.typed.insert(name.clone(), typed),
                        }
                    }
                };
            cx.subscribe(&state, changed).detach();
            self.silkscreen.boxes.insert(wording.name.clone(), state);
        }
        let selector = format!("silk text {name}");
        field(&self.silkscreen.boxes[name], &self.theme, window, cx).debug_selector(move || selector)
    }
}
