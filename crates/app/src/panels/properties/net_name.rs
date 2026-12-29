//! A name for a net that nobody named, to type. It goes on the sheet as a label on the net's wire.

use ecad_arrange::name_net;
use ecad_model::NetId;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Window, div, prelude::*};

use crate::{
    checks::standing::capital,
    design::names::is_named,
    editing::typed::new_box,
    widgets::{refusal, rows::named},
    workspace::Workspace,
};

const KEY: &str = "Net name";

impl Workspace {
    /// The box for it. `None` for a net that has a name, and for one that the schematic doesn't have.
    pub(super) fn net_name_section(
        &mut self,
        net: NetId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let name = &*self.design.board.nets.get(net.0 as usize)?.name;
        if is_named(name) || self.design.nets.named(name).is_none() {
            return None;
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
