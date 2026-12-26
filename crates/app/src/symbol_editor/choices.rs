//! The lists pins and drawings choose from: KiCad's electrical types and shapes of pins, the four ways a pin can
//! point, and the fills of drawings. Each serves the next pin of the tool, or what is selected.

use ecad_edit::symbol::{Command, Item, Setting};
use ecad_model::{PinDef, PinKind, PinShape, SchFill, SchShape};
use gpui::{Context, Div, ParentElement, Styled, div, px};

use crate::{overlays::MenuLine, routing::choosers::open_list, widgets::chooser, workspace::Workspace};

/// KiCad's electrical types, in the order of its pin dialog.
pub(super) const KINDS: [(PinKind, &str); 12] = [
    (PinKind::Input, "Input"),
    (PinKind::Output, "Output"),
    (PinKind::Bidirectional, "Bidirectional"),
    (PinKind::TriState, "Tri-state"),
    (PinKind::Passive, "Passive"),
    (PinKind::Free, "Free"),
    (PinKind::Unspecified, "Unspecified"),
    (PinKind::PowerIn, "Power input"),
    (PinKind::PowerOut, "Power output"),
    (PinKind::OpenCollector, "Open collector"),
    (PinKind::OpenEmitter, "Open emitter"),
    (PinKind::NoConnect, "Not connected"),
];

pub(super) const SHAPES: [(PinShape, &str); 9] = [
    (PinShape::Line, "Line"),
    (PinShape::Inverted, "Inverted"),
    (PinShape::Clock, "Clock"),
    (PinShape::InvertedClock, "Inverted clock"),
    (PinShape::InputLow, "Input low"),
    (PinShape::ClockLow, "Clock low"),
    (PinShape::OutputLow, "Output low"),
    (PinShape::EdgeClockHigh, "Falling edge clock"),
    (PinShape::NonLogic, "Non-logic"),
];

/// The way a pin runs from its end to the body.
const WAYS: [(f64, &str); 4] = [(0.0, "Right"), (90.0, "Up"), (180.0, "Left"), (270.0, "Down")];

const FILLS: [(SchFill, &str); 3] = [
    (SchFill::None, "None"),
    (SchFill::Outline, "Outline"),
    (SchFill::Background, "Body colour"),
];

pub(super) fn kind_name(kind: PinKind) -> &'static str {
    KINDS.iter().find(|k| k.0 == kind).map_or("Other", |k| k.1)
}

pub(super) fn shape_name(shape: PinShape) -> &'static str {
    SHAPES.iter().find(|s| s.0 == shape).map_or("Other", |s| s.1)
}

pub(super) fn way_name(angle: f64) -> &'static str {
    WAYS.iter()
        .find(|w| w.0 == angle.rem_euclid(360.0))
        .map_or("Turned", |w| w.1)
}

pub(super) fn fill_name(fill: SchFill) -> &'static str {
    FILLS.iter().find(|f| f.0 == fill).map_or("Pattern", |f| f.1)
}

