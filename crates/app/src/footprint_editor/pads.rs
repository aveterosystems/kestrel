//! The lists pads, drawings and the tools choose from: the kind and shape of pads and the layer to draw on, and the
//! section that makes rows of pads and numbers them.

use ecad_edit::footprint::{Command, Item, Order, PadSetting, Setting};
use ecad_model::{LayerId, LayerKind, PadKind, PadShape, Point};
use gpui::{AnyElement, Context, Div, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use crate::{
    footprint_editor::Field,
    overlays::MenuLine,
    routing::choosers::open_list,
    widgets::{button, chooser},
    workspace::Workspace,
};

const KINDS: [(PadKind, &str); 4] = [
    (PadKind::Smd, "SMD"),
    (PadKind::Through, "Through hole"),
    (PadKind::Unplated, "NPTH"),
    (PadKind::Edge, "Edge connector"),
];

/// The name of a kind of pad.
pub(super) fn kind_name(kind: PadKind) -> &'static str {
    KINDS.iter().find(|k| k.0 == kind).map_or("Other", |k| k.1)
}

/// The name of the shape of a pad.
pub(super) fn shape_name(shape: &PadShape) -> &'static str {
    match shape {
        PadShape::Circle => "Round",
        PadShape::Rect => "Rectangle",
        PadShape::Oval => "Oval",
        PadShape::RoundRect { .. } => "Rounded rectangle",
        PadShape::Trapezoid { .. } => "Trapezoid",
        PadShape::Chamfered { .. } => "Chamfered",
        PadShape::Custom { .. } => "Custom",
    }
}

impl Workspace {
    /// The choices of the tool in hand, in short, for the row beside the tools.
    pub(crate) fn footprint_choices_in_short(&self, cx: &mut Context<Self>) -> Option<Div> {
        let editor = self.footprint.open.as_deref()?;
        let theme = &self.theme;
        let short = |id: &'static str, title: &'static str, now: String| {
            chooser(id, title, now, theme)
                .h(px(24.))
                .px(px(7.))
                .text_color(theme.ink)
                .bg(theme.field)
        };
        let choice = match self.tool {
            "fp-pad" => {
                let now = kind_name(editor.pad_kind).to_owned();
                open_list(short("pad-kind", "Kind of pad", now), cx, |this| {
                    this.pad_kind_lines(true)
                })
            }
            "fp-line" | "fp-arc" | "fp-circle" | "fp-rect" | "fp-poly" | "fp-text" => {
                let now = self.footprint_layer_name(editor.layer);
                open_list(short("draw-layer", "Layer", now), cx, |this| {
                    this.footprint_layer_lines(true)
                })
            }
            _ => return None,
        };
        Some(div().flex().flex_none().gap(px(4.)).child(choice))
    }

    /// The kinds of pad. `for_tool` chooses the kind of the next pad, and otherwise that of the selected pads.
    pub(super) fn pad_kind_lines(&self, for_tool: bool) -> Vec<MenuLine> {
        let now = self.footprint.open.as_deref().map(|e| match for_tool {
            true => Some(e.pad_kind),
            false => e.selected_pads().first().map(|pad| pad.kind),
        });
        let line = |(kind, name): (PadKind, &'static str)| {
            MenuLine::new(name, move |this: &mut Workspace, _, cx| match for_tool {
                true => {
                    if let Some(editor) = this.footprint.open.as_deref_mut() {
                        editor.pad_kind = kind;
                    }
                    cx.notify();
                }
                false => this.set_on_selection(Setting::Pad(PadSetting::Kind(kind)), cx),
            })
            .on(now.flatten() == Some(kind))
        };
        KINDS.map(line).into()
    }

    /// The shapes a pad can be given here. Custom pads keep their shape.
    pub(super) fn pad_shape_lines(&self) -> Vec<MenuLine> {
        let pads = self
            .footprint
            .open
            .as_deref()
            .map(|e| e.selected_pads())
            .unwrap_or_default();
        let now = pads.first().map(|pad| shape_name(&pad.shape));
        let height = pads.first().map_or(0, |pad| pad.size.1);
        let shapes = [
            PadShape::Circle,
            PadShape::Rect,
            PadShape::RoundRect { ratio: 0.25 },
            PadShape::Oval,
            PadShape::Trapezoid {
                delta: Point::new(0, height / 4),
            },
        ];
        let line = |shape: PadShape| {
            let name = shape_name(&shape);
            MenuLine::new(name, move |this: &mut Workspace, _, cx| {
                this.set_on_selection(Setting::Pad(PadSetting::Shape(shape.clone())), cx);
            })
            .on(now == Some(name))
        };
        shapes.into_iter().map(line).collect()
    }

