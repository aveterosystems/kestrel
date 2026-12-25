//! The footprint editor in the properties panel: the footprint itself with its findings when nothing is selected, and
//! otherwise what can be changed about the selection, kind by kind.

use ecad_check::footprint::Subject;
use ecad_edit::footprint::Item;
use ecad_model::PadKind;
use gpui::{AnyElement, Context, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    footprint_editor::{
        Field,
        pads::{kind_name, shape_name},
    },
    panels::section::list_line,
    workspace::Workspace,
};

impl Workspace {
    /// What the properties panel holds while the footprint editor is in front.
    pub(crate) fn footprint_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(editor) = self.footprint.open.as_deref() else {
            return vec![];
        };
        let selection = editor.selection.clone();
        if selection.is_empty() {
            return self.whole_footprint_properties(window, cx);
        }
        let (pads, others) = selection.iter().partition::<Vec<_>, _>(|i| matches!(i, Item::Pad(_)));
        let shapes = others.iter().filter(|i| matches!(i, Item::Shape(_))).count();
        let texts = others.len() - shapes;
        let buttons = vec![
            self.command_button("rotate", "Rotate", cx),
            self.command_button("duplicate", "Duplicate", cx),
            self.command_button("delete", "Delete", cx),
        ];
        let mut out = vec![self.heading(self.selection_title(&selection), "", buttons)];
        out.push(self.place_section(&selection, window, cx));
        if !pads.is_empty() && others.is_empty() {
            out.push(self.pad_section(pads.len(), window, cx));
            out.extend(self.rows_section(window, cx));
        }
        if pads.is_empty() {
            out.push(self.drawing_section(shapes, texts, window, cx));
        }
        out
    }

    /// The footprint itself: its name and description, and what is wrong with it.
    fn whole_footprint_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(editor) = self.footprint.open.as_deref() else {
            return vec![];
        };
        let state = if editor.has_changes() { "Edited" } else { "Saved" };
        let about = match &editor.file {
            None => "Not saved yet".to_owned(),
            // The file is named after the footprint, so its name says nothing more unless they differ.
            Some(file) if file.file_stem().is_some_and(|stem| *stem == *editor.name()) => state.to_owned(),
            Some(file) => format!("{} · {state}", file.file_name().unwrap_or_default().to_string_lossy()),
        };
        let buttons = vec![
            self.command_button("save", "Save", cx),
            self.command_button("saveas", "Save as", cx),
            self.command_button("fp-close", "Close", cx),
        ];
        let name = editor.name();
        let mut out = vec![self.heading(name, about, buttons)];
        let boxes = vec![
            self.footprint_boxes(&[Field::Name], window, cx).into_any_element(),
            self.footprint_boxes(&[Field::Description], window, cx)
                .into_any_element(),
        ];
        out.push(self.section("Footprint", "", boxes, window, cx));
        out.push(self.findings_section(window, cx));
        out
    }

    /// What the checks found, each line selecting what it is about.
    fn findings_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = self.footprint.open.as_deref() else {
            return div().into_any_element();
        };
        let fresh = editor.checked == Some(editor.history.version());
        let row = self.row_height();
        let lines = editor
            .findings
            .iter()
            .enumerate()
            .filter(|_| fresh)
            .map(|(n, finding)| {
                let items: Vec<Item> = finding
                    .subjects
                    .iter()
                    .map(|subject| match subject {
                        Subject::Pad(k) => Item::Pad(*k as u32),
                        Subject::Shape(k) => Item::Shape(*k as u32),
                    })
                    .collect();
                list_line(("finding", n), finding.text.clone(), "", false, row, &self.theme).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if let Some(editor) = this.footprint.open.as_deref_mut() {
                            editor.selection = items.clone();
                        }
                        cx.notify();
                    },
                ))
            });
        let lines: Vec<_> = lines.collect();
        let note = match (fresh, lines.len()) {
            (false, _) => "Checking…".to_owned(),
            (true, 0) => "None".to_owned(),
            (true, n) => n.to_string(),
        };
        let body = match lines.is_empty() {
            true => vec![
                div()
                    .text_color(self.theme.ink3)
                    .child(if fresh { "Nothing found." } else { "" })
                    .into_any_element(),
            ],
            false => vec![Self::wide_rows(lines)],
        };
        self.section("Checks", note, body, window, cx)
    }

    fn selection_title(&self, selection: &[Item]) -> String {
        let Some(editor) = self.footprint.open.as_deref() else {
            return String::new();
        };
        let f = editor.history.footprint();
        match selection {
            [Item::Pad(n)] => match f.pads.get(*n as usize) {
                Some(pad) if !pad.number.is_empty() => format!("Pad {}", pad.number),
                _ => "Pad".to_owned(),
            },
            [Item::Shape(n)] => f
                .shapes
                .get(*n as usize)
                .map_or("", |s| shape_kind_name(&s.kind))
                .to_owned(),
            [Item::Text(_)] => "Text".to_owned(),
            [Item::Property(n)] => f
                .properties
                .get(*n as usize)
                .map_or("Field".to_owned(), |p| p.name.to_string()),
            _ => format!("{} selected", selection.len()),
        }
    }

    /// Where the selection is.
    fn place_section(&mut self, selection: &[Item], window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let turns = selection.iter().all(|i| !matches!(i, Item::Shape(_)));
        let mut body = vec![
            self.footprint_boxes(&[Field::X, Field::Y], window, cx)
                .into_any_element(),
        ];
        if turns {
            body.push(self.footprint_boxes(&[Field::Angle], window, cx).into_any_element());
        }
        self.section("Place", "", body, window, cx)
    }

    /// The kind, shape, number, size and hole of the selected pads.
    fn pad_section(&mut self, count: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let pads = self
            .footprint
            .open
            .as_deref()
            .map(|e| e.selected_pads())
            .unwrap_or_default();
        let same = |name: fn(&ecad_model::Pad) -> &'static str| {
            let first = pads.first().map(name).unwrap_or("Mixed");
            if pads.iter().all(|p| name(p) == first) {
                first
            } else {
                "Mixed"
            }
        };
        let kind = same(|p| kind_name(p.kind));
        let shape = same(|p| shape_name(&p.shape));
        // A row each, as "Rounded rectangle" does not fit in half the panel.
        let kind = self.choice_box("pad-kind-of", "Kind", kind, cx, |this| this.pad_kind_lines(false));
        let shape = self.choice_box("pad-shape-of", "Shape", shape, cx, |this| this.pad_shape_lines());
        let mut body = vec![kind.mb(px(6.)).into_any_element(), shape.mb(px(6.)).into_any_element()];
        if count == 1 {
            body.push(self.footprint_boxes(&[Field::Number], window, cx).into_any_element());
        }
        body.push(
            self.footprint_boxes(&[Field::PadWidth, Field::PadHeight], window, cx)
                .into_any_element(),
        );
        if pads
            .iter()
            .all(|p| matches!(p.kind, PadKind::Through | PadKind::Unplated))
        {
            body.push(self.footprint_boxes(&[Field::Drill], window, cx).into_any_element());
        }
        self.section("Pad", "", body, window, cx)
    }

    /// The layer, width and words of the selected drawings and texts.
    fn drawing_section(
        &mut self,
        shapes: usize,
        texts: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let layer = self.footprint.open.as_deref().and_then(|e| e.selected_layer());
        let name = layer.map_or_else(|| "Mixed".to_owned(), |l| self.footprint_layer_name(l));
        let chooser = self.choice_box("drawn-layer", "Layer", name, cx, |this| {
            this.footprint_layer_lines(false)
        });
        let mut body = vec![div().mb(px(6.)).flex().child(chooser).into_any_element()];
        if shapes > 0 && texts == 0 {
            body.push(self.footprint_boxes(&[Field::Width], window, cx).into_any_element());
        }
        if texts > 0 && shapes == 0 {
            body.push(self.footprint_boxes(&[Field::Text], window, cx).into_any_element());
            body.push(self.footprint_boxes(&[Field::TextSize], window, cx).into_any_element());
        }
        self.section("Drawing", "", body, window, cx)
    }
}

pub(super) fn shape_kind_name(kind: &ecad_model::ShapeKind) -> &'static str {
    use ecad_model::ShapeKind;
    match kind {
        ShapeKind::Line { .. } => "Line",
        ShapeKind::Arc(_) => "Arc",
        ShapeKind::Circle { .. } => "Circle",
        ShapeKind::Rect { .. } => "Rectangle",
        ShapeKind::Polygon(_) => "Polygon",
        ShapeKind::Bezier(_) => "Curve",
    }
}

impl Workspace {
    /// The strip under the footprint: how much it holds, as the board's strip has its layers.
    pub(crate) fn footprint_strip(&self, rect: crate::layout::Rect) -> AnyElement {
        let Some(editor) = self.footprint.open.as_deref() else {
            return div().into_any_element();
        };
        let f = editor.history.footprint();
        let count = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
        let words = format!(
            "{} · {} · {}",
            count(f.pads.len(), "pad"),
            count(f.shapes.len(), "drawing"),
            count(f.texts.len(), "text")
        );
        self.strip("footprint-strip", "Footprint", rect)
            .px(px(12.))
            .text_color(self.theme.ink3)
            .child(words)
            .into_any_element()
    }
}
