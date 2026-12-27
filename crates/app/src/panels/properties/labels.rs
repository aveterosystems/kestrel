//! What labels, the pins of child sheets and texts say, and which kind of label they are.

use ecad_edit::schematic::{Command, Setting, SheetItem};
use ecad_model::{LabelKind, PortShape};
use ecad_nets::Item;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::{
    drafting::Word,
    widgets::{Seg, choice, rows::named, seg},
    workspace::Workspace,
};

const SHAPES: [(PortShape, &str); 5] = [
    (PortShape::Input, "In"),
    (PortShape::Output, "Out"),
    (PortShape::Bidirectional, "Both"),
    (PortShape::TriState, "3-state"),
    (PortShape::Passive, "Passive"),
];

impl Workspace {
    /// The section for labels and pins of child sheets.
    pub(super) fn label_section(
        &mut self,
        labels: Vec<SheetItem>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let body = self.word_row(Word::Text, window, cx);
        let mut rows = vec![named(&self.theme, "Name", body).into_any_element()];
        let kinds: Vec<LabelKind> = labels.iter().filter_map(|item| self.kind_of(*item)).collect();
        let is_pin = labels.iter().any(|item| matches!(item.item, Item::SheetPin(..)));
        if !is_pin && kinds.iter().all(|kind| *kind != LabelKind::Directive) {
            rows.push(self.reach_choice(&labels, &kinds, cx));
        }
        if let Some(shapes) = kinds.iter().map(|kind| shape_of(*kind)).collect::<Option<Vec<_>>>() {
            rows.push(self.shape_choice(&labels, &kinds, &shapes, cx));
        }
        rows.extend(self.letter_rows(window, cx));
        self.section("Label", "", rows, window, cx)
    }

    pub(crate) fn text_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let body = self.word_row(Word::Text, window, cx);
        let mut rows = vec![named(&self.theme, "Text", body).into_any_element()];
        rows.extend(self.letter_rows(window, cx));
        self.section("Text", "", rows, window, cx)
    }

    fn kind_of(&self, item: SheetItem) -> Option<LabelKind> {
        let sheet = self.design.schematic.sheets.get(item.sheet as usize)?;
        match item.item {
            Item::Label(n) => Some(sheet.labels.get(n as usize)?.kind),
            Item::SheetPin(n, k) => Some(sheet.children.get(n as usize)?.pins.get(k as usize)?.kind),
            _ => None,
        }
    }

    /// How far a label reaches: its sheet, everywhere, or the sheet above.
    fn reach_choice(&self, labels: &[SheetItem], kinds: &[LabelKind], cx: &mut Context<Self>) -> AnyElement {
        let reach = |kind: &LabelKind| match kind {
            LabelKind::Global(_) => 1,
            LabelKind::Hierarchical(_) => 2,
            _ => 0,
        };
        let first = kinds.first().map(reach);
        let on = first.filter(|first| kinds.iter().all(|kind| reach(kind) == *first));
        let shape = kinds
            .iter()
            .find_map(|kind| shape_of(*kind))
            .unwrap_or(PortShape::Bidirectional);
        let to = [
            LabelKind::Local,
            LabelKind::Global(shape),
            LabelKind::Hierarchical(shape),
        ];
        let list = ["This sheet", "Global", "Sheet above"].map(choice).into();
        self.kind_choice("reach", list, on, labels.to_vec(), to.to_vec(), cx)
    }

    fn shape_choice(
        &self,
        labels: &[SheetItem],
        kinds: &[LabelKind],
        shapes: &[PortShape],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = SHAPES
            .iter()
            .position(|(shape, _)| shapes.iter().all(|other| other == shape));
        let is_global = matches!(kinds[0], LabelKind::Global(_));
        let kind = |(shape, _): (PortShape, &str)| {
            if is_global {
                LabelKind::Global(shape)
            } else {
                LabelKind::Hierarchical(shape)
            }
        };
        let list = SHAPES.map(|(_, name)| choice(name)).into();
        self.kind_choice("shape", list, on, labels.to_vec(), SHAPES.map(kind).into(), cx)
    }

    /// A row of kinds, of which the chosen labels become the one that is clicked.
    fn kind_choice(
        &self,
        id: &'static str,
        list: Vec<crate::widgets::Choice>,
        on: Option<usize>,
        items: Vec<SheetItem>,
        to: Vec<LabelKind>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let row = seg(id, Seg::Wide, list, on, &self.theme, cx, move |this, n, _, cx| {
            let command = Command::Set {
                items: items.clone(),
                to: Setting::Label(to[n]),
            };
            drop(this.draft(&command, cx));
        });
        div().mt(px(4.)).child(row).into_any_element()
    }
}

/// The outline of a label that has one.
fn shape_of(kind: LabelKind) -> Option<PortShape> {
    match kind {
        LabelKind::Global(shape) | LabelKind::Hierarchical(shape) => Some(shape),
        LabelKind::Local | LabelKind::Directive => None,
    }
}
