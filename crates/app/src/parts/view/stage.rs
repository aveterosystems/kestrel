//! The symbol, the footprint and the 3D model of a part side by side, and the frame of each such drawing.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, Context, CursorStyle, Div, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement,
    ScrollEvent, Stateful, Styled, canvas, div, prelude::*, px,
};

use crate::{
    layout::Rect,
    parts::stage::{Drawing, RADIUS, Stage, StageOf},
    widgets::{NOTE, floating, marked, rect},
    workspace::Workspace,
};

const GAP: f32 = 6.;

impl Workspace {
    pub(super) fn part_stage(&self, cx: &mut Context<Self>) -> Div {
        let stage = &self.parts.stage;
        let mut figure = |drawing| self.figure(StageOf::Browser, stage, drawing, self.missing_note(drawing), cx);
        let symbol = figure(Drawing::Symbol);
        let footprint = figure(Drawing::Footprint);
        let model = figure(Drawing::Model);
        let side = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(GAP))
            .child(footprint)
            .child(model);
        let body = div()
            .flex()
            .gap(px(GAP))
            .min_h_0()
            .flex_1()
            .my(px(12.))
            .child(symbol)
            .child(side);
        body.relative().children(self.pin_note())
    }

    /// One of the drawings, with everything the pointer does on it.
    /// `missing` is said at its foot, where there is nothing to draw.
    pub(crate) fn figure(
        &self,
        of: StageOf,
        stage: &Stage,
        drawing: Drawing,
        missing: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let (picture, caption) = match drawing {
            Drawing::Symbol => (stage.symbol.clone().into_any_element(), "Symbol"),
            Drawing::Footprint => (stage.footprint.clone().into_any_element(), "Footprint"),
            Drawing::Model => (stage.model.clone().into_any_element(), "3D model"),
        };
        let caption = div().absolute().left(px(11.)).top(px(8.)).child(caption);
        self.with_pointer((of, drawing), picture, cx)
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .rounded(px(RADIUS))
            .bg(theme.ground)
            .child(caption.text_size(px(12.)).text_color(theme.ink3))
            .children(missing.map(|text| {
                let line = div().absolute().left_0().right_0().bottom(px(10.)).text_center();
                line.text_size(px(12.)).text_color(theme.ink3).child(text)
            }))
            .into_any_element()
    }

    /// A drawing with everything the pointer does on it.
    pub(crate) fn with_pointer(
        &self,
        (of, drawing): (StageOf, Drawing),
        picture: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let area = Rc::new(Cell::new(Rect::default()));
        let seen = area.clone();
        let measure = canvas(move |b, _, _| seen.set(rect(b)), |_, _, _, _| {});
        let [moved, pressed, turned] = [area.clone(), area.clone(), area];
        div()
            .id(("figure", drawing as usize))
            .debug_selector(move || format!("figure {drawing:?}"))
            .cursor(match drawing {
                Drawing::Model => CursorStyle::OpenHand,
                _ => CursorStyle::Arrow,
            })
            .child(measure.absolute().inset_0())
            .child(div().absolute().inset_0().child(picture))
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                this.point_at_part((of, drawing), e.position, moved.get(), cx);
            }))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if !over && of == StageOf::Browser && !this.is_dragging_part(of) {
                    this.light_pins(None, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    this.grab_part((of, drawing), e.position, pressed.get(), cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, _, _, _| this.let_go_of_part(of)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(move |this, _, _, _| this.let_go_of_part(of)),
            )
            .on_scroll(cx.listener(move |this, e: &ScrollEvent, _, cx| {
                this.zoom_part((of, drawing), e, turned.get(), cx);
            }))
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