    /// The layers drawings and texts can be on. `for_tool` chooses the layer of the next drawing.
    pub(super) fn footprint_layer_lines(&self, for_tool: bool) -> Vec<MenuLine> {
        let Some(editor) = self.footprint.open.as_deref() else {
            return vec![];
        };
        let now = if for_tool {
            Some(editor.layer)
        } else {
            editor.selected_layer()
        };
        let layers = editor.history.layers().iter().zip(0..);
        let drawable = layers.filter(|(l, _)| !matches!(l.kind, LayerKind::Margin | LayerKind::Edge));
        let line = |(layer, n): (&ecad_model::Layer, u8)| {
            let id = LayerId(n);
            MenuLine::new(
                SharedString::from(layer.name.to_string()),
                move |this: &mut Workspace, _, cx| match for_tool {
                    true => {
                        if let Some(editor) = this.footprint.open.as_deref_mut() {
                            editor.layer = id;
                        }
                        cx.notify();
                    }
                    false => this.set_on_selection(Setting::Layer(id), cx),
                },
            )
            .on(now == Some(id))
        };
        drawable.map(line).collect()
    }

    pub(super) fn footprint_layer_name(&self, layer: LayerId) -> String {
        let editor = self.footprint.open.as_deref();
        let layers = editor.map(|e| e.history.layers().clone()).unwrap_or_default();
        layers
            .get(layer.0 as usize)
            .map_or_else(|| "Mixed".to_owned(), |l| l.name.to_string())
    }

    /// Makes rows of copies of the one pad selected, and numbers pads anew.
    pub(super) fn rows_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.footprint.open.as_deref()?;
        let pads: Vec<Item> = editor
            .selection
            .iter()
            .copied()
            .filter(|i| matches!(i, Item::Pad(_)))
            .collect();
        if pads.is_empty() {
            return None;
        }
        let theme = self.theme.clone();
        let mut body = vec![];
        if let [pad] = pads[..] {
            body.push(
                self.footprint_boxes(&[Field::Columns, Field::Rows], window, cx)
                    .into_any_element(),
            );
            body.push(
                self.footprint_boxes(&[Field::PitchX, Field::PitchY], window, cx)
                    .into_any_element(),
            );
            let make = button("make-rows", "Make rows", &theme).on_click(cx.listener(move |this, _, _, cx| {
                let Some(rows) = this.footprint.open.as_deref().map(|e| e.rows.clone()) else {
                    return;
                };
                let (columns, rows, pitch) = (rows.columns, rows.rows, rows.pitch);
                this.edit_footprint_with(
                    &Command::Array {
                        pad,
                        columns,
                        rows,
                        pitch,
                    },
                    cx,
                );
            }));
            body.push(div().mb(px(10.)).flex().child(make).into_any_element());
        }
        body.push(
            self.footprint_boxes(&[Field::FirstNumber], window, cx)
                .into_any_element(),
        );
        let renumber = |id: &'static str, name: &'static str, order: Order, pads: Vec<Item>| {
            button(id, name, &theme).on_click(cx.listener(move |this, _, _, cx| {
                let Some(first) = this.footprint.open.as_deref().map(|e| e.rows.first.clone()) else {
                    return;
                };
                let items = pads.clone();
                this.edit_footprint_with(&Command::Renumber { items, first, order }, cx);
            }))
        };
        let buttons = div()
            .flex()
            .gap(px(5.))
            .child(renumber("number-rows", "Number in rows", Order::Rows, pads.clone()))
            .child(renumber("number-around", "Number around", Order::Around, pads));
        body.push(buttons.into_any_element());
        Some(self.section("Rows of pads", "", body, window, cx))
    }

    /// Gives everything selected a setting, saying why when it cannot be.
    pub(super) fn set_on_selection(&mut self, to: Setting, cx: &mut Context<Self>) {
        let Some(items) = self.footprint.open.as_deref().map(|e| e.selection.clone()) else {
            return;
        };
        self.edit_footprint_with(&Command::Set { items, to }, cx);
    }
}

impl super::FootprintEditor {
    /// The pads that are selected.
    pub(super) fn selected_pads(&self) -> Vec<ecad_model::Pad> {
        let pads = &self.history.footprint().pads;
        let numbers = self.selection.iter().filter_map(|item| match item {
            Item::Pad(n) => pads.get(*n as usize).cloned(),
            _ => None,
        });
        numbers.collect()
    }

    /// The layer everything selected is on, if that is one.
    pub(super) fn selected_layer(&self) -> Option<LayerId> {
        let f = self.history.footprint();
        let mut layers = self.selection.iter().map(|item| match item {
            Item::Shape(n) => f.shapes.get(*n as usize).map(|s| s.layer),
            Item::Text(n) => f.texts.get(*n as usize).map(|t| t.layer),
            Item::Property(n) => Some(f.properties.get(*n as usize)?.text.as_ref()?.layer),
            Item::Pad(_) => None,
        });
        let first = layers.next()??;
        layers.all(|l| l == Some(first)).then_some(first)
    }
}
