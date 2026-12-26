//! What the router goes by for nets: whether it takes loops away, and the order in which their pads are to be joined.

use ecad_model::{NetId, PadName, Topology};
use ecad_rules::NetRules;
use gpui::{AnyElement, Context, IntoElement, prelude::*};

use super::shown::{LOOPS, Shown, TOPOLOGY};
use crate::{
    design::{Design, names::by_name},
    widgets::mixed_tick,
    workspace::Workspace,
};

const START: &str = "Start pad";

type OfPad = fn(PadName) -> Topology;

/// The orders with a pad to start from.
const FROM_A_PAD: [(&str, OfPad); 2] = [("Daisy chain", Topology::DaisyChain), ("Star", Topology::Star)];

impl Workspace {
    pub(super) fn net_loops_row(&self, nets: &[NetId], shown: &Shown, cx: &mut Context<Self>) -> AnyElement {
        let removes = shown.keeps_loops.map(|keeps| !keeps);
        let nets = nets.to_vec();
        mixed_tick("netloops", LOOPS, removes, &self.theme)
            .debug_selector(|| LOOPS.into())
            .on_click(cx.listener(move |this, _, _, cx| {
                let change = |_, own: &mut NetRules| {
                    own.routing.keeps_loops = removes == Some(true);
                    Ok(())
                };
                this.choose_net_rules(&nets, change, cx);
            }))
            .into_any_element()
    }

    pub(super) fn net_topology_row(&self, nets: &[NetId], shown: &Shown, cx: &mut Context<Self>) -> AnyElement {
        let now = shown.topology.as_ref().map(name_of);
        // Several nets start from pads of their own, and are of one kind all the same.
        let words = now.unwrap_or("Mixed");
        let mut choices = vec![("Shortest", None, now == Some("Shortest"))];
        choices.extend(FROM_A_PAD.map(|(name, of)| (name, Some(of), now == Some(name))));
        let give = |design: &Design, net, own: &mut NetRules, of: &Option<OfPad>| {
            own.routing.topology = match of {
                None => Topology::Shortest,
                Some(of) => {
                    let start = own.routing.topology.start().cloned();
                    of(start
                        .or_else(|| Some(pads_of(design, net).into_iter().next()?.1))
                        .ok_or("This net has no pads.")?)
                }
            };
            Ok(())
        };
        let is_set = shown.is_set(TOPOLOGY);
        let value = self.net_chooser((TOPOLOGY, words, is_set), None, nets, choices, give, cx);
        let clear = |own: &mut NetRules| own.routing.topology = Topology::Shortest;
        let end = is_set.then(|| self.clear_button(TOPOLOGY, nets, clear, cx));
        self.net_row(TOPOLOGY, value, end)
    }

    /// The pad that a daisy chain or a star of one net starts from.
    pub(super) fn net_start_row(&self, nets: &[NetId], shown: &Shown, cx: &mut Context<Self>) -> Option<AnyElement> {
        let &[net] = nets else { return None };
        let start = shown.topology.as_ref()?.start()?;
        let pads = pads_of(&self.design, net);
        let now = pads.iter().find(|(_, pad)| pad == start);
        let words = now.map_or("Not on this net", |(name, _)| name.as_str()).to_owned();
        let choices = pads.into_iter().map(|(name, pad)| {
            let is_now = pad == *start;
            (name, pad, is_now)
        });
        let give = |_: &_, _, own: &mut NetRules, pad: &PadName| {
            if let Topology::DaisyChain(start) | Topology::Star(start) = &mut own.routing.topology {
                start.clone_from(pad);
            }
            Ok(())
        };
        let choices = choices.collect();
        let value = self.net_chooser((START, words, true), None, nets, choices, give, cx);
        Some(self.net_row(START, value, None))
    }
}

fn name_of(topology: &Topology) -> &'static str {
    match topology {
        Topology::Shortest => "Shortest",
        Topology::DaisyChain(_) => FROM_A_PAD[0].0,
        Topology::Star(_) => FROM_A_PAD[1].0,
    }
}

/// The pads of a net with the names people know them by, in their order.
fn pads_of(design: &Design, net: NetId) -> Vec<(String, PadName)> {
    let pins = design.net(net).pins.iter();
    let named = pins.filter_map(|&(part, pad)| {
        let footprint = design.board.footprints.get(part)?;
        let number = footprint.pads.get(pad)?.number.clone();
        let pad = PadName {
            footprint: footprint.uuid.clone(),
            number: number.clone(),
        };
        (!footprint.uuid.is_empty()).then(|| (format!("{} pad {number}", footprint.reference()), pad))
    });
    let mut named: Vec<_> = named.collect();
    named.sort_by(|a, b| by_name(&a.0, &b.0));
    named.dedup_by(|a, b| a.1 == b.1);
    named
}
