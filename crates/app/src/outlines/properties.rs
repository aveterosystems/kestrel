//! The properties panel while a tool that draws outlines is in hand: what the next one will be, the net of a copper
//! area, and the keys worth knowing.

use ecad_edit::{Command, Item, Setting};
use ecad_model::NetId;
use gpui::{AnyElement, Context, IntoElement, Styled, Window, px};

use super::choices::NEXT;
use crate::{
    overlays::FoundKind,
    widgets::{
        boxed_chooser, opens,
        rows::{pairs, row},
    },
    workspace::{Selection, Workspace},
};

/// The keys while an outline is drawn, with what each does. The second one is filled in by tool.
const KEYS: [(&str, &str); 5] = [
    ("Space", "Turn the corner"),
    (NEXT, ""),
    ("Backspace", "Take back a corner"),
    ("Enter", "Close the outline"),
    ("Esc", "Give it up"),
];

impl Workspace {
    /// What the panel shows while such a tool is in hand and nothing is selected.
    pub(crate) fn outline_properties(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        if !self.draws_outline() || self.selection != Selection::Nothing {
            return None;
        }
        let layer = self
            .active_copper()
            .map_or("", |l| self.design.layer_name(l))
            .to_owned();
        let (title, about) = match self.tool {
            "zone" => ("New copper area", format!("On {layer}")),
            "rulearea" => ("New rule area", format!("On {layer}")),
            "keepout" => ("New keep-out", "On every copper layer".into()),
            _ => ("Board outline", "On Edge.Cuts".into()),
        };
        let mut out = vec![self.heading(title, about, vec![])];
        if self.tool == "zone" {
            let net = match self.area_net() {
                NetId::NONE => "No net".to_owned(),
                net => self.design.net_name(net).to_owned(),
            };
            let button = boxed_chooser("newareanet", "Net", net, &self.theme);
            let button = opens(button, cx, |this, _, window, cx| {
                this.open_palette(Some(FoundKind::AreaNet), window, cx)
            });
            out.push(self.section("Net", "", vec![button.mb(px(6.)).into_any_element()], window, cx));
        }
        let keys = pairs(
            &self.theme,
            self.outline_keys().map(|(keys, what)| row(keys, what)).collect(),
        );
        out.push(self.section("While drawing", "", vec![keys], window, cx));
        Some(out)
    }

    /// The keys worth knowing for the tool in hand. A rectangle is finished by its second click, so most do not apply.
    pub(crate) fn outline_keys(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        let next = if self.tool == "outline" {
            "Next shape"
        } else {
            "Next kind of corner"
        };
        let shown: &[usize] = if self.draws_box() { &[1, 4] } else { &[0, 1, 2, 3, 4] };
        shown.iter().map(move |&i| if i == 1 { (NEXT, next) } else { KEYS[i] })
    }

    /// Gives the copper area that is selected another net, or the next one that is drawn.
    pub(crate) fn give_area_net(&mut self, net: NetId, cx: &mut Context<Self>) {
        match self.selection.things()[..] {
            [item @ Item::Zone(_)] => {
                self.edit(
                    &Command::Set {
                        items: vec![item],
                        to: Setting::Net(net),
                    },
                    cx,
                );
            }
            _ => {
                self.outlines.net = net;
                cx.notify();
            }
        }
    }
}