/// The one thing all of a list says, or "Mixed".
pub(super) fn same<T>(all: &[T], name: impl Fn(&T) -> &'static str) -> &'static str {
    let first = all.first().map_or("Mixed", &name);
    if all.iter().all(|t| name(t) == first) {
        first
    } else {
        "Mixed"
    }
}

impl Workspace {
    /// The choices of the pin tool, in short, for the row beside the tools.
    pub(crate) fn symbol_choices_in_short(&self, cx: &mut Context<Self>) -> Option<Div> {
        let editor = self.symbol.open.as_deref()?;
        if self.tool != "sym-pin" {
            return None;
        }
        let theme = &self.theme;
        let short = |id: &'static str, title: &'static str, now: &'static str| {
            chooser(id, title, now, theme)
                .h(px(24.))
                .px(px(7.))
                .text_color(theme.ink)
                .bg(theme.field)
        };
        let kind = short("pin-kind", "Electrical type", kind_name(editor.pin.kind));
        let way = short("pin-way", "Way", way_name(editor.pin.angle));
        let kind = open_list(kind, cx, |this| this.pin_kind_lines(true));
        let way = open_list(way, cx, |this| this.pin_way_lines(true));
        Some(div().flex().flex_none().gap(px(4.)).child(kind).child(way))
    }

    /// The electrical types. `for_tool` chooses that of the next pin, and otherwise that of the selected pins.
    pub(super) fn pin_kind_lines(&self, for_tool: bool) -> Vec<MenuLine> {
        let now = self.chosen_pins(for_tool).first().map(|p| p.kind);
        KINDS
            .map(|(kind, name)| {
                let line = MenuLine::new(name, move |this: &mut Workspace, _, cx| match for_tool {
                    true => this.choose_pin(cx, |pin| pin.kind = kind),
                    false => this.set_on_symbol_selection(Setting::Kind(kind), cx),
                });
                line.on(now == Some(kind))
            })
            .into()
    }

    /// The shapes of the selected pins.
    pub(super) fn pin_shape_lines(&self) -> Vec<MenuLine> {
        let now = self.chosen_pins(false).first().map(|p| p.shape);
        SHAPES
            .map(|(shape, name)| {
                let line = MenuLine::new(name, move |this: &mut Workspace, _, cx| {
                    this.set_on_symbol_selection(Setting::Shape(shape), cx)
                });
                line.on(now == Some(shape))
            })
            .into()
    }

    /// The four ways. `for_tool` chooses that of the next pin, and otherwise that of the selected pins.
    pub(super) fn pin_way_lines(&self, for_tool: bool) -> Vec<MenuLine> {
        let now = self.chosen_pins(for_tool).first().map(|p| p.angle);
        WAYS.map(|(angle, name)| {
            let line = MenuLine::new(name, move |this: &mut Workspace, _, cx| match for_tool {
                true => this.choose_pin(cx, |pin| pin.angle = angle),
                false => this.set_on_symbol_selection(Setting::Orientation(angle), cx),
            });
            line.on(now == Some(angle))
        })
        .into()
    }

    /// The fills of the selected drawings.
    pub(super) fn fill_lines(&self) -> Vec<MenuLine> {
        let now = self
            .symbol
            .open
            .as_deref()
            .and_then(|e| e.selected_shapes().first().map(|s| s.fill));
        FILLS
            .map(|(fill, name)| {
                let line = MenuLine::new(name, move |this: &mut Workspace, _, cx| {
                    this.set_on_symbol_selection(Setting::Fill(fill), cx)
                });
                line.on(now == Some(fill))
            })
            .into()
    }

    /// Gives everything selected that has it a setting, as one step.
    pub(super) fn set_on_symbol_selection(&mut self, to: Setting, cx: &mut Context<Self>) {
        let items = self
            .symbol
            .open
            .as_deref()
            .map(|e| e.selection.clone())
            .unwrap_or_default();
        self.edit_symbol_with(&Command::Set { items, to }, cx);
    }

    /// The selected pins, or with `for_tool` the next pin.
    fn chosen_pins(&self, for_tool: bool) -> Vec<PinDef> {
        let Some(editor) = self.symbol.open.as_deref() else {
            return vec![];
        };
        match for_tool {
            true => vec![editor.new_pin(Default::default())],
            false => editor.selected_pins().into_iter().cloned().collect(),
        }
    }

    fn choose_pin(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut super::PinChoices)) {
        if let Some(editor) = self.symbol.open.as_deref_mut() {
            change(&mut editor.pin);
        }
        cx.notify();
    }
}

impl super::SymbolEditor {
    /// The pins that are selected.
    pub(super) fn selected_pins(&self) -> Vec<&PinDef> {
        let units = &self.history.symbol().units;
        let pin = |item: &Item| match *item {
            Item::Pin(u, k) => units.get(u as usize)?.pins.get(k as usize),
            _ => None,
        };
        self.selection.iter().filter_map(pin).collect()
    }

    /// The drawings that are selected.
    pub(super) fn selected_shapes(&self) -> Vec<&SchShape> {
        let units = &self.history.symbol().units;
        let shape = |item: &Item| match *item {
            Item::Shape(u, k) => units.get(u as usize)?.shapes.get(k as usize),
            _ => None,
        };
        self.selection.iter().filter_map(shape).collect()
    }
}
