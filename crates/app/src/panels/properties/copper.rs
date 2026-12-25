//! The boxes for the width, layer and size of tracks, vias and drawings.

use ecad_edit::{Command, Item, Setting};
use ecad_model::LayerId;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    editing::boxes::Figure,
    overlays::{MenuLine, OverlayContent},
    widgets::{chooser, opens, swatch},
    workspace::Workspace,
};

impl Workspace {
    /// The width of what is selected, and the layer it is on. Tracks can only go to copper.
    pub(super) fn width_and_layer(&mut self, copper: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let width = self.figure_boxes(&[Figure::Width], window, cx);
        div()
            .flex()
            .gap(px(6.))
            .mb(px(6.))
            .child(width.flex_1().min_w_0())
            .child(self.layer_box(copper, cx).flex_1().min_w_0())
            .into_any_element()
    }

    /// The layer that everything selected is on, to choose another.
    pub(super) fn layer_box(&self, copper: bool, cx: &mut Context<Self>) -> Div {
        let mut layers = self.selection.things().into_iter().filter_map(|i| self.layer_of(i));
        let first = layers.next();
        let layer = first.filter(|first| layers.all(|l| l == *first));
        self.layer_chooser("onlayer", layer, copper, cx, |this, layer, cx| {
            let items = this.selection.things();
            this.edit(
                &Command::Set {
                    items,
                    to: Setting::Layer(layer),
                },
                cx,
            );
        })
    }

    /// A button with a layer, or "Mixed", that opens the list of layers to choose from. Only copper with `copper`.
    pub(crate) fn layer_chooser(
        &self,
        id: &'static str,
        layer: Option<LayerId>,
        copper: bool,
        cx: &mut Context<Self>,
        pick: fn(&mut Workspace, LayerId, &mut Context<Workspace>),
    ) -> Div {
        let theme = &self.theme;
        let name = layer.map_or("Mixed", |l| self.design.layer_name(l)).to_owned();
        let button = chooser(id, "Layer", name, theme)
            .w_full()
            .h(px(27.))
            .px(px(9.))
            .rounded(px(7.))
            .border_1()
            .border_color(theme.line)
            .bg(theme.field)
            .when(layer.is_some(), |s| s.pl(px(24.)))
            .children(layer.map(|l| div().absolute().left(px(9.)).child(swatch(self.colour_of(l)))));
        div()
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.ink3)
                    .mb(px(1.))
                    .child("Layer"),
            )
            .child(opens(button, cx, move |this, at, window, cx| {
                let list = this.layer_lines(copper, layer, pick);
                this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
            }))
    }

    fn layer_lines(
        &self,
        copper: bool,
        on: Option<LayerId>,
        pick: fn(&mut Workspace, LayerId, &mut Context<Workspace>),
    ) -> Vec<Option<MenuLine>> {
        let design = &self.design;
        let all = (0..design.board.layers.len().min(128)).map(|n| LayerId(n as u8));
        let list: Vec<LayerId> = if copper {
            design.facts.copper.clone()
        } else {
            all.collect()
        };
        let line = |layer: LayerId| {
            let name = design.layer_name(layer).to_owned();
            let line = MenuLine::new(name, move |this, _, cx| pick(this, layer, cx));
            Some(line.on(on == Some(layer)))
        };
        list.into_iter().map(line).collect()
    }

    /// The layer something is on. A part has sides instead, and an area may be on several.
    pub(super) fn layer_of(&self, item: Item) -> Option<LayerId> {
        let board = &self.design.board;
        match item {
            Item::Track(n) => board.tracks.get(n as usize).map(|t| t.layer),
            Item::Shape(n) => board.shapes.get(n as usize).map(|s| s.layer),
            Item::Text(n) => board.texts.get(n as usize).map(|t| t.layer),
            Item::Zone(n) => {
                let mut layers = board.zones.get(n as usize)?.layers.iter();
                layers.next().filter(|_| layers.next().is_none())
            }
            Item::Via(_) | Item::Footprint(_) | Item::Property(..) => None,
        }
    }
}
