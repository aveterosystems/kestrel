//! The switches for the layers an area is on, and for what a rule area keeps out: of the area that is selected, and of
//! the one that is drawn next.

use ecad_edit::{AreaSetting, Command, Setting};
use ecad_model::{Keepout, LayerSet};
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Styled, div, prelude::*};

use crate::{widgets::tick, workspace::Workspace};

/// Where a switch is kept in what a rule area forbids.
type Field = fn(&mut Keepout) -> &mut bool;

/// What a rule area can keep out, with its name and where it is kept.
const FORBIDDEN: [(&str, Field); 5] = [
    ("Tracks", |k| &mut k.tracks),
    ("Vias", |k| &mut k.vias),
    ("Pads", |k| &mut k.pads),
    ("Copper areas", |k| &mut k.copper),
    ("Parts", |k| &mut k.footprints),
];

impl Workspace {
    /// A switch for each copper layer. The last one that is on stays on, as an area has to be somewhere.
    pub(crate) fn layer_switches(
        &self,
        on: LayerSet,
        choose: fn(&mut Self, LayerSet, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let switches = self.design.facts.copper.iter().map(|&layer| {
            let name = self.design.layer_name(layer).to_owned();
            let (is_on, id) = (on.contains(layer), format!("area-on-{name}"));
            tick(name.clone(), name, is_on, &self.theme)
                .debug_selector(move || id)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let others = on.iter().filter(|other| *other != layer);
                    let to: LayerSet = others.chain((!is_on).then_some(layer)).collect();
                    match to.iter().next() {
                        Some(_) => choose(this, to, cx),
                        None => this.flash("An area has to be on a layer.", cx),
                    }
                }))
        });
        div().flex().flex_col().children(switches).into_any_element()
    }

    /// A switch for each thing a rule area can keep out.
    pub(crate) fn forbidden_switches(
        &self,
        keepout: Keepout,
        choose: fn(&mut Self, Keepout, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let switches = FORBIDDEN.map(|(name, field)| {
            let mut flipped = keepout;
            let on = *field(&mut flipped);
            *field(&mut flipped) = !on;
            tick(name, name, on, &self.theme)
                .debug_selector(move || format!("keeps-out-{name}"))
                .on_click(cx.listener(move |this, _, _, cx| choose(this, flipped, cx)))
        });
        div().flex().flex_col().children(switches).into_any_element()
    }

    /// Changes the areas that are selected.
    pub(super) fn set_areas(&mut self, to: AreaSetting, cx: &mut Context<Self>) {
        let items = self.selection.things();
        let to = Setting::Area(to);
        self.edit(&Command::Set { items, to }, cx);
    }
}
