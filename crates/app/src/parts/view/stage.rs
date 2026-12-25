//! The symbol, the footprint and the 3D model of a part side by side.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, Context, CursorStyle, Div, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement,
    ScrollEvent, Styled, canvas, div, prelude::*, px,
};

use crate::{
    layout::Rect,
    parts::{
        stage::{Drawing, RADIUS},
        view::Room,
    },
    widgets::{NOTE, floating, marked, rect},
    workspace::Workspace,
};

const GAP: f32 = 6.;

impl Workspace {
    pub(super) fn part_stage(&self, room: Room, cx: &mut Context<Self>) -> Div {
        let symbol = self.figure(Drawing::Symbol, "Symbol", cx);
        let footprint = self.figure(Drawing::Footprint, "Footprint", cx);
        let has_model = room != Room::Panel { is_tall: false };
        let model = has_model.then(|| self.figure(Drawing::Model, "3D model", cx));
        let row = || div().flex().gap(px(GAP)).min_h_0();
        let body = match room {
            Room::Window { .. } => row().flex_1().my(px(12.)).child(symbol).child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(GAP))
                    .child(footprint)
                    .children(model),
            ),
            Room::Panel { is_tall } => div()
                .flex()
                .flex_col()
                .flex_none()
                .gap(px(GAP))
                .my(px(8.))
                .child(
                    row()
                        .h(px(if is_tall { 132. } else { 128. }))
                        .child(symbol)
                        .child(footprint),
                )
                .children(model.map(|model| row().h(px(132.)).child(model))),
        };
        body.relative().children(self.pin_note())
    }

    /// One of the drawings, with everything the pointer does on it.
    fn figure(&self, drawing: Drawing, caption: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let stage = &self.parts.stage;
        let picture = match drawing {
            Drawing::Symbol => stage.symbol.clone().into_any_element(),
            Drawing::Footprint => stage.footprint.clone().into_any_element(),
            Drawing::Model => stage.model.clone().into_any_element(),
        };
        let area = Rc::new(Cell::new(Rect::default()));
        let seen = area.clone();
        let measure = canvas(move |b, _, _| seen.set(rect(b)), |_, _, _, _| {});
        let [moved, pressed, turned] = [area.clone(), area.clone(), area];
        let missing = self.missing_note(drawing);
        let caption = div().absolute().left(px(11.)).top(px(8.)).child(caption);
        div()
            .id(("figure", drawing as usize))
            .debug_selector(move || format!("figure {drawing:?}"))
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .rounded(px(RADIUS))
            .bg(theme.ground)
            .cursor(match drawing {
                Drawing::Model => CursorStyle::OpenHand,
                _ => CursorStyle::Arrow,
            })
            .child(measure.absolute().inset_0())
            .child(div().absolute().inset_0().child(picture))
            .child(caption.text_size(px(12.)).text_color(theme.ink3))
            .children(missing.map(|text| {
                let line = div().absolute().left_0().right_0().bottom(px(10.)).text_center();
                line.text_size(px(12.)).text_color(theme.ink3).child(text)
            }))
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                this.point_at_part(drawing, e.position, moved.get(), cx);
            }))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over && !this.is_dragging_part() {
                    this.light_pins(None, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    this.grab_part(drawing, e.position, pressed.get(), cx);
                }),
            )
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.let_go_of_part()))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.let_go_of_part()))
            .on_scroll(cx.listener(move |this, e: &ScrollEvent, _, cx| {
                this.zoom_part(drawing, e, turned.get(), cx);
            }))
            .into_any_element()
    }

    /// What is said in place of a drawing that there is not.
    fn missing_note(&self, drawing: Drawing) -> Option<&'static str> {
        let part = self.parts.part.as_ref()?;
        match (drawing, &part.body) {
            (Drawing::Symbol, _) => None,
            (Drawing::Footprint, None) => Some("No footprint"),
            (Drawing::Footprint, Some(_)) => None,
            (Drawing::Model, body) => {
                let has_model = body
                    .as_ref()
                    .is_some_and(|body| body.models.iter().any(|model| model.visible));
                (!has_model).then_some("No 3D model")
            }
        }
    }

    /// The pins that are pointed at, over the foot of the drawings.
    fn pin_note(&self) -> Option<Div> {
        let theme = &self.theme;
        let joined = self.parts.part.as_ref()?.bench.joined.get(self.parts.lit?)?;
        let note = floating(theme, NOTE)
            .debug_selector(|| "part pins".into())
            .px(px(11.))
            .py(px(4.))
            .whitespace_nowrap()
            .child(marked(joined.text()));
        let line = div().absolute().left_0().right_0().bottom(px(10.));
        Some(line.flex().justify_center().child(note))
    }
}
