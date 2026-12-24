//! What may not be somewhere at all: rule areas and `disallow` rules.

use ecad_model::{Keepout, LayerSet, Side, ViaKind};

use super::{Answer, Reason, Rules};
use crate::custom::Kinds;
use crate::expression::{Question, meets_keepout};
use crate::{Constraint, Item};

impl Rules {
    /// What forbids `item`, if anything does. Holes are asked about on their own.
    pub fn forbidden(&self, item: Item) -> Option<Answer> {
        let question = Question {
            facts: &self.facts,
            constraint: Constraint::Disallow,
            a: item,
            b: None,
            layer: None,
        };
        let (kind, layers) = (kind_of(item), self.layers_of(item));
        let is_on = |rule: u32| {
            let own = self.custom[rule as usize].layers;
            own.is_none_or(|own| own.0 & layers.0 != 0)
        };
        let custom = self
            .fitting(&question)
            .find(|(rule, demand)| demand.forbids.has(kind) && is_on(*rule));
        if let Some((rule, _)) = custom {
            return Some(self.answer_of(rule));
        }
        let areas = self.facts.areas.iter().enumerate().rev();
        let keepout = areas.into_iter().find(|(_, area)| {
            let forbids = area.zone.keepout.is_some_and(|k| kinds_in(&k).has(kind));
            let is_own = || match (item, area.footprint) {
                (Item::Footprint(f), Some(n)) => self.facts.footprint_index(f) == Some(n),
                _ => false,
            };
            forbids && area.zone.layers.0 & layers.0 != 0 && !is_own() && meets_keepout(item, area, &question)
        });
        keepout.map(|(n, _)| Answer {
            reason: Reason::Keepout(n as u32),
            ..Answer::default()
        })
    }

    /// A footprint is on all layers of a side where it has a courtyard.
    fn layers_of(&self, item: Item) -> LayerSet {
        let mut layers = item.layers(&self.facts.board);
        if let Item::Footprint(f) = item {
            let courtyards = self.facts.courtyards(f);
            let all = self.facts.board.layers.iter().enumerate();
            let reached = all.filter(|(_, l)| l.side != Side::Inner && courtyards.on(l.side).is_some());
            reached.for_each(|(n, _)| layers.insert(ecad_model::LayerId(n as u8)));
        }
        layers
    }
}

fn kind_of(item: Item) -> Kinds {
    match item {
        Item::ViaHole(_) | Item::PadHole(..) => Kinds::HOLES,
        Item::Track(_) => Kinds::TRACKS,
        Item::Via(v) => match v.kind {
            ViaKind::Through => Kinds::THROUGH_VIAS,
            ViaKind::Blind => Kinds::BLIND_VIAS,
            ViaKind::Buried => Kinds::BURIED_VIAS,
            ViaKind::Micro => Kinds::MICRO_VIAS,
        },
        Item::Pad(..) => Kinds::PADS,
        Item::Zone(z, _) if z.teardrop => Kinds::TRACKS,
        Item::Zone(..) => Kinds::ZONES,
        Item::Shape(..) => Kinds::GRAPHICS,
        Item::Text(..) => Kinds::TEXTS,
        Item::Footprint(_) => Kinds::FOOTPRINTS,
    }
}

fn kinds_in(keepout: &Keepout) -> Kinds {
    let pairs = [
        (keepout.tracks, Kinds::TRACKS),
        (keepout.vias, Kinds::VIAS),
        (keepout.pads, Kinds::PADS),
        (keepout.copper, Kinds::ZONES),
        (keepout.footprints, Kinds::FOOTPRINTS),
    ];
    let forbidden = pairs.into_iter().filter(|(on, _)| *on);
    forbidden.fold(Kinds::default(), |all, (_, kind)| all.and(kind))
}
