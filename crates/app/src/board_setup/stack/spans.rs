//! The table of via spans: which layers vias may run between, and what that takes to drill.

use ecad_edit::{StackEdit, spans_in_use};
use ecad_model::{Board, Nm, ViaKind, ViaSpan};
use gpui::{AnyElement, Context, Hsla, IntoElement, ParentElement, Role, Styled, div, prelude::*, px};

use super::{layers::TITLES, section::ROW};
use crate::{
    design::project_file,
    widgets::{button, rows::cells, swatch, tick},
    workspace::Workspace,
};

const COLUMNS: [(&str, f32); 5] = [("Span", 0.), ("Kind", 96.), ("Depth", -96.), ("Vias", -72.), ("", -92.)];

/// How deep a microvia may be: IPC-T-50, from the copper it starts on to that it ends on.
const MICROVIA: Nm = 250_000;

impl Workspace {
    /// Those that vias may have, or those that they have where nobody has said.
    pub(super) fn spans(&self) -> Vec<ViaSpan> {
        let board = &self.design.board;
        if board.spans.is_empty() {
            spans_in_use(board)
        } else {
            board.spans.to_vec()
        }
    }

    pub(super) fn spans_table(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let spans = self.spans();
        let is_deep = spans.iter().any(|span| is_too_deep(&self.design.board, *span));
        let rows: Vec<_> = (0..).zip(spans).map(|(i, span)| self.span_row(i, span, cx)).collect();
        let titles = COLUMNS.map(|(name, wide)| (wide, div().child(name).into_any_element()));
        let deep = "A microvia is at most 0.25 mm deep, from the copper it starts on to that it ends on.";
        let note = |text: String, ink: Hsla| div().px(px(9.)).pt(px(10.)).max_w(px(620.)).text_color(ink).child(text);
        let has_choice = self.design.facts.copper.len() > 2;
        div()
            .id("spans")
            .role(Role::Grid)
            .aria_label("Via spans")
            .flex_1()
            .min_w_0()
            .child(cells(titles.into()).h(px(TITLES)).px(px(9.)).text_color(theme.ink3))
            .children(rows)
            .children(has_choice.then(|| self.new_span(cx)))
            .children(is_deep.then(|| note(deep.into(), theme.warn)))
            .child(note(self.where_kept(), theme.ink3))
            .into_any_element()
    }

    fn where_kept(&self) -> String {
        let file = self.design.file.as_ref().map(|file| project_file::beside(&file.path));
        let name = file.as_ref().and_then(|file| file.file_name());
        let place = name.map_or(String::new(), |name| {
            format!(" They are kept in {} beside the board.", name.to_string_lossy())
        });
        format!("KiCad has no list of via spans and does not check them.{place}")
    }

    fn span_row(&self, i: usize, span: ViaSpan, cx: &mut Context<Self>) -> AnyElement {
        let (theme, board) = (&self.theme, &self.design.board);
        let kind = board.kind_of_span(span);
        let is_chosen = self.stack_page.span == Some(span);
        let count = board.vias.iter().filter(|via| ViaSpan::of(via) == span).count();
        let depth = self.unit().full(board.depth_of(span) as f64, 3);
        let depth = div()
            .when(is_too_deep(board, span), |s| s.text_color(theme.warn))
            .child(depth);
        let name = div()
            .flex()
            .items_center()
            .gap(px(7.))
            .child(swatch(self.ink_of_span(kind)))
            .child(div().min_w_0().truncate().child(self.name_of_span(span)));
        let can_go = !board.spans.is_empty() && kind != ViaKind::Through;
        let remove = can_go.then(|| {
            let about = format!("Remove {}", self.name_of_span(span));
            button(("remove span", i), "Remove", theme)
                .aria_label(about)
                .debug_selector(|| format!("remove span {i}"))
                .h(px(23.))
                .on_click(cx.listener(move |this, _, _, cx| this.change_stack(StackEdit::RemoveSpan(span), cx)))
        });
        let row = [
            name.into_any_element(),
            div().child(name_of_kind(kind)).into_any_element(),
            depth.into_any_element(),
            div().text_color(theme.ink3).child(count.to_string()).into_any_element(),
            div().flex().justify_end().children(remove).into_any_element(),
        ];
        cells(COLUMNS.iter().map(|c| c.1).zip(row).collect())
            .id(("span", i))
            .debug_selector(|| format!("span {i}"))
            .role(Role::Row)
            .h(px(ROW))
            .px(px(9.))
            .rounded(px(8.))
            .when(is_chosen, |s| s.bg(theme.pick))
            .capture_any_mouse_down(cx.listener(move |this, _, _, cx| {
                this.stack_page.span = Some(span);
                cx.notify();
            }))
            .into_any_element()
    }

    pub(super) fn limit_tick(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let is_on = !self.design.board.spans.is_empty();
        tick("only spans", "Only these spans", is_on, &self.theme)
            .debug_selector(|| "only spans".into())
            .on_click(cx.listener(move |this, _, _, cx| this.change_stack(StackEdit::LimitVias(!is_on), cx)))
    }

    /// What the list means for vias, and whether that is a warning.
    pub(super) fn say_of_spans(&self) -> (String, bool) {
        let board = &self.design.board;
        if board.spans.is_empty() {
            let words = "Vias may run between any layers. Add a span to keep them to a list.";
            return (words.into(), false);
        }
        match board.vias.iter().filter(|via| !board.has_span_for(via)).count() {
            0 => ("New vias keep to these spans.".into(), false),
            1 => ("1 via runs between other layers. The checks find it.".into(), true),
            many => (
                format!("{many} vias run between other layers. The checks find them."),
                true,
            ),
        }
    }

    pub(super) fn name_of_span(&self, span: ViaSpan) -> String {
        let name = |layer| self.design.layer_name(layer);
        format!("{} to {}", name(span.layers.0), name(span.layers.1))
    }

    pub(super) fn ink_of_span(&self, kind: ViaKind) -> Hsla {
        match kind {
            ViaKind::Through => self.theme.ink3,
            ViaKind::Blind => self.theme.warn,
            ViaKind::Buried => self.theme.ok,
            ViaKind::Micro => self.theme.link,
        }
    }
}

pub(super) fn name_of_kind(kind: ViaKind) -> &'static str {
    match kind {
        ViaKind::Through => "Through",
        ViaKind::Blind => "Blind",
        ViaKind::Buried => "Buried",
        ViaKind::Micro => "Microvia",
    }
}

pub(super) fn is_too_deep(board: &Board, span: ViaSpan) -> bool {
    span.is_micro && board.depth_of(span) > MICROVIA
}
