//! How the pads of nets join copper areas.

use ecad_model::{NetId, PadJoin};
use ecad_rules::NetRules;
use gpui::{AnyElement, Context};

use super::shown::{PADS, Shown};
use crate::{panels::properties::JOINS, workspace::Workspace};

/// Those that a net can have. KiCad's rules can't say spokes on holes only.
const OF_A_NET: [PadJoin; 3] = [PadJoin::Spokes, PadJoin::Solid, PadJoin::None];

impl Workspace {
    pub(super) fn net_joins_row(&self, nets: &[NetId], shown: &Shown, cx: &mut Context<Self>) -> AnyElement {
        let name = |join: &PadJoin| {
            JOINS
                .iter()
                .find(|(_, of)| of == join)
                .map_or("Other", |(name, _)| *name)
        };
        let in_force = shown.join_in_force.as_ref().and_then(Option::as_ref);
        let (words, origin) = match (&shown.join, in_force) {
            (Some(Some(own)), _) => (name(own), None),
            (Some(None), Some((join, origin))) => (name(join), Some(origin)),
            (Some(None), None) if shown.join_in_force.is_some() => ("–", None),
            _ => ("Mixed", None),
        };
        let own = shown.join.flatten();
        let choices = OF_A_NET.map(|join| (name(&join), join, own == Some(join)));
        let give = |_: &_, _, own: &mut NetRules, join: &PadJoin| {
            own.join = Some(*join);
            Ok(())
        };
        let value = self.net_chooser((PADS, words, own.is_some()), origin, nets, choices.into(), give, cx);
        let clear = |own: &mut NetRules| own.join = None;
        let end = shown.is_set(PADS).then(|| self.clear_button(PADS, nets, clear, cx));
        self.net_row(PADS, value, end)
    }
}
