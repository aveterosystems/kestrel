//! The row for the layer that tracks, drawings and texts are on.

use ecad_edit::{Command, Item, Setting};
use ecad_model::LayerId;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Role, Styled, div, prelude::*};

use crate::{
    overlays::{MenuLine, OverlayContent},
    widgets::{opens, row_button, row_caret, rows::named, swatch},
    workspace::Workspace,
};

impl Workspace {
    /// The layer that everything selected is on, to choose another. Tracks can only go to copper.
    pub(super) fn layer_row(&self, copper: bool, cx: &mut Context<Self>) -> AnyElement {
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

    /// A row with a layer, or "Mixed", that opens the list of layers to choose from. Only copper with `copper`.
    pub(crate) fn layer_chooser(
        &self,
        id: &'static str,
        layer: Option<LayerId>,
        copper: bool,
        cx: &mut Context<Self>,
        pick: fn(&mut Workspace, LayerId, &mut Context<Workspace>),
    ) -> AnyElement {
        let theme = &self.theme;
        let name = layer.map_or("Mixed", |l| self.design.layer_name(l)).to_owned();
        let button = row_button(id, "Layer", theme)
            .role(Role::ComboBox)
            .debug_selector(move || id.into())
            .children(layer.map(|l| swatch(self.colour_of(l))))
            .child(div().flex_1().min_w_0().truncate().child(name))
            .child(row_caret(theme));
        let opened = opens(button, cx, move |this, at, window, cx| {
            let list = this.layer_lines(copper, layer, pick);
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        named(theme, "Layer", div().child(opened)).into_any_element()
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
