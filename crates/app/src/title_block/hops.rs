//! How wires cross, which is one choice for all sheets of a project.

use ecad_edit::schematic::Command;
use ecad_model::WireHops;
use gpui::{AnyElement, Context, IntoElement, ParentElement, div, prelude::*};

use crate::{
    overlays::{MenuLine, OverlayContent},
    widgets::{opens, row_chooser, rows::named},
    workspace::Workspace,
};

const NAMES: [&str; 6] = ["None", "Smallest", "Small", "Medium", "Large", "Largest"];

impl Workspace {
    pub(super) fn hops_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let now = self.drawn_design().schematic.wire_hops;
        let choices = || WireHops::ALL.into_iter().zip(NAMES);
        let name = choices().find(|(hops, _)| *hops == now).map_or("", |(_, name)| name);
        let chooser = row_chooser("wire hops", "Wire hops", name, &self.theme).debug_selector(|| "wire hops".into());
        let chooser = opens(chooser, cx, move |this, at, window, cx| {
            let line = |(hops, name): (WireHops, &'static str)| {
                let choose = move |this: &mut Self, _: &mut gpui::Window, cx: &mut Context<Self>| {
                    drop(this.draft(&Command::WireHops(hops), cx));
                };
                Some(MenuLine::new(name, choose).on(hops == now))
            };
            let list = choices().map(line).collect();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        named(&self.theme, "Wire hops", div().child(chooser)).into_any_element()
    }
}
