//! A name for a net that nobody named, to type. It goes on the sheet as a label on the net's wire.

use ecad_arrange::name_net;
use ecad_model::NetId;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    checks::standing::capital,
    design::{join::drawn_pads, names::is_named},
    editing::typed::new_box,
    widgets::{
        refusal,
        rows::{named, pairs, row},
    },
    workspace::Workspace,
};

const KEY: &str = "Net name";

impl Workspace {
    /// The box for it, or the name it has in the schematic if the board has yet to be updated. `None` for a net that has
    /// a name, and for one that the schematic doesn't have.
    pub(super) fn net_name_section(
        &mut self,
        net: NetId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let name = &*self.design.board.nets.get(net.0 as usize)?.name;
        if is_named(name) {
            return None;
        }
        if self.design.nets.named(name).is_none() {
            let row = row("In the schematic", self.name_in_schematic(net)?);
            let button = div()
                .debug_selector(|| "in the schematic".into())
                .flex()
                .mt(px(6.))
                .child(self.command_button("update", "Update board", cx));
            let body = vec![pairs(&self.theme, vec![row]), button.into_any_element()];
            return Some(self.section("Net", "", body, window, cx));
        }
        let about = (self.drafting.revision, self.selection.clone());
        let make = |window: &mut Window, cx: &mut Context<Self>| {
            new_box(
                KEY.into(),
                |this, _, window, cx| this.net_name_entered(window, cx),
                window,
                cx,
            )
        };
        let theme = self.theme.clone();
        let shown = (String::new(), ("Such as BUCK_SW", ""), about);
        let words = &mut self.editing.words;
        let body = words.show_in_row(&KEY, shown, make, &theme, window, cx);
        let body = div()
            .debug_selector(|| format!("box {KEY}"))
            .child(body)
            .children(refusal(words.wrong(&KEY), &theme));
        let row = named(&theme, "Name", body).into_any_element();
        Some(self.section("Net", "No name yet", vec![row], window, cx))
    }

    /// What the schematic calls the net of the board, by one of its pins.
    fn name_in_schematic(&self, net: NetId) -> Option<String> {
        let design = &self.design;
        let mut pins = design.net(net).pins.iter();
        pins.find_map(|&(part, pad)| {
            let footprint = design.board.footprints.get(part)?;
            let number = &footprint.pads.get(pad)?.number;
            let drawn = drawn_pads(design, footprint.reference());
            let net = drawn.iter().find(|pad| pad.number == *number)?.net;
            let is_known = is_named(&design.board.nets.get(net.0 as usize)?.name);
            is_known.then(|| design.net_name(net))
        })
    }

    fn net_name_entered(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((words, shown, about)) = self.editing.words.typed(&KEY, cx) else {
            return;
        };
        // What was typed is for the net that was selected then, on the sheets as they were.
        let is_same = about == (self.drafting.revision, self.selection.clone()) && !self.drafting.is_behind();
        let net = self.selected_net().filter(|_| is_same && !words.is_empty());
        let Some(net) = net else {
            return self.editing.words.fill(&KEY, shown, about, window, cx);
        };
        let schematic = self.drafting.history().schematic();
        match name_net(schematic, &self.design.board.nets[net.0 as usize].name, &words) {
            Ok(outcomes) => self.draft_as_one(&outcomes, "Name net", cx),
            Err(why) => self.editing.words.refuse(&KEY, capital(&why.to_string())),
        }
        cx.notify();
    }
}
