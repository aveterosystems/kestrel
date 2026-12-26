//! What is in the way, in words.

use ecad_model::{NetId, Nm};
use ecad_route::{Clash, ClashKind};
use ecad_rules::ItemId;

use crate::workspace::Workspace;

impl Workspace {
    /// What is wrong with a place for copper, and what the rules ask for there.
    pub(super) fn clash_in_words(&self, clash: &Clash) -> String {
        let show = |length: Nm| self.unit().full(length.max(0) as f64, 3);
        let (found, wanted) = (show(clash.found), show(clash.wanted));
        let to = |what: &str| match clash.found {
            ..=0 => format!("Touches {what}"),
            _ => format!("{found} to {what}, needs {wanted}"),
        };
        match clash.kind {
            ClashKind::Copper => to(&self.name_in_the_way(clash.item)),
            ClashKind::Hole => to(&format!("the hole of {}", self.name_in_the_way(clash.item))),
            ClashKind::Holes => format!("{found} between holes, needs {wanted}"),
            ClashKind::Edge => to("the edge of the board"),
            ClashKind::Outside => "Outside the board".to_owned(),
            ClashKind::Forbidden => "Not allowed here".to_owned(),
            ClashKind::InPad => "The board allows no via in this pad".to_owned(),
            ClashKind::TooNarrow => format!("{found} wide, needs at least {wanted}"),
            ClashKind::TooWide => format!("{found} wide, needs at most {wanted}"),
        }
    }

    /// The net of something, or else what it is.
    pub(crate) fn name_in_the_way(&self, item: Option<ItemId>) -> String {
        let board = &self.design.board;
        let part = |f: u32| board.footprints.get(f as usize);
        let net = match item {
            Some(ItemId::Track(n)) => board.tracks.get(n as usize).map(|track| track.net),
            Some(ItemId::Via(n)) => board.vias.get(n as usize).map(|via| via.net),
            Some(ItemId::Zone(n)) => board.zones.get(n as usize).map(|zone| zone.net),
            Some(ItemId::Pad(f, n)) => part(f).and_then(|part| part.pads.get(n as usize)).map(|pad| pad.net),
            _ => None,
        };
        // The net of a pin that nothing joins is only called after the pin.
        let is_unused = |net: NetId| {
            let net = board.nets.get(net.0 as usize);
            net.is_some_and(|net| net.name.starts_with("unconnected-("))
        };
        if let Some(net) = net.filter(|&net| net != NetId::NONE && !is_unused(net)) {
            return self.design.net_name(net);
        }
        match item {
            Some(ItemId::Pad(f, n)) => part(f)
                .and_then(|part| {
                    Some(format!(
                        "pad {} of {}",
                        part.pads.get(n as usize)?.number,
                        part.reference()
                    ))
                })
                .unwrap_or_else(|| "a pad".to_owned()),
            Some(ItemId::Text(_) | ItemId::PropertyText(..) | ItemId::FootprintText(..)) => "a text".to_owned(),
            Some(ItemId::Shape(_) | ItemId::FootprintShape(..)) => "a drawing".to_owned(),
            _ => "copper without a net".to_owned(),
        }
    }
}
