//! The class and the colour of nets, in their properties.

use std::sync::Arc;

use ecad_model::NetId;
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use super::Coloured;
use crate::{
    drawings::net_colours::NetColourMode,
    overlays::OverlayContent,
    widgets::{
        opens, row_chooser,
        rows::{INSET, NAME, named},
    },
    workspace::Workspace,
};

impl Workspace {
    /// The class of one net or of several, and the colour they are shown in. `None` for no net at all.
    pub(crate) fn class_and_colour(
        &mut self,
        nets: &[NetId],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let all = &self.design.board.nets;
        let name = |net: &NetId| Some((*net, all.get(net.0 as usize)?.name.clone()));
        let known = nets.iter().filter(|net| **net != NetId::NONE).filter_map(name);
        let (nets, names): (Vec<NetId>, Vec<Arc<str>>) = known.unzip();
        if names.is_empty() {
            return None;
        }
        let mut body = vec![self.class_row(&nets, &names, cx)];
        if let [net] = &names[..] {
            body.extend(self.what_else_puts(net).map(|note| self.beneath_row(note)));
        }
        let (row, has_colour) = self.net_colour_row(&nets, &names, cx);
        body.push(row);
        let choices = self.colour_choices(&Coloured::Nets(names), cx);
        body.extend(choices.map(|choices| choices.my(px(4.)).into_any_element()));
        if has_colour && self.settings.net_colours == NetColourMode::Off {
            let key = self.keys.text("netcolours");
            body.push(self.beneath_row(format!("Net colours are off. {key} shows them.")));
        }
        if let Some(row) = self.net_ratsnest_row(&nets, cx) {
            body.push(row);
            if !self.board_shows.extras.contains("ratsnest") {
                body.push(self.beneath_row("Connections to route are off for all nets."));
            }
        }
        Some(self.section("Class and colour", "", body, window, cx))
    }

    fn class_row(&self, nets: &[NetId], names: &[Arc<str>], cx: &mut Context<Self>) -> AnyElement {
        let names = names.to_vec();
        let button = row_chooser("netclass", "Net class", self.class_of_all(nets), &self.theme)
            .debug_selector(|| "netclass".into());
        let opened = opens(button, cx, move |this, at, window, cx| {
            let lines = this.class_lines(&names);
            this.open_overlay(OverlayContent::Menu(lines, None), at, window, cx);
        });
        named(&self.theme, "Class", div().child(opened)).into_any_element()
    }

    /// The class that nets are in, or "Mixed". One in several has them all in its name, the first to count first.
    fn class_of_all(&self, nets: &[NetId]) -> String {
        let mut classes = nets.iter().map(|net| self.design.class_name(*net));
        let first = classes.next().unwrap_or_default();
        if classes.all(|class| class == first) {
            first
        } else {
            "Mixed".to_owned()
        }
    }

    fn net_colour_row(&self, nets: &[NetId], names: &[Arc<str>], cx: &mut Context<Self>) -> (AnyElement, bool) {
        let settings = &self.design.board.net_settings;
        let on_sheet = self.sheet_active();
        let shown = |(net, name): (&NetId, &Arc<str>)| {
            let class = self.design.class_name(*net);
            if on_sheet {
                settings.sheet_colour(name, &class)
            } else {
                settings.board_colour(name, &class)
            }
        };
        let colours: Vec<Option<u32>> = nets.iter().zip(names).map(shown).collect();
        let same = colours.iter().all(|colour| *colour == colours[0]);
        let colour = colours[0].filter(|_| same);
        let what = Coloured::Nets(names.to_vec());
        let word = match (same, colour, self.own_colour(&what)) {
            (false, ..) => "Mixed".to_owned(),
            (_, None, _) => "None".to_owned(),
            (_, Some(colour), Some(_)) => format!("#{colour:06x}"),
            (_, Some(_), None) => "From its class".to_owned(),
        };
        let button = self
            .colour_opener("netcolour", "Net colour", what, colour, cx)
            .debug_selector(|| "netcolour".into());
        let body = div().flex().items_center().gap(px(8.)).pl(px(INSET)).child(button);
        let row = named(&self.theme, "Colour", body.child(word)).into_any_element();
        (row, colours.iter().any(Option::is_some))
    }

    /// A short line about the row above it, below its value.
    fn beneath_row(&self, note: impl Into<SharedString>) -> AnyElement {
        div()
            .pl(px(NAME + INSET))
            .pb(px(4.))
            .text_size(px(12.))
            .text_color(self.theme.ink3)
            .child(note.into())
            .into_any_element()
    }
}
